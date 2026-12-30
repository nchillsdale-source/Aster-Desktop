//! Aster never registers a pairing agent or approves a PIN. BlueZ uses the
//! desktop's default agent. The scan lease belongs to one private sender,
//! so leaving this view cannot stop another application's discovery session.
use super::{
    bus::{value, Bus, Path, Props},
    model::{clean, Action, Card, Job, Result, Row, STALE},
};
use std::collections::BTreeMap;

const BLUEZ: &str = "org.bluez";
const ADAPTER: &str = "org.bluez.Adapter1";
const DEVICE: &str = "org.bluez.Device1";
const ICON: &str = "aster-bluetooth";
const TITLE: &str = "Bluetooth Adapters";
const SCAN: &str =
    "To add a device, put it in pairing mode and select Scan. Discovery takes five seconds.";
type Objects = BTreeMap<Path, BTreeMap<String, Props>>;

#[derive(Clone, PartialEq)]
pub(super) struct Peer {
    path: Path,
    label: String,
    paired: bool,
    connected: bool,
    blocked: bool,
}

impl Peer {
    fn parse(path: &Path, props: &Props) -> Option<Self> {
        // Device1.Name is optional. A user-set Alias can be the only
        // readable name, even on an already paired headset. BlueZ also
        // supplies a dashed address as Alias for an unnamed radio. Keep
        // those anonymous devices out of this list of named devices.
        let label = ["Alias", "Name"]
            .into_iter()
            .filter_map(|key| value::<String>(props, key))
            .map(|name| clean(&name))
            .find(|name| !name.is_empty() && !address_label(name))?;
        Some(Self {
            path: path.clone(),
            label,
            paired: value(props, "Paired")?,
            connected: value(props, "Connected")?,
            blocked: value(props, "Blocked")?,
        })
    }

    pub(super) fn progress(&self) -> &'static str {
        if self.connected {
            "Disconnecting Bluetooth device…"
        } else if self.paired {
            "Connecting to the paired device…"
        } else {
            "Pairing… Check the Bluetooth prompt and verify any code."
        }
    }

    fn row(&self, job: &Job) -> Row {
        let state = if self.blocked {
            "Blocked by the desktop"
        } else if self.connected {
            "Connected"
        } else if self.paired {
            "Paired"
        } else {
            "Nearby · unpaired"
        };
        let row = Row::new(&self.label, job.label(state)).active(self.connected);
        if self.blocked {
            return row;
        }
        let (label, warning) = if self.connected {
            ("Disconnect", "Disconnect this device from the whole computer. Check that you still have keyboard and pointer access.")
        } else if self.paired {
            ("Connect", "Connect this paired device for the desktop.")
        } else {
            ("Pair", "Only pair your own device. Check any code in your desktop’s pairing prompt. BlueZ can remember this pairing.")
        };
        row.button(
            label,
            Action::Bluetooth(Command::Peer(self.clone())),
            Some(warning),
        )
    }
}

fn address_label(label: &str) -> bool {
    label.len() == 17
        && label.bytes().enumerate().all(|(i, b)| {
            if i % 3 == 2 {
                matches!(b, b'-' | b':')
            } else {
                b.is_ascii_hexdigit()
            }
        })
}

#[test]
fn bluetooth_accepts_user_aliases_without_listing_fallback_addresses() {
    use glib::ToVariant;
    let path = Path::try_from("/org/bluez/hci0/dev_00_11_22_33_44_55").unwrap();
    let mut props = Props::from([
        ("Paired".into(), true.to_variant()),
        ("Connected".into(), false.to_variant()),
        ("Blocked".into(), false.to_variant()),
        ("Alias".into(), "Desk headphones".to_variant()),
    ]);
    assert_eq!(Peer::parse(&path, &props).unwrap().label, "Desk headphones");
    for alias in ["", "00-11-22-33-44-55", "00:11:22:33:44:55"] {
        props.insert("Alias".into(), alias.to_variant());
        assert!(Peer::parse(&path, &props).is_none());
    }
    props.insert("Name".into(), "Studio".to_variant());
    assert_eq!(Peer::parse(&path, &props).unwrap().label, "Studio");
}

#[derive(Clone)]
pub(super) enum Command {
    Scan(Path),
    Power(Path, bool),
    Peer(Peer),
}

pub(super) fn cards(job: &Job) -> Vec<Card> {
    let missing = || Card::new(TITLE, ICON);
    let objects = Bus::open(job).and_then(|bus| {
        bus.call::<(Objects,)>(
            (BLUEZ, "/", "org.freedesktop.DBus.ObjectManager"),
            "GetManagedObjects",
            (),
        )
    });
    let Ok((objects,)) = objects else {
        return vec![missing().explain(
            "BlueZ is unavailable. Enable your desktop’s Bluetooth service to manage devices.",
        )];
    };
    let mut cards = Vec::new();
    for (path, interfaces) in &objects {
        let Some(adapter) = interfaces.get(ADAPTER) else {
            continue;
        };
        let Some(powered) = value::<bool>(adapter, "Powered") else {
            continue;
        };
        let name = clean(path.rsplit('/').next().unwrap_or("Adapter"));
        let mut card = Card::new(
            format!("{} · {name}", job.label("Adapter")),
            if powered { ICON } else { "aster-bluetooth-off" },
        );
        let mut radio = Row::new(
            job.label(if powered {
                "Bluetooth On"
            } else {
                "Bluetooth Off"
            }),
            job.label(if powered {
                "Ready for connections"
            } else {
                "Turn on to see paired devices"
            }),
        );
        if powered {
            radio = radio.button("Scan", Action::Bluetooth(Command::Scan(path.clone())), None);
        }
        radio = radio.button(if powered { "Turn Off" } else { "Turn On" },
            Action::Bluetooth(Command::Power(path.clone(), !powered)),
            Some("This changes Bluetooth for the whole computer. Turning it off can disconnect your keyboard or pointer."));
        card.rows.push(radio);
        if powered {
            let nearby = job.session.scanned.as_ref() == Some(path);
            let mut peers = objects
                .iter()
                .filter_map(|(key, entries)| {
                    let props = entries.get(DEVICE)?;
                    if value::<Path>(props, "Adapter")?.as_str() != path.as_str() {
                        return None;
                    }
                    let peer = Peer::parse(key, props)?;
                    (peer.paired || peer.connected || nearby).then_some(peer)
                })
                .collect::<Vec<_>>();
            peers.sort_by(|a, b| {
                (!a.connected, !a.paired, &a.label).cmp(&(!b.connected, !b.paired, &b.label))
            });
            card.note = Some(if peers.len() > 24 {
                "Showing 24 devices, with connected and paired devices first."
            } else if nearby {
                "Select Pair, then check the code in the desktop prompt. Nearby devices may stay listed briefly after they leave."
            } else {
                SCAN
            });
            card.rows
                .extend(peers.iter().take(24).map(|peer| peer.row(job)));
        }
        cards.push(card);
        if cards.len() == 4 {
            break;
        }
    }
    if cards.is_empty() {
        cards.push(missing().explain("No Bluetooth adapter reported by BlueZ."));
    }
    cards
}

pub(super) fn apply(job: &Job, command: Command) -> Result<&'static str> {
    let bus = Bus::open(job)?;
    match command {
        Command::Power(path, on) => {
            let adapter = (BLUEZ, path.as_str(), ADAPTER);
            if bus.get::<bool>(adapter, "Powered")? == on {
                return Err(STALE);
            }
            bus.set(adapter, "Powered", on)?;
            Ok("Bluetooth power change requested.")
        }
        Command::Scan(path) => {
            let adapter = (BLUEZ, path.as_str(), ADAPTER);
            if !bus.get::<bool>(adapter, "Powered")? {
                return Err(STALE);
            }
            bus.call::<()>(adapter, "StartDiscovery", ())?;
            // The bus connection is dedicated to this worker. If the page
            // unmaps during the wait, dropping it releases our lease too.
            if !cfg!(test) {
                job.pause(5_000)?;
            }
            bus.call::<()>(adapter, "StopDiscovery", ())?;
            Ok("Bluetooth scan complete. Check device names before pairing.")
        }
        Command::Peer(peer) => {
            let device = (BLUEZ, peer.path.as_str(), DEVICE);
            let latest = Peer::parse(&peer.path, &bus.props(device)?).ok_or(STALE)?;
            if peer != latest || latest.blocked {
                return Err(STALE);
            }
            let (method, notice) = if peer.connected {
                ("Disconnect", "Bluetooth device disconnected.")
            } else if peer.paired {
                ("Connect", "Bluetooth device connected.")
            } else {
                (
                    "Pair",
                    "Pairing complete. Choose Connect if the device is still disconnected.",
                )
            };
            bus.call::<()>(device, method, ())?;
            Ok(notice)
        }
    }
}
