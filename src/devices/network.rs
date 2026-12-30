//! NetworkManager already knows which saved profile and secret agent can
//! serve an AP. Use object paths and re-check the selected AP before sending
//! a request. Never ask for a profile dump, stored secrets or IP addresses.
use super::{
    bus::{value, Bus, Endpoint, Path, Props},
    model::{clean, Action, Card, Job, Result, Row, STALE},
};
use glib::ToVariant;
use std::collections::BTreeMap;

const NM: &str = "org.freedesktop.NetworkManager";
const ROOT: Endpoint = (NM, "/org/freedesktop/NetworkManager", NM);
const DEVICE: &str = "org.freedesktop.NetworkManager.Device";
const WIFI: &str = "org.freedesktop.NetworkManager.Device.Wireless";
const AP: &str = "org.freedesktop.NetworkManager.AccessPoint";
const ICON: &str = "aster-wifi";
const NO_NM: &str = "NetworkManager is unavailable. Manage connections with your current desktop.";
const SWITCH: &str =
    "This can replace the current connection. Approve any credential prompt in your desktop.";
const ONCE: &str = "This can replace the current connection. This temporary profile is for your account only and is removed on disconnect. Your desktop handles passwords.";

#[derive(Clone, PartialEq)]
pub(super) struct Target {
    pub(super) path: Path,
    name: String,
    kind: u32,
    active: Path,
}

impl Target {
    fn read(bus: &Bus, path: &Path) -> Result<(Self, u32)> {
        let device = bus.props((NM, path, DEVICE))?;
        let target = Self {
            path: path.clone(),
            name: value(&device, "Interface").ok_or(STALE)?,
            kind: value(&device, "DeviceType").ok_or(STALE)?,
            active: value(&device, "ActiveConnection").ok_or(STALE)?,
        };
        Ok((target, value(&device, "State").ok_or(STALE)?))
    }

    fn connected(&self) -> bool {
        self.active.as_str() != "/"
    }
}

#[derive(Clone)]
pub(super) struct Point {
    path: Path,
    ssid: Vec<u8>,
    address: String,
    security: (u32, u32, u32),
    strength: u8,
}

impl Point {
    fn read(bus: &Bus, path: &Path) -> Option<Self> {
        let props = bus.props((NM, path, AP)).ok()?;
        let ssid: Vec<u8> = value(&props, "Ssid")?;
        if ssid.is_empty() || ssid.len() > 32 || value::<u32>(&props, "Mode") != Some(2) {
            return None;
        }
        let security = (
            value::<u32>(&props, "Flags")? & 1,
            value(&props, "WpaFlags")?,
            value(&props, "RsnFlags")?,
        );
        Some(Self {
            path: path.clone(),
            ssid,
            security,
            address: value(&props, "HwAddress")?,
            strength: value::<u8>(&props, "Strength")?.min(100),
        })
    }

    fn name(&self) -> String {
        clean(&String::from_utf8_lossy(&self.ssid))
    }

    // NetworkManager's NM80211ApSecurityFlags describe advertised
    // capabilities. They say nothing about whether a peer can be trusted.
    fn protection(&self) -> &'static str {
        let (privacy, wpa, rsn) = self.security;
        if (wpa | rsn) & 0x2200 != 0 {
            "Enterprise"
        } else if rsn & 0x400 != 0 {
            "WPA3 supported"
        } else if rsn & 0x1800 != 0 {
            "Enhanced open"
        } else if rsn != 0 {
            "WPA2"
        } else if wpa != 0 {
            "Legacy WPA"
        } else if privacy != 0 {
            "Legacy security"
        } else {
            "Open · no encryption"
        }
    }
}

#[derive(Clone)]
pub(super) enum Command {
    Wireless(bool),
    Scan(Target),
    Join(Target, Option<Point>, bool),
    Disconnect(Target),
}

pub(super) fn cards(job: &Job) -> Vec<Card> {
    links(job)
        .unwrap_or_else(|_| vec![Card::new("Network Adapters", "aster-network").explain(NO_NM)])
}

fn links(job: &Job) -> Result<Vec<Card>> {
    let bus = Bus::open(job)?;
    let (paths,): (Vec<Path>,) = bus.call(ROOT, "GetDevices", ())?;
    let mut cards = Vec::new();
    let enabled = bus.get::<bool>(ROOT, "WirelessEnabled").ok();
    let hardware = bus
        .get::<bool>(ROOT, "WirelessHardwareEnabled")
        .unwrap_or(true);
    let mut wifi = false;
    for path in paths.iter().take(32) {
        if cards.len() >= 6 {
            break;
        }
        let Ok((target, state)) = Target::read(&bus, path) else {
            continue;
        };
        if !matches!(target.kind, 1 | 2) {
            continue;
        }
        let wireless = target.kind == 2;
        let (label, icon) = if wireless {
            ("Wi-Fi", ICON)
        } else {
            ("Ethernet", "aster-ethernet")
        };
        let mut card = Card::new(format!("{label} · {}", clean(&target.name)), icon);
        if wireless {
            if !hardware {
                cards.push(card.explain("Wi-Fi is blocked by a hardware switch or airplane mode."));
                continue;
            }
            if !wifi {
                if let Some(on) = enabled {
                    let mut radio = Row::new(
                        job.label(if on { "Wi-Fi On" } else { "Wi-Fi Off" }),
                        job.label("Applies to all Wi-Fi adapters"),
                    );
                    if on && state >= 30 {
                        radio = radio.button(
                            "Scan",
                            Action::Network(Command::Scan(target.clone())),
                            None,
                        );
                    }
                    card.rows.push(radio.button(if on { "Turn Off" } else { "Turn On" },
                        Action::Network(Command::Wireless(!on)),
                        Some("This changes Wi-Fi for the whole computer and can interrupt active connections.")));
                }
            } else if state >= 30 && enabled == Some(true) {
                card.rows
                    .push(Row::new(job.label("Nearby Networks"), "").button(
                        "Scan",
                        Action::Network(Command::Scan(target.clone())),
                        None,
                    ));
            }
            wifi = true;
            if enabled == Some(false) {
                card.icon = "aster-wifi-off";
                cards.push(card);
                continue;
            }
        }
        let current = if wireless && target.connected() {
            bus.get::<Path>((NM, path, WIFI), "ActiveAccessPoint")
                .ok()
                .filter(|p| p.as_str() != "/")
                .and_then(|p| Point::read(&bus, &p))
        } else {
            None
        };
        let title = current
            .as_ref()
            .map(Point::name)
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| label.into());
        let status = match state {
            10 => "Unmanaged",
            20 if !wireless => "Unavailable · check the cable",
            30 => "Disconnected",
            60 => "Waiting for credentials",
            40..=99 => "Connecting…",
            100 => "Connected",
            110 => "Disconnecting…",
            120 => "Connection failed",
            _ => "Unavailable",
        };
        let status = job.label(status);
        let detail = match &current {
            Some(ap) => format!(
                "{status} · {}% {} · {}",
                ap.strength,
                job.label("signal"),
                job.label(ap.protection())
            ),
            None => status.into(),
        };
        let mut row = Row::new(title, detail).active(state == 100);
        if target.connected() && (40..=100).contains(&state) {
            row = row.button("Disconnect", Action::Network(Command::Disconnect(target.clone())),
                Some("Disconnect this interface and stop automatic reconnection until you connect again. Online work may be interrupted."));
        } else if !wireless && matches!(state, 30 | 120) {
            row = join_buttons(row, &target, None);
            card.note =
                Some("Connect uses a compatible profile. Join once lasts until you disconnect.");
        }
        card.rows.push(row);
        if wireless && job.session.scanned.as_ref() == Some(path) && matches!(state, 30 | 100 | 120)
        {
            nearby(job, &mut card, &bus, &target, current.as_ref());
        }
        cards.push(card);
    }
    if cards.is_empty() {
        cards.push(
            Card::new("Network Adapters", "aster-network")
                .explain("No Ethernet or Wi-Fi adapter reported."),
        );
    }
    Ok(cards)
}

fn join_buttons(row: Row, target: &Target, point: Option<Point>) -> Row {
    let op = |temporary| Action::Network(Command::Join(target.clone(), point.clone(), temporary));
    row.button("Connect", op(false), Some(SWITCH))
        .button("Join Once", op(true), Some(ONCE))
}

fn nearby(job: &Job, card: &mut Card, bus: &Bus, target: &Target, current: Option<&Point>) {
    let Ok(paths) = bus.get::<Vec<Path>>((NM, &target.path, WIFI), "AccessPoints") else {
        card.note = Some("Could not read access points. Try Scan again.");
        return;
    };
    let mut points = BTreeMap::<_, Point>::new();
    for path in paths.iter().take(48) {
        let Some(ap) = Point::read(bus, path) else {
            continue;
        };
        if ap.name().is_empty()
            || current.is_some_and(|c| c.ssid == ap.ssid && c.security == ap.security)
        {
            continue;
        }
        let key = (ap.ssid.clone(), ap.security);
        if points
            .get(&key)
            .is_none_or(|old| old.strength < ap.strength)
        {
            points.insert(key, ap);
        }
    }
    let mut points: Vec<_> = points.into_values().collect();
    points.sort_by_key(|p| std::cmp::Reverse(p.strength));
    card.note = Some(if points.is_empty() {
        "No other named networks found. Wait a moment and try Refresh."
    } else {
        "Connect uses a compatible profile. Join once lasts until you disconnect. Verify the name and security before joining."
    });
    for ap in points.into_iter().take(12) {
        let row = Row::new(
            ap.name(),
            format!(
                "{}% {} · {}",
                ap.strength,
                job.label("signal"),
                job.label(ap.protection())
            ),
        );
        card.rows.push(join_buttons(row, target, Some(ap)));
    }
}

/// Only an accepted activation whose outcome is still unknown may prompt
/// for secrets after this worker returns. Never infer this from message text.
pub(super) enum Progress {
    Finished(&'static str),
    Activating,
}

pub(super) fn apply(job: &Job, cmd: Command) -> Result<Progress> {
    let bus = Bus::open(job)?;
    if let Command::Wireless(on) = cmd {
        if bus.get::<bool>(ROOT, "WirelessEnabled")? == on {
            return Err(STALE);
        }
        bus.set(ROOT, "WirelessEnabled", on)?;
        return Ok(Progress::Finished(
            "Wi-Fi change requested. Refresh to check the adapters.",
        ));
    }
    let target = match &cmd {
        Command::Join(t, ..) | Command::Scan(t) | Command::Disconnect(t) => t,
        _ => return Err(STALE),
    };
    if &Target::read(&bus, &target.path)?.0 != target {
        return Err(STALE);
    }
    let path = &target.path;
    match &cmd {
        Command::Scan(_) => {
            let iface = (NM, path.as_str(), WIFI);
            let start = bus.get::<i64>(iface, "LastScan").ok();
            bus.call::<()>(iface, "RequestScan", (Props::new(),))?;
            // LastScan is a monotonic timestamp, or -1 before the first
            // scan. A failed read or a reset cannot prove completion.
            if let Some(start) = start {
                for _ in 0..12 {
                    let Ok(last) = bus.get::<i64>(iface, "LastScan") else {
                        break;
                    };
                    if last >= 0 && last > start {
                        return Ok(Progress::Finished("Wi-Fi scan complete."));
                    }
                    job.pause(300)?;
                }
            }
            Ok(Progress::Finished(
                "Showing NetworkManager’s current list. Refresh after the scan finishes.",
            ))
        }
        Command::Disconnect(_) if target.connected() => {
            bus.call::<()>((NM, path, DEVICE), "Disconnect", ())?;
            Ok(Progress::Finished(
                "Disconnect requested. Refresh to check the link.",
            ))
        }
        Command::Join(_, point, temporary) => {
            let root = Path::try_from("/").map_err(|_| STALE)?;
            let specific = if let Some(point) = point {
                let paths = bus.get::<Vec<Path>>((NM, path, WIFI), "AccessPoints")?;
                let actual = Point::read(&bus, &point.path).ok_or(STALE)?;
                if !paths.contains(&point.path)
                    || point.ssid != actual.ssid
                    || point.address != actual.address
                    || point.security != actual.security
                {
                    return Err(STALE);
                }
                &point.path
            } else if target.kind == 1 {
                &root
            } else {
                return Err(STALE);
            };
            let active = if *temporary {
                // NM completes the template from the selected device/AP.
                // Do not bind it to this disposable D-Bus connection or it
                // would vanish as soon as the page finished refreshing.
                let account = glib::user_name();
                let settings = temporary_profile(account.to_str())?;
                let options = Props::from([("persist".into(), "volatile".to_variant())]);
                let (_, active, _) = bus.call::<(Path, Path, Props)>(
                    ROOT,
                    "AddAndActivateConnection2",
                    (settings, path, specific, options),
                )?;
                active
            } else {
                bus.call::<(Path,)>(ROOT, "ActivateConnection", (&root, path, specific))?
                    .0
            };
            follow_activation(job, &bus, &active)
        }
        _ => Err(STALE),
    }
}

/// Acceptance only creates an ActiveConnection. DHCP or a password prompt
/// can take several seconds. Follow that exact activation, not a device that
/// may now be connecting to a different network. Reuse the worker's private
/// bus and deadline. Never resubmit the operation or poll an idle desktop.
fn follow_activation(job: &Job, bus: &Bus<'_>, path: &Path) -> Result<Progress> {
    const ACTIVE: &str = "org.freedesktop.NetworkManager.Connection.Active";
    // NMActiveConnectionState values, separate from NMDeviceState.
    for delay in [
        0, 200, 400, 600, 800, 1_000, 1_500, 2_000, 3_000, 4_000, 5_000,
    ] {
        if job.remaining()?.as_millis() < u128::from(delay) + 1_600 {
            break;
        }
        job.pause(delay)?;
        match bus.get::<u32>((NM, path.as_str(), ACTIVE), "State") {
            Ok(1) => continue, // activating
            Ok(2) => return Ok(Progress::Finished("Network connected.")),
            Ok(3 | 4) => return Err("The connection ended. Check the network and try again."),
            // A removed object or a version we don't know cannot establish
            // success. The ordinary device snapshot can still show the state.
            _ => break,
        }
    }
    Ok(Progress::Activating)
}

/// NetworkManager treats a missing or empty permissions list as a profile
/// for every user, even for volatile connections. Limit Join once to the
/// currently signed-in account. Never derive this from an editable $USER
/// variable or silently broaden the permission if identity lookup fails.
fn temporary_profile(user: Option<&str>) -> Result<BTreeMap<&'static str, Props>> {
    let user = user
        .filter(|s| !s.is_empty() && !s.contains(':') && !s.chars().any(char::is_control))
        .ok_or("Couldn’t identify this account. Use an existing network profile instead.")?;
    let properties = Props::from([
        ("autoconnect".into(), false.to_variant()),
        (
            "permissions".into(),
            [format!("user:{user}:")].as_slice().to_variant(),
        ),
    ]);
    Ok(BTreeMap::from([("connection", properties)]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn join_once_is_private_to_the_current_user() {
        let template = temporary_profile(Some("lab-user")).unwrap();
        let connection = &template["connection"];
        assert_eq!(connection["autoconnect"].get::<bool>(), Some(false));
        assert_eq!(
            connection["permissions"].get::<Vec<String>>().unwrap(),
            ["user:lab-user:"]
        );
        assert_eq!(template.to_variant().type_().as_str(), "a{sa{sv}}");
        for invalid in [None, Some(""), Some("bad:name"), Some("bad\nname")] {
            assert!(temporary_profile(invalid).is_err());
        }
    }
}
