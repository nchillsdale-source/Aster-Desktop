//! Synthetic services for unit tests and both private compositors. The seam
//! sits below variant construction and CLI argument selection so tests cover
//! the production request signatures, reply parsers and post-action reads.
use super::{
    bus::{Endpoint, Path, Props, MISSING},
    model::{Result, DENIED, STALE},
    power::Light,
};
use glib::{ToVariant, Variant};
use std::collections::BTreeMap;

const WIFI: &str = "/org/freedesktop/NetworkManager/Devices/2";
const WIRED: &str = "/org/freedesktop/NetworkManager/Devices/1";
const HERE: &str = "/org/freedesktop/NetworkManager/AccessPoint/10";
const NEAR: &str = "/org/freedesktop/NetworkManager/AccessPoint/25";
const ADAPTER: &str = "/org/bluez/hci0";
const BUDS: &str = "/org/bluez/hci0/dev_01_23_45_67_89_AB";
const PAD: &str = "/org/bluez/hci0/dev_02_34_56_78_90_CD";
const RADIO: &str = "org.bluez.Adapter1";
const DEVICE: &str = "org.bluez.Device1";

fn path(name: &str) -> Path {
    Path::try_from(name).unwrap()
}

#[derive(Default)]
pub(super) struct Rig {
    pub panel: Light,
    pub delay_ms: u64,
    pub missing: bool,
    pub denied: bool,
    pub no_pulse: bool,
    pub disconnect_after_write: bool,
    pub stale: bool,
    pub writes: Vec<String>,
    pub streams: Vec<serde_json::Value>,
    pub sinks: Option<Vec<serde_json::Value>>,
    pub sources: Option<Vec<serde_json::Value>>,
    pub mixer_reads: usize,
    pub sink_reads: usize,
    services: std::collections::BTreeSet<String>,
    scan: i64,
    scan_read_failed: bool,
    activation: std::collections::VecDeque<u32>,
    no_wifi: bool,
    wire_serial: u64,
    wired: bool,
    offline: bool,
    other_ap: bool,
    no_blue: bool,
    pad_paired: bool,
    pad_connected: bool,
    buds_disconnected: bool,
    profile: Option<String>,
    other_sink: bool,
    other_source: bool,
    output: Option<u8>,
    microphone: Option<u8>,
    quiet: bool,
    mic_on: bool,
}

impl Default for Light {
    fn default() -> Self {
        Self {
            name: "Internal panel".into(),
            maximum: 1000,
            level: 560,
        }
    }
}

impl Rig {
    fn write(&mut self, action: &str) -> Result<()> {
        if self.denied {
            return Err(DENIED);
        }
        self.writes.push(action.into());
        Ok(())
    }

    fn peers(&self) -> BTreeMap<Path, BTreeMap<String, Props>> {
        let adapter = Props::from([("Powered".into(), (!self.no_blue).to_variant())]);
        let peer = |name: &str, paired: bool, on: bool| {
            BTreeMap::from([(
                DEVICE.into(),
                Props::from([
                    ("Adapter".into(), path(ADAPTER).to_variant()),
                    ("Name".into(), name.to_variant()),
                    ("Paired".into(), paired.to_variant()),
                    ("Connected".into(), on.to_variant()),
                    ("Blocked".into(), false.to_variant()),
                ]),
            )])
        };
        BTreeMap::from([
            (path(ADAPTER), BTreeMap::from([(RADIO.into(), adapter)])),
            (
                path(BUDS),
                peer("Orbit headphones", true, !self.buds_disconnected),
            ),
            (
                path(PAD),
                peer("Studio keyboard", self.pad_paired, self.pad_connected),
            ),
        ])
    }

    fn property(&self, object: &str, field: &str) -> Result<Variant> {
        Ok(match field {
            "WirelessEnabled" => (!self.no_wifi).to_variant(),
            "WirelessHardwareEnabled" | "Active" | "IsPresent" => true.to_variant(),
            "Remote" => false.to_variant(),
            "Powered" => (!self.no_blue).to_variant(),
            "ActiveAccessPoint" => path(if self.other_ap { NEAR } else { HERE }).to_variant(),
            "AccessPoints" => vec![path(HERE), path(NEAR)].to_variant(),
            "LastScan" if self.scan_read_failed && self.scan > 0 => return Err(MISSING),
            "LastScan" => self.scan.to_variant(),
            "Percentage" => 84f64.to_variant(),
            "State" => 2u32.to_variant(),
            "TimeToEmpty" => 22200i64.to_variant(),
            "ActiveProfile" => self.profile.as_deref().unwrap_or("balanced").to_variant(),
            "PerformanceDegraded" => "".to_variant(),
            "Profiles" => ["power-saver", "balanced", "performance"]
                .into_iter()
                .map(|p| Props::from([("Profile".into(), p.to_variant())]))
                .collect::<Vec<_>>()
                .to_variant(),
            _ => panic!("unexpected synthetic property {object} {field}"),
        })
    }

    pub fn call(
        &mut self,
        (service, object, _): Endpoint<'_>,
        method: &str,
        args: &Variant,
    ) -> Result<Variant> {
        self.services.insert(service.into());
        if self.missing {
            return Err(MISSING);
        }
        let signature = args.type_().as_str();
        match method {
            "GetDevices" => return Ok((vec![path(WIFI), path(WIRED)],).to_variant()),
            "GetManagedObjects" => return Ok((self.peers(),).to_variant()),
            "GetDisplayDevice" => {
                return Ok((path("/org/freedesktop/UPower/devices/DisplayDevice"),).to_variant())
            }
            "Get" if object == "/connected" => {
                let (iface, key) = args.get::<(String, String)>().unwrap();
                assert_eq!(iface, "org.freedesktop.NetworkManager.Connection.Active");
                assert_eq!(key, "State");
                return Ok((self.activation.pop_front().unwrap_or(2).to_variant(),).to_variant());
            }
            "Get" => {
                let (_, key) = args.get::<(String, String)>().unwrap();
                return Ok((self.property(object, &key)?,).to_variant());
            }
            "GetAll" => {
                let props = match object {
                    "/org/freedesktop/UPower/PowerProfiles" | "/net/hadess/PowerProfiles" => {
                        ["ActiveProfile", "Profiles", "PerformanceDegraded"]
                            .into_iter()
                            .map(|name| Ok((name.into(), self.property(object, name)?)))
                            .collect::<Result<Props>>()?
                    }
                    WIFI | WIRED => {
                        let wireless = object == WIFI;
                        let connected = if wireless {
                            !self.offline && !self.no_wifi
                        } else {
                            self.wired
                        };
                        Props::from([
                            (
                                "Interface".into(),
                                if wireless { "wlan0" } else { "enp3s0" }.to_variant(),
                            ),
                            (
                                "ActiveConnection".into(),
                                path(if connected { "/connected" } else { "/" }).to_variant(),
                            ),
                            (
                                "State".into(),
                                if connected { 100u32 } else { 30 }.to_variant(),
                            ),
                            (
                                "DeviceType".into(),
                                if wireless { 2u32 } else { 1 }.to_variant(),
                            ),
                        ])
                    }
                    HERE | NEAR => {
                        let name = if object == HERE {
                            "Aster studio"
                        } else if self.stale {
                            "Replacement"
                        } else {
                            "Workshop"
                        };
                        Props::from([
                            ("Ssid".into(), name.as_bytes().to_variant()),
                            ("Mode".into(), 2u32.to_variant()),
                            ("Flags".into(), 1u32.to_variant()),
                            ("RsnFlags".into(), 0x100u32.to_variant()),
                            ("WpaFlags".into(), 0u32.to_variant()),
                            ("HwAddress".into(), "00:00:00:00:00:01".to_variant()),
                            ("Strength".into(), 84u8.to_variant()),
                        ])
                    }
                    BUDS | PAD => self.peers()[&path(object)][DEVICE].clone(),
                    _ => return Err(STALE),
                };
                return Ok((props,).to_variant());
            }
            "Set" => {
                let (_, key, value) = args.get::<(String, String, Variant)>().unwrap();
                self.write(&key)?;
                match key.as_str() {
                    "Powered" => self.no_blue = !value.get::<bool>().unwrap(),
                    "WirelessEnabled" => self.no_wifi = !value.get::<bool>().unwrap(),
                    "ActiveProfile" => self.profile = value.get(),
                    _ => panic!("unexpected write"),
                }
            }
            "SetBrightness" => {
                let (class, name, level) = args.get::<(String, String, u32)>().unwrap();
                assert_eq!(class, "backlight");
                assert_eq!(name, self.panel.name);
                self.write(method)?;
                self.panel.level = level;
            }
            "RequestScan" => {
                assert_eq!(signature, "(a{sv})");
                self.write(method)?;
                self.scan += 1;
            }
            "ActivateConnection" | "AddAndActivateConnection2" => {
                let temporary = method.starts_with("Add");
                if temporary {
                    assert_eq!(signature, "(a{sa{sv}}ooa{sv})");
                    let opts = args.child_value(3).get::<Props>().unwrap();
                    assert_eq!(opts["persist"].str(), Some("volatile"));
                    let settings = args
                        .child_value(0)
                        .get::<BTreeMap<String, Props>>()
                        .unwrap();
                    assert_eq!(settings["connection"]["autoconnect"].get(), Some(false));
                    let users = settings["connection"]["permissions"]
                        .get::<Vec<String>>()
                        .unwrap();
                    assert_eq!(
                        users,
                        [format!("user:{}:", glib::user_name().to_string_lossy())]
                    );
                } else {
                    assert_eq!(signature, "(ooo)");
                }
                self.write(method)?;
                if args.child_value(1).str() == Some(WIRED) {
                    self.wired = true;
                } else {
                    self.offline = false;
                    self.other_ap = args.child_value(2).str() == Some(NEAR);
                }
                return Ok(if temporary {
                    (path("/config"), path("/connected"), Props::new()).to_variant()
                } else {
                    (path("/connected"),).to_variant()
                });
            }
            _ => {
                assert_eq!(signature, "()");
                self.write(method)?;
                match (object, method) {
                    (WIFI, "Disconnect") => self.offline = true,
                    (WIRED, "Disconnect") => self.wired = false,
                    (ADAPTER, "StartDiscovery" | "StopDiscovery") => {}
                    (BUDS, "Connect" | "Disconnect") => {
                        self.buds_disconnected = method == "Disconnect"
                    }
                    (PAD, "Pair") => self.pad_paired = true,
                    (PAD, "Connect" | "Disconnect") => self.pad_connected = method == "Connect",
                    _ => panic!("unexpected synthetic command"),
                }
            }
        }
        Ok(().to_variant())
    }

    pub fn audio(&mut self, pulse: bool, args: &[&str]) -> Result<String> {
        if self.missing || self.no_pulse && pulse {
            return Err(MISSING);
        }
        let make = |index: u32, name: &str, desc: &str, level: u8, mute: bool| {
            serde_json::json!({
                "index":index,"name":name,"description":desc,"mute":mute,
                "volume":{"mono":{"value_percent":format!("{level}%")}}
            })
        };
        Ok(match args {
            ["--format=json", "list", "sink-inputs"] => {
                self.mixer_reads += 1;
                serde_json::to_string(&self.streams).unwrap()
            }
            ["--format=json", "list", "sinks"] => {
                self.sink_reads += 1;
                if let Some(sinks) = &self.sinks {
                    return Ok(serde_json::to_string(sinks).unwrap());
                }
                serde_json::json!([
                    make(
                        7,
                        "spk",
                        "Built-in speakers",
                        self.output.unwrap_or(48),
                        self.quiet
                    ),
                    make(9, "usb", "Studio headphones", 72, false)
                ])
                .to_string()
            }
            ["--format=json", "list", "sources"] if self.sources.is_some() => {
                serde_json::to_string(&self.sources).unwrap()
            }
            ["--format=json", "list", "sources"] => serde_json::json!([
                make(
                    12,
                    "mic",
                    "Internal microphone",
                    self.microphone.unwrap_or(36),
                    !self.mic_on
                ),
                make(13, "external", "USB microphone", 52, true),
                make(15, "loop.monitor", "Not a microphone", 100, false)
            ])
            .to_string(),
            ["get-default-sink"] => if self.other_sink { "usb" } else { "spk" }.into(),
            ["get-default-source"] => if self.other_source { "external" } else { "mic" }.into(),
            ["inspect", alias] if !pulse => {
                let (id, class) = match *alias {
                    "@DEFAULT_AUDIO_SINK@" => (7, "Sink"),
                    "@DEFAULT_AUDIO_SOURCE@" if self.other_source => (13, "Source"),
                    "@DEFAULT_AUDIO_SOURCE@" => (12, "Source"),
                    _ => panic!("unexpected alias"),
                };
                format!("id {id}, type PipeWire:Interface:Node\n  * media.class = \"Audio/{class}\"\n  * node.name = \"studio-{id}\"\n  * object.serial = \"{}\"", self.wire_serial + 22)
            }
            ["get-volume", "7" | "12" | "13"] if !pulse => "Volume: 0.4 [MUTED]".into(),
            [verb, id, args @ ..] => {
                assert!(id.parse::<u32>().is_ok(), "never write a default alias");
                self.write(verb)?;
                if pulse && self.disconnect_after_write {
                    self.no_pulse = true;
                }
                match *verb {
                    "set-sink-input-volume" | "set-sink-input-mute" | "move-sink-input" => {
                        let id = id.parse::<u32>().unwrap();
                        let stream = self
                            .streams
                            .iter_mut()
                            .find(|s| s["index"] == id)
                            .expect("writes require a current playback stream");
                        match *verb {
                            "set-sink-input-volume" => {
                                let level =
                                    args[0].strip_suffix('%').unwrap().parse::<u8>().unwrap();
                                assert!(level <= 100);
                                for ch in stream["volume"].as_object_mut().unwrap().values_mut() {
                                    ch["value_percent"] = args[0].into();
                                }
                            }
                            "set-sink-input-mute" => stream["mute"] = (args == ["1"]).into(),
                            _ => stream["sink"] = args[0].parse::<u32>().unwrap().into(),
                        }
                    }
                    "set-default-sink" => self.other_sink = *id == "9",
                    "set-default-source" => self.other_source = *id == "13",
                    "set-sink-volume" => {
                        self.output = Some(args[0].trim_end_matches('%').parse().unwrap())
                    }
                    "set-source-volume" => {
                        self.microphone = Some(args[0].trim_end_matches('%').parse().unwrap())
                    }
                    "set-sink-mute" => self.quiet = args == ["1"],
                    "set-source-mute" => self.mic_on = args == ["0"],
                    "set-mute" | "set-volume" if !pulse => {}
                    _ => panic!("unexpected synthetic audio command"),
                }
                String::new()
            }
            _ => panic!("unexpected audio request"),
        })
    }
}

use super::model::{Action, Card, Job, Screen, Session, TIMEOUT};
use gio::prelude::*;

fn task(session: &Session) -> Job {
    Job::new(gio::Cancellable::new(), session.clone())
}

fn selection(rows: Vec<Card>, name: &str, verb: &str) -> Action {
    rows.into_iter()
        .flat_map(|c| c.rows)
        .find(|r| r.title == name)
        .unwrap()
        .controls
        .into_iter()
        .find(|ctl| ctl.label == verb)
        .unwrap()
        .action
}

#[test]
fn each_radio_page_uses_only_its_service() {
    for (screen, service) in [
        (Screen::Network, "org.freedesktop.NetworkManager"),
        (Screen::Bluetooth, "org.bluez"),
    ] {
        let session = Session::default();
        let _ = task(&session).run(screen, None);
        let rig = session.fixture.lock().unwrap();
        assert_eq!(rig.services.len(), 1);
        assert!(rig.services.contains(service));
        assert!(rig.writes.is_empty());
    }
}

#[test]
fn missing_last_scan_read_never_announces_completion() {
    let session = Session::default();
    session.fixture.lock().unwrap().scan_read_failed = true;
    let scan = selection(
        task(&session).run(Screen::Network, None).cards,
        "Wi-Fi On",
        "Scan",
    );
    let result = task(&session).run(Screen::Network, Some(scan));
    assert!(result.notice.unwrap().unwrap().contains("Refresh"));
    assert_eq!(session.fixture.lock().unwrap().writes, ["RequestScan"]);
}

#[test]
fn refused_scan_clears_an_earlier_discovery_list() {
    for (screen, power, name) in [
        (Screen::Network, "Wi-Fi On", "Workshop"),
        (Screen::Bluetooth, "Bluetooth On", "Studio keyboard"),
    ] {
        let session = Session::default();
        let scan = selection(task(&session).run(screen, None).cards, power, "Scan");
        let first = task(&session).run(screen, Some(scan.clone()));
        assert!(first
            .cards
            .iter()
            .flat_map(|c| &c.rows)
            .any(|r| r.title == name));
        session.fixture.lock().unwrap().denied = true;
        let next = task(&first.session).run(screen, Some(scan));
        assert_eq!(next.notice, Some(Err(DENIED)));
        assert!(!next
            .cards
            .iter()
            .flat_map(|c| &c.rows)
            .any(|r| r.title == name));
        assert!(next.session.scanned.is_none());
    }
}

#[test]
fn a_scan_on_another_adapter_does_not_expose_cached_nearby_names() {
    for (screen, other, private, connected) in [
        (
            Screen::Network,
            "/org/freedesktop/NetworkManager/Devices/99",
            "Workshop",
            "Wi-Fi On",
        ),
        (
            Screen::Bluetooth,
            "/org/bluez/hci9",
            "Studio keyboard",
            "Orbit headphones",
        ),
    ] {
        let session = Session {
            scanned: Some(path(other)),
            ..Session::default()
        };
        let reply = task(&session).run(screen, None);
        let titles: Vec<_> = reply
            .cards
            .iter()
            .flat_map(|c| &c.rows)
            .map(|r| r.title.as_str())
            .collect();
        assert!(!titles.contains(&private));
        assert!(titles.contains(&connected));
        assert!(session.fixture.lock().unwrap().writes.is_empty());
    }
}

#[test]
fn stale_connections_are_refused_before_a_write() {
    let session = Session {
        scanned: Some(path(WIFI)),
        ..Session::default()
    };
    let cards = task(&session).run(Screen::Network, None).cards;
    let cmd = selection(cards, "Workshop", "Join Once");
    session.fixture.lock().unwrap().stale = true;
    let result = task(&session).run(Screen::Network, Some(cmd));
    assert_eq!(result.notice, Some(Err(STALE)));
    assert!(session.fixture.lock().unwrap().writes.is_empty());
}

#[test]
fn opening_pages_never_scans_or_changes_devices() {
    let session = Session::default();
    for screen in [
        Screen::Network,
        Screen::Bluetooth,
        Screen::Audio,
        Screen::Power,
    ] {
        let reply = task(&session).run(screen, None);
        assert!(reply.notice.is_none());
        assert!(!reply.cards.is_empty());
        assert!(reply.cards.iter().flat_map(|c| &c.rows).all(|r| !matches!(
            r.title.as_str(),
            "Workshop" | "Studio keyboard" | "Not a microphone"
        )));
    }
    assert!(session.fixture.lock().unwrap().writes.is_empty());
}

#[test]
fn denied_or_cancelled_changes_never_fall_back_to_another_service() {
    let session = Session::default();
    let sound = Screen::Audio;
    let action = selection(
        task(&session).run(sound, None).cards,
        "USB microphone",
        "Use",
    );
    session.fixture.lock().unwrap().denied = true;
    assert_eq!(
        task(&session).run(sound, Some(action.clone())).notice,
        Some(Err(DENIED))
    );
    session.fixture.lock().unwrap().denied = false;
    let job = task(&session);
    job.cancel.cancel();
    assert_eq!(job.run(sound, Some(action)).notice, Some(Err(TIMEOUT)));
    assert!(session.fixture.lock().unwrap().writes.is_empty());
}

#[test]
fn discovery_releases_lease_and_pair_never_connects_or_trusts_automatically() {
    let session = Session::default();
    let screen = Screen::Bluetooth;
    let scan = selection(
        task(&session).run(screen, None).cards,
        "Bluetooth On",
        "Scan",
    );
    let scanned = task(&session).run(screen, Some(scan));
    let pair = selection(scanned.cards, "Studio keyboard", "Pair");
    let reply = task(&scanned.session).run(screen, Some(pair));
    assert!(matches!(reply.notice, Some(Ok(_))));
    assert_eq!(
        session.fixture.lock().unwrap().writes,
        ["StartDiscovery", "StopDiscovery", "Pair"]
    );
    selection(reply.cards, "Studio keyboard", "Connect");
}

#[test]
fn absent_services_and_wireplumber_only_hardware_have_honest_controls() {
    let session = Session::default();
    session.fixture.lock().unwrap().missing = true;
    for screen in [
        Screen::Network,
        Screen::Bluetooth,
        Screen::Audio,
        Screen::Power,
    ] {
        let reply = task(&session).run(screen, None);
        assert!(reply.cards.iter().all(|c| c.note.is_some()));
        assert!(reply
            .cards
            .iter()
            .flat_map(|c| &c.rows)
            .all(|r| r.controls.is_empty()));
    }
    {
        let mut rig = session.fixture.lock().unwrap();
        rig.missing = false;
        rig.no_pulse = true;
    }
    let reply = task(&session).run(Screen::Audio, None);
    assert!(reply
        .cards
        .iter()
        .all(|c| c.note.unwrap().contains("WirePlumber")));
    let mut level = selection(reply.cards, "Default Output", "Set");
    level.level(29);
    let reply = task(&session).run(Screen::Audio, Some(level));
    assert!(matches!(reply.notice, Some(Ok(_))));
    assert_eq!(session.fixture.lock().unwrap().writes, ["set-volume"]);
}

#[test]
fn same_level_and_mute_cannot_move_unmute_to_a_new_wireplumber_input() {
    let session = Session::default();
    session.fixture.lock().unwrap().no_pulse = true;
    let cmd = selection(
        task(&session).run(Screen::Audio, None).cards,
        "Default Input",
        "Unmute",
    );
    for (other_source, serial) in [(true, 0), (false, 1)] {
        {
            let mut rig = session.fixture.lock().unwrap();
            rig.other_source = other_source;
            rig.wire_serial = serial;
        }
        let result = task(&session).run(Screen::Audio, Some(cmd.clone()));
        assert_eq!(result.notice, Some(Err(STALE)));
        assert!(session.fixture.lock().unwrap().writes.is_empty());
    }
}

#[test]
fn panel_writes_keep_nonzero_steps_and_reject_stale_ranges() {
    let session = Session::default();
    session.fixture.lock().unwrap().panel.maximum = 4;
    session.fixture.lock().unwrap().panel.level = 2;
    let mut cmd = selection(
        task(&session).run(Screen::Power, None).cards,
        "Internal panel",
        "Set",
    );
    cmd.level(0);
    let changed = task(&session).run(Screen::Power, Some(cmd.clone()));
    assert!(matches!(changed.notice, Some(Ok(_))));
    assert_eq!(session.fixture.lock().unwrap().panel.level, 1);
    assert_eq!(
        task(&session).run(Screen::Power, Some(cmd)).notice,
        Some(Err(STALE))
    );
    assert_eq!(session.fixture.lock().unwrap().writes, ["SetBrightness"]);
}

#[test]
fn private_names_stay_plain_single_line_text() {
    let name = super::model::clean(&format!(" <b>Beacon</b>\n\u{202e}{}", "x".repeat(300)));
    assert!(!name.contains('\n') && !name.contains('\u{202e}'));
    assert!(name.chars().count() <= 96 && name.starts_with("<b>Beacon</b>"));
}

#[test]
fn network_progress_checks_the_returned_activation_without_replaying_the_join() {
    for (states, expected) in [
        (vec![1, 2], Ok("Network connected.")),
        (
            vec![4],
            Err("The connection ended. Check the network and try again."),
        ),
        (
            vec![0],
            Ok("Connection requested. Check for a desktop prompt, then Refresh to verify the link."),
        ),
    ] {
        let session = Session {
            scanned: Some(path(WIFI)),
            ..Session::default()
        };
        session.fixture.lock().unwrap().activation = states.into();
        let cards = task(&session).run(Screen::Network, None).cards;
        let once = selection(cards, "Workshop", "Join Once");
        let reply = task(&session).run(Screen::Network, Some(once));
        assert_eq!(reply.notice, Some(expected));
        let rig = session.fixture.lock().unwrap();
        assert_eq!(rig.writes, ["AddAndActivateConnection2"]);
        assert!(rig.activation.is_empty());
    }
}
