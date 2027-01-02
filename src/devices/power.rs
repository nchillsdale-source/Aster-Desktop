//! Battery and panel snapshots are independent. Missing UPower must not
//! disable an otherwise working backlight. Only logind can write a level.
use super::{
    bus::{value, Bus, Endpoint, Path, Props},
    model::{clean, Action, Card, Job, Result, Row, STALE},
};
use std::{fs, io::Read};

const LOGIN: Endpoint = (
    "org.freedesktop.login1",
    "/org/freedesktop/login1/session/auto",
    "org.freedesktop.login1.Session",
);
const UP: &str = "org.freedesktop.UPower";
const PPD: &str = "org.freedesktop.UPower.PowerProfiles";
const LEGACY: &str = "net.hadess.PowerProfiles";
const SERVICES: [Endpoint; 2] = [
    (PPD, "/org/freedesktop/UPower/PowerProfiles", PPD),
    (LEGACY, "/net/hadess/PowerProfiles", LEGACY),
];
const PROFILES: [(&str, &str, &str); 3] = [
    ("power-saver", "Power Saver", "Reduce energy use"),
    ("balanced", "Balanced", "Everyday use"),
    ("performance", "Performance", "Higher power use and heat"),
];

#[derive(Clone, PartialEq)]
pub(super) struct Light {
    pub name: String,
    pub maximum: u32,
    pub level: u32,
}

#[derive(Clone)]
pub(super) enum Command {
    Brightness(Light, u8),
    Profile(Endpoint<'static>, String, &'static str),
}

/// Let D-Bus activate just these read-only entry points on the power page.
/// The rest of the shell can start without a power service or a system bus.
pub(super) fn on_demand(service: &str, method: &str) -> bool {
    matches!(
        (service, method),
        (UP, "GetDisplayDevice") | (PPD | LEGACY, "GetAll")
    )
}

fn battery(job: &Job, bus: &Bus) -> Result<Option<(u8, String)>> {
    let (path,): (Path,) = bus.call((UP, "/org/freedesktop/UPower", UP), "GetDisplayDevice", ())?;
    let device = (UP, path.as_str(), "org.freedesktop.UPower.Device");
    if !bus.get::<bool>(device, "IsPresent")? {
        return Ok(None);
    }
    let percent = bus.get::<f64>(device, "Percentage")?;
    if !(0.0..=100.).contains(&percent) {
        return Err(STALE);
    }
    let (state, estimate) = match bus.get::<u32>(device, "State")? {
        1 => ("Charging", Some(("TimeToFull", "until full"))),
        2 => ("On battery", Some(("TimeToEmpty", "remaining"))),
        3 => ("Empty", None),
        4 => ("Fully charged", None),
        5 => ("Waiting to charge", None),
        6 => ("Waiting to discharge", None),
        _ => ("Charge state unavailable", None),
    };
    let state = job.label(state);
    let detail = estimate
        .and_then(|(key, suffix)| {
            let minutes = bus.get::<i64>(device, key).ok()? / 60;
            (1..=10080).contains(&minutes).then(|| {
                format!(
                    "{state} · {} {} h {} min {}",
                    job.label("about"),
                    minutes / 60,
                    minutes % 60,
                    job.label(suffix)
                )
            })
        })
        .unwrap_or_else(|| state.to_owned());
    Ok(Some((percent.round() as u8, detail)))
}

/// Only kernel-provided backlight class entries. Never turn a slider into
/// an arbitrary filename. Reads are capped even with unusual drivers.
fn backlights(root: &std::path::Path) -> Vec<Light> {
    let Ok(entries) = fs::read_dir(root) else {
        return Vec::new();
    };
    let mut result = entries
        .take(8)
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            if !name
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"-_.:".contains(&c))
            {
                return None;
            }
            let number = |key: &str| {
                let mut text = String::new();
                fs::File::open(entry.path().join(key))
                    .ok()?
                    .take(32)
                    .read_to_string(&mut text)
                    .ok()?;
                text.trim().parse::<u32>().ok()
            };
            let maximum = number("max_brightness")?;
            let level = number("brightness")?;
            (maximum > 0 && level <= maximum).then_some(Light {
                name,
                maximum,
                level,
            })
        })
        .collect::<Vec<_>>();
    result.sort_by(|a, b| a.name.cmp(&b.name));
    result
}

fn lights(_job: &Job) -> Vec<Light> {
    #[cfg(test)]
    if cfg!(test) {
        return vec![_job.session.fixture.lock().unwrap().panel.clone()];
    }
    backlights(std::path::Path::new("/sys/class/backlight"))
}

fn can_adjust(bus: &Bus) -> bool {
    bus.get::<bool>(LOGIN, "Active") == Ok(true) && bus.get::<bool>(LOGIN, "Remote") == Ok(false)
}

fn brightness(job: &Job, bus: Option<&Bus>) -> Card {
    let mut card = Card::new("Display Brightness", "aster-brightness");
    let lights = lights(job);
    if lights.is_empty() {
        return card
            .explain("No built-in backlight detected. Use Displays to dim the picture in Aster, or adjust the monitor’s own brightness.");
    }
    let enabled = bus.is_some_and(can_adjust);
    for light in lights {
        let level = ((u64::from(light.level) * 100 + u64::from(light.maximum) / 2)
            / u64::from(light.maximum)) as u16;
        let mut row = Row::new(
            clean(&light.name),
            format!("{level}% · {}", job.label("panel backlight")),
        );
        if enabled {
            row = row.slider(
                level,
                5,
                Action::Power(Command::Brightness(light, level as u8)),
            );
        }
        card.rows.push(row);
    }
    if !enabled {
        card.note = Some("Brightness changes need an active local logind session.");
    } else {
        card.note = Some("Use Set to apply a level from 5% to 100% to the built-in display.");
    }
    card
}

fn profiles(bus: &Bus, endpoint: Endpoint<'static>) -> Result<(String, Vec<String>, bool)> {
    // Fetch one consistent snapshot instead of mixing separate reads
    // across a profile change or a service restart.
    let props = bus.props(endpoint)?;
    let active = value(&props, "ActiveProfile").ok_or(STALE)?;
    let choices = value::<Vec<Props>>(&props, "Profiles")
        .ok_or(STALE)?
        .iter()
        .take(12)
        .filter_map(|entry| value::<String>(entry, "Profile"))
        .collect();
    let degraded = value::<String>(&props, "PerformanceDegraded").is_some_and(|s| !s.is_empty());
    Ok((active, choices, degraded))
}

fn profile_card(job: &Job, bus: Option<&Bus>) -> Card {
    let mut card = Card::new("Power Profile", "aster-profile");
    for endpoint in SERVICES {
        let Some((current, choices, degraded)) = bus.and_then(|b| profiles(b, endpoint).ok())
        else {
            continue;
        };
        for (id, title, description) in PROFILES {
            if !choices.iter().any(|item| item == id) {
                continue;
            }
            let selected = id == current;
            let detail = if id == "performance" && degraded {
                "Performance currently limited by hardware"
            } else {
                description
            };
            let detail = job.label(detail);
            let mut row = Row::new(
                job.label(title),
                if selected {
                    format!("{} · {detail}", job.label("Active"))
                } else {
                    detail.into()
                },
            )
            .active(selected);
            if !selected {
                row = row.button("Use", Action::Power(Command::Profile(endpoint, current.clone(), id)),
                    Some("Switch this computer’s power profile? This can override temporary requests from other apps."));
            }
            card.rows.push(row);
        }
        if !card.rows.is_empty() {
            return card;
        }
    }
    card.explain("No supported power profiles reported. This needs power-profiles-daemon or a compatible service.")
}

pub(super) fn cards(job: &Job) -> Vec<Card> {
    let bus = Bus::open(job).ok();
    let mut power = Card::new("Battery", "aster-battery");
    match bus.as_ref().and_then(|b| battery(job, b).ok()) {
        Some(Some(reading)) => power.charge = Some(reading),
        Some(None) => power.note = Some("No system battery or UPS reported."),
        None => power.note = Some(
            "UPower did not report battery status. Check System for available power information.",
        ),
    }
    vec![
        power,
        brightness(job, bus.as_ref()),
        profile_card(job, bus.as_ref()),
    ]
}

pub(super) fn apply(job: &Job, cmd: Command) -> Result<&'static str> {
    let bus = Bus::open(job)?;
    match cmd {
        Command::Profile(endpoint, old, target) => {
            let (active, choices, _) = profiles(&bus, endpoint)?;
            if active != old || !choices.iter().any(|id| id == target) {
                return Err(STALE);
            }
            bus.set(endpoint, "ActiveProfile", target)?;
            Ok("Power profile requested. The service reports the active choice below.")
        }
        Command::Brightness(light, level) => {
            if !can_adjust(&bus) || !lights(job).contains(&light) {
                return Err(STALE);
            }
            // Keep a real non-zero hardware step, even with coarse panels.
            let level = ((u64::from(light.maximum) * u64::from(level.clamp(5, 100)) + 50) / 100)
                .max(1) as u32;
            bus.call::<()>(LOGIN, "SetBrightness", ("backlight", light.name, level))?;
            Ok("Brightness requested. Refresh if the panel is still adjusting.")
        }
    }
}

#[cfg(test)]
#[test]
fn driver_ranges_are_checked_in_an_isolated_backlight_tree() {
    let dir = tempfile::tempdir().unwrap();
    for (name, level, max) in [
        ("panel0", "512", "1024"),
        ("broken", "9", "0"),
        ("outside", "256", "255"),
        ("bogus", "?", "?"),
    ] {
        let root = dir.path().join(name);
        fs::create_dir(&root).unwrap();
        fs::write(root.join("brightness"), level).unwrap();
        fs::write(root.join("max_brightness"), max).unwrap();
    }
    let lights = backlights(dir.path());
    assert_eq!(lights.len(), 1);
    assert_eq!(lights[0].name, "panel0");
    assert_eq!(lights[0].level, 512);
}

#[test]
fn on_demand_read_does_not_extend_to_devices_or_writes() {
    assert!(on_demand(UP, "GetDisplayDevice"));
    assert!(on_demand(PPD, "GetAll"));
    assert!(on_demand(LEGACY, "GetAll"));
    assert!(!on_demand(PPD, "Set"));
    assert!(!on_demand("org.bluez", "GetAll"));
    assert!(!on_demand("org.freedesktop.NetworkManager", "GetAll"));
}
