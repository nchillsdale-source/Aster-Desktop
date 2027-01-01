//! Playback only. Group related streams by application identity and never
//! display media titles, command lines or the contents of an application.
//! The app label is presentation text, never a command target.
mod panel;
#[cfg(test)]
mod tests;
pub(in crate::devices) use panel::widget;

use super::{clean, run, Job, Result, Tool};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashSet};

const UNAVAILABLE: &str =
    "App Mixer needs a local PulseAudio or PipeWire Pulse service and pactl with JSON support.";
const STALE: &str =
    "Playback or the selected output changed. Check the current settings and try again.";
const FAILED: &str = "Could not verify the change. Check the levels and outputs below.";

#[derive(Clone, Debug, Eq, PartialEq)]
struct Output {
    id: u32,
    serial: Option<u64>,
    name: String,
    label: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
enum Key {
    App(String, String),
    Program(String, String),
    Client(u32, Option<u64>),
    Single(u32),
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct Stream {
    id: u32,
    serial: Option<u64>,
    client: Option<u32>,
    pid: Option<u64>,
    sink: u32,
    levels: Vec<u16>,
    muted: bool,
}

impl Stream {
    fn same_instance(&self, other: &Self) -> bool {
        (self.id, self.serial, self.client, self.pid)
            == (other.id, other.serial, other.client, other.pid)
    }

    fn matches(&self, change: &Change) -> bool {
        match change {
            Change::Level(level) => self.levels.iter().all(|&n| n == u16::from(*level)),
            Change::Mute(mute) => self.muted == *mute,
            Change::Move(output) => self.sink == output.id,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct App {
    key: Key,
    name: String,
    streams: Vec<Stream>,
}

impl App {
    fn level(&self) -> u16 {
        self.streams
            .iter()
            .flat_map(|s| &s.levels)
            .copied()
            .max()
            .unwrap_or(0)
    }

    fn muted(&self) -> bool {
        self.streams.iter().all(|s| s.muted)
    }

    fn sink(&self) -> Option<u32> {
        let first = self.streams.first()?.sink;
        self.streams
            .iter()
            .all(|s| s.sink == first)
            .then_some(first)
    }
}

#[derive(Debug, Default)]
struct Snapshot {
    outputs: Vec<Output>,
    apps: Vec<App>,
    skipped: bool,
}

enum Change {
    Level(u8),
    Mute(bool),
    Move(Output),
}

struct Request {
    app: App,
    change: Change,
}

fn number(value: &Value) -> Option<u64> {
    value.as_u64().or_else(|| value.as_str()?.parse().ok())
}

fn index(value: &Value) -> Option<u32> {
    u32::try_from(number(value)?)
        .ok()
        .filter(|id| *id != u32::MAX)
}

fn property(value: &Value) -> Option<&str> {
    value
        .as_str()
        .filter(|s| !s.trim().is_empty() && s.len() <= 512)
}

fn output(info: &Value) -> Option<Output> {
    let name = property(&info["name"])?;
    let serial = &info["properties"]["object.serial"];
    Some(Output {
        id: index(&info["index"])?,
        serial: if serial.is_null() {
            None
        } else {
            Some(number(serial)?)
        },
        name: name.into(),
        label: clean(property(&info["description"]).unwrap_or(name)),
    })
}

// Identify a group even if this stream's level, mute or output is unreadable.
// A partial group must not offer controls for the whole application.
fn identity(info: &Value) -> Option<(Key, String)> {
    let properties = &info["properties"];
    let app = property(&properties["application.id"]);
    let binary = property(&properties["application.process.binary"]);
    let label = property(&properties["application.name"])
        .or(binary)
        .or(app)
        .unwrap_or_default();
    let key = if let Some(app) = app {
        Key::App(app.into(), binary.unwrap_or_default().into())
    } else if let Some(binary) = binary {
        Key::Program(binary.into(), label.into())
    } else if let Some(client) = index(&info["client"]) {
        Key::Client(client, number(&properties["application.process.id"]))
    } else {
        Key::Single(index(&info["index"])?)
    };
    Some((key, clean(label.trim())))
}

fn stream(info: &Value) -> Option<Stream> {
    let properties = &info["properties"];
    let id = index(&info["index"])?;
    let client = index(&info["client"]);
    let pid = number(&properties["application.process.id"]);
    let serial = &properties["object.serial"];
    let serial = if serial.is_null() {
        None
    } else {
        Some(number(serial)?)
    };
    // Do not target an anonymous or internal stream by its index alone.
    if serial.is_none() && client.is_none() {
        return None;
    }
    Some(Stream {
        id,
        serial,
        client,
        pid,
        sink: index(&info["sink"])?,
        levels: super::levels(info)?,
        muted: info["mute"].as_bool()?,
    })
}

fn parse(sinks: &Value, inputs: &Value) -> Result<Snapshot> {
    let mut result = Snapshot::default();
    let mut ids = HashSet::new();
    for sink in sinks.as_array().ok_or(UNAVAILABLE)? {
        if index(&sink["index"]).is_some_and(|id| !ids.insert(id)) {
            return Err(UNAVAILABLE);
        }
        if let Some(output) = output(sink) {
            if result.outputs.len() >= 64 {
                return Err(UNAVAILABLE);
            }
            result.outputs.push(output);
        }
    }
    result.outputs.sort_by_key(|s| s.id);
    let mut groups = BTreeMap::new();
    let mut incomplete = BTreeSet::new();
    ids.clear();
    for input in inputs.as_array().ok_or(UNAVAILABLE)? {
        if index(&input["index"]).is_some_and(|id| !ids.insert(id)) {
            return Err(UNAVAILABLE);
        }
        let Some((key, name)) = identity(input) else {
            result.skipped = true;
            continue;
        };
        // A nameless client can still match a named sibling by client ID
        // and PID. Suppress the group even when its name is unreadable.
        let Some(stream) = stream(input).filter(|_| !name.is_empty()) else {
            incomplete.insert(key);
            result.skipped = true;
            continue;
        };
        groups
            .entry(key.clone())
            .or_insert_with(|| App {
                key,
                name,
                streams: Vec::new(),
            })
            .streams
            .push(stream);
    }
    for mut app in groups.into_values() {
        // Never present half of a group as if it controlled the whole app.
        if incomplete.contains(&app.key) || app.streams.len() > 32 || result.apps.len() >= 32 {
            result.skipped = true;
            continue;
        }
        app.streams.sort_by_key(|s| s.id);
        result.apps.push(app);
    }
    result
        .apps
        .sort_by_cached_key(|app| app.name.to_lowercase());
    Ok(result)
}

fn list(job: &Job, what: &str) -> Result<Value> {
    let text = run(job, Tool::Pulse, &["--format=json", "list", what]).map_err(|_| UNAVAILABLE)?;
    serde_json::from_str(&text).map_err(|_| UNAVAILABLE)
}

fn read(job: &Job) -> Result<Snapshot> {
    // Keep stream identity checks immediately before any possible write.
    parse(&list(job, "sinks")?, &list(job, "sink-inputs")?)
}

fn poll(job: &Job) -> Result<Snapshot> {
    // No playback means no routing controls. Skip the second pactl process
    // on idle refreshes. A write always does its own full preflight above.
    let inputs = list(job, "sink-inputs")?;
    if inputs.as_array().ok_or(UNAVAILABLE)?.is_empty() {
        return Ok(Snapshot::default());
    }
    parse(&list(job, "sinks")?, &inputs)
}

impl Request {
    fn current<'a>(&self, snapshot: &'a Snapshot) -> Result<&'a App> {
        if let Change::Move(target) = &self.change {
            if !snapshot.outputs.contains(target) {
                return Err(STALE);
            }
        }
        let app = snapshot
            .apps
            .iter()
            .find(|a| a.key == self.app.key)
            .ok_or(STALE)?;
        if app.streams.len() != self.app.streams.len()
            || !app
                .streams
                .iter()
                .zip(&self.app.streams)
                .all(|(a, b)| a.same_instance(b))
        {
            return Err(STALE);
        }
        Ok(app)
    }

    fn apply(&self, job: &Job) -> Result<Snapshot> {
        // Check the entire group first. A stream can disappear, move or
        // get a new owner while the slider is being edited.
        let mut snapshot = read(job)?;
        if self.current(&snapshot)? != &self.app {
            return Err(STALE);
        }
        let (verb, value) = match &self.change {
            Change::Level(level) if *level <= 100 => ("set-sink-input-volume", format!("{level}%")),
            Change::Mute(muted) => ("set-sink-input-mute", u8::from(*muted).to_string()),
            Change::Move(output) => ("move-sink-input", output.id.to_string()),
            _ => return Err(STALE),
        };
        for (i, saved) in self.app.streams.iter().enumerate() {
            let stream = &self.current(&snapshot)?.streams[i];
            if stream.matches(&self.change) {
                continue;
            }
            if stream != saved {
                return Err(STALE);
            }
            run(job, Tool::Pulse, &[verb, &stream.id.to_string(), &value]).map_err(|_| FAILED)?;
            // Some servers update related streams together. Re-read the
            // group before touching another ID. Never replay a failed write.
            snapshot = read(job)?;
        }
        self.verified(&snapshot)?;
        Ok(snapshot)
    }

    fn verified(&self, snapshot: &Snapshot) -> Result<()> {
        if self
            .current(snapshot)?
            .streams
            .iter()
            .all(|s| s.matches(&self.change))
        {
            Ok(())
        } else {
            Err(FAILED)
        }
    }
}
