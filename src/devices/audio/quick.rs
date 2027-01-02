//! The compact tray controls use the same bounded process reader and
//! verified numeric write targets as Settings, but only read the output.
use super::{
    pulse, run, wire, write, Change, Job, Kind, Node, Result, Target, Tool, FAILED, MISSING, STALE,
};
use crate::devices::model::Session;

#[derive(Clone)]
pub(crate) struct Output {
    node: Node,
    session: Session,
}

impl Output {
    pub(crate) fn level(&self) -> u16 {
        self.node.level
    }

    pub(crate) fn muted(&self) -> bool {
        self.node.muted
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Action {
    Read,
    Set(u8),
    Mute(bool),
}

// Keep tray support for older pactl versions without JSON. Resolve the
// default sink name to exactly one numeric ID before reading its channels.
fn legacy_output(job: &Job) -> Result<Node> {
    let default = run(job, Tool::Pulse, &["get-default-sink"])?;
    let sinks = run(job, Tool::Pulse, &["list", "short", "sinks"])?;
    let name = default.trim();
    let index = sink_id(&sinks, name).ok_or(FAILED)?;
    let id = index.to_string();
    let volume = run(job, Tool::Pulse, &["get-sink-volume", &id])?;
    let mute = run(job, Tool::Pulse, &["get-sink-mute", &id])?;
    let (level, muted) = levels(&volume, &mute).ok_or(FAILED)?;
    Ok(Node {
        kind: Kind::Output,
        target: Target::Pulse {
            id: index,
            serial: None,
            port: None,
        },
        name: name.into(),
        label: String::new(),
        level,
        muted,
        selected: true,
    })
}

fn sink_id(sinks: &str, name: &str) -> Option<u32> {
    if name.is_empty() || name.len() > 512 {
        return None;
    }
    let mut matches = sinks.lines().filter_map(|line| {
        let mut fields = line.split('\t');
        let id = fields.next()?;
        (fields.next()? == name).then_some(id)
    });
    let id = matches.next()?.parse().ok()?;
    (matches.next().is_none() && id != u32::MAX).then_some(id)
}

fn levels(volume: &str, state: &str) -> Option<(u16, bool)> {
    let mut values = volume
        .strip_prefix("Volume:")?
        .split_whitespace()
        .filter_map(|field| field.strip_suffix('%'));
    let (sum, count) = values.try_fold((0u32, 0u32), |(sum, n), value| {
        Some((sum.checked_add(value.parse::<u32>().ok()?)?, n + 1))
    })?;
    let level = u16::try_from(sum.checked_div(count)?).ok()?;
    let muted = match state.trim() {
        "Mute: yes" => true,
        "Mute: no" => false,
        _ => return None,
    };
    Some((level, muted))
}

fn selected(job: &Job, tool: Tool) -> Result<Node> {
    match tool {
        Tool::Wire => wire(job, Kind::Output),
        Tool::Pulse => match pulse(job, Kind::Output) {
            Ok(nodes) => nodes.into_iter().find(|n| n.selected).ok_or(FAILED),
            Err(FAILED) => legacy_output(job),
            Err(error) => Err(error),
        },
    }
}

pub(crate) fn request(
    previous: Option<Output>,
    action: Action,
    cancel: gio::Cancellable,
) -> Result<Output> {
    let (session, previous) = match previous {
        Some(output) => (output.session, Some(output.node)),
        None if matches!(action, Action::Read) => (Session::default(), None),
        None => return Err(MISSING),
    };
    let job = Job::new(cancel, session);
    let node = if let Some(previous) = previous {
        let tool = match previous.target {
            Target::Pulse { .. } => Tool::Pulse,
            Target::Wire { .. } => Tool::Wire,
        };
        let current = selected(&job, tool)?;
        let change = match action {
            Action::Read => None,
            Action::Set(level) => Some(Change::Volume(level)),
            Action::Mute(on) => Some(Change::Mute(on)),
        };
        if let Some(change) = change {
            if current != previous {
                return Err(STALE);
            }
            write(&job, &current, change)?;
            // A different provider must never retry a failed write.
            selected(&job, tool)?
        } else {
            current
        }
    } else {
        selected(&job, Tool::Pulse).or_else(|_| selected(&job, Tool::Wire))?
    };
    Ok(Output {
        node,
        session: job.session,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_sink_identity_and_levels_must_be_unambiguous() {
        let list = "2\tinternal\tfoo\n7\tusb\tbar\n";
        assert_eq!(sink_id(list, "usb"), Some(7));
        assert_eq!(sink_id(list, "us"), None);
        assert!(sink_id(&list.repeat(2), "usb").is_none());
        assert_eq!(
            levels(
                "Volume: left: 100 / 40% / 0 dB, right: 124 / 60% / 0 dB\n",
                "Mute: yes"
            ),
            Some((50, true))
        );
        assert!(levels("Volume: 0 / ?%", "Mute: yes").is_none());
        assert!(levels("Volume: 48%", "Mute: maybe").is_none());
    }

    #[test]
    fn quick_output_rechecks_mixer_before_writing_and_reads_back() {
        let request = |previous, action| super::request(previous, action, gio::Cancellable::new());
        let first = request(None, Action::Read).unwrap();
        let changed = request(Some(first.clone()), Action::Set(29)).unwrap();
        assert_eq!(changed.level(), 29);
        assert!(matches!(
            request(Some(first), Action::Mute(true)),
            Err(STALE)
        ));
        assert_eq!(
            changed.session.fixture.lock().unwrap().writes,
            ["set-sink-volume"]
        );
        assert!(request(Some(changed), Action::Mute(true)).unwrap().muted());
    }

    #[test]
    fn dismissed_tray_cannot_write_a_pending_change() {
        use gio::prelude::*;
        let first = request(None, Action::Read, gio::Cancellable::new()).unwrap();
        let cancel = gio::Cancellable::new();
        cancel.cancel();
        assert!(request(Some(first.clone()), Action::Set(27), cancel).is_err());
        assert!(first.session.fixture.lock().unwrap().writes.is_empty());
    }
}
