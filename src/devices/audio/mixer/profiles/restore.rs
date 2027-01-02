//! Restore at stream creation or a real output reconnect. Changes made
//! later in an app or App Mixer prevail for the lifetime of that stream.
use super::super::{
    read, App, Change, Instance, Job, Key, Output, Request, Result, Snapshot, Stream, FAILED, STALE,
};
use super::store::{independent, Profile, Settings};
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub(super) struct Stamp {
    destination: Option<(u32, Option<u64>)>,
    streams: Vec<Instance>,
}
pub(super) type Seen = BTreeMap<Key, Stamp>;

/// The controller commits each attempted generation, even if readback
/// fails. Don't turn an ambiguous write into a retry loop on every event.
pub(super) struct Observation {
    pub snapshot: Result<Snapshot>,
    pub seen: Seen,
    pub failed: Vec<Key>,
    pub applied: Vec<Key>,
}

struct Plan<'a> {
    profile: &'a Profile,
    app: App,
    output: Option<Output>,
    selected: Vec<Stream>,
    stamp: Stamp,
}

impl Plan<'_> {
    fn ready(&self, data: &Snapshot) -> bool {
        data.apps
            .iter()
            .find(|app| app.key == self.profile.key)
            .is_some_and(|app| independent(data, app))
            && self
                .profile
                .output
                .as_ref()
                .is_none_or(|device| device.resolve(data) == self.output.as_ref())
    }

    fn restore(&self, job: &Job, data: &mut Snapshot) -> Result<()> {
        let mut current = self.app.clone();
        let mut step = |change: Change, selection: &[Stream]| -> Result<()> {
            if selection.is_empty() {
                return Ok(());
            }
            let request = Request {
                app: current.clone(),
                change,
            };
            let next = request.apply_selected(job, selection, |data| self.ready(data))?;
            current = request.current(&next)?.clone();
            *data = next;
            Ok(())
        };
        let level = self.profile.level;
        if let Some(destination) = self.output.as_ref() {
            let moving: Vec<_> = self
                .selected
                .iter()
                .filter(|s| s.sink != destination.id)
                .cloned()
                .collect();
            // A loud stream must not arrive at headphones before the
            // requested attenuation. A boost waits for a verified move.
            let lower: Vec<_> = moving
                .iter()
                .filter(|s| s.levels.iter().any(|v| *v > u16::from(level)))
                .cloned()
                .collect();
            step(Change::Level(level), &lower)?;
            step(Change::Move(destination.clone()), &moving)?;
        }
        // Some servers restore a remembered level when moving a stream.
        // Only set the final level while the selected output still matches.
        let on_target = |stream: &Stream| self.output.as_ref().is_none_or(|o| o.id == stream.sink);
        for target in &self.selected {
            let stream = current
                .streams
                .iter()
                .find(|s| s.same_instance(target))
                .ok_or(STALE)?;
            if !on_target(stream) {
                return Err(STALE);
            }
        }
        let request = Request {
            app: current,
            change: Change::Level(level),
        };
        if request.app.streams.iter().any(|s| {
            self.selected.iter().any(|t| s.same_instance(t)) && !s.matches(&request.change)
        }) {
            *data = request.apply_selected(job, &self.selected, |data| self.ready(data))?;
        }
        let received = request.current(data)?;
        if !self.ready(data)
            || received
                .streams
                .iter()
                .filter(|s| self.selected.iter().any(|t| s.same_instance(t)))
                .any(|s| !on_target(s) || !s.matches(&request.change))
        {
            return Err(FAILED);
        }
        Ok(())
    }
}

pub(super) fn update(
    job: &Job,
    settings: &Settings,
    previous: Seen,
    explicit: Option<&Key>,
) -> Observation {
    let mut observation = Observation {
        snapshot: read(job),
        seen: previous,
        failed: Vec::new(),
        applied: Vec::new(),
    };
    let Ok(snapshot) = &observation.snapshot else {
        return observation;
    };
    let mut plans = Vec::new();
    let mut seen = Seen::new();
    for profile in &settings.profiles {
        let requested = explicit == Some(&profile.key);
        if !requested && !settings.automatic {
            continue;
        }
        let Some(app) = snapshot.apps.iter().find(|a| a.key == profile.key) else {
            // If a partial list temporarily suppressed an app, keep its
            // stamp to avoid replaying a profile over a manual adjustment.
            if snapshot.skipped {
                if let Some(stamp) = observation.seen.get(&profile.key) {
                    seen.insert(profile.key.clone(), stamp.clone());
                }
            }
            continue;
        };
        if !independent(snapshot, app) {
            continue;
        }
        let output = match &profile.output {
            Some(device) => match device.resolve(snapshot) {
                Some(output) => Some(output),
                // Leave the fallback untouched, including its volume.
                None => continue,
            },
            None => None,
        };
        let destination = output.map(|o| (o.id, o.serial));
        let old = observation
            .seen
            .get(&app.key)
            .filter(|s| s.destination == destination);
        let selected: Vec<_> = app
            .streams
            .iter()
            .filter(|stream| {
                requested || old.is_none_or(|prior| !prior.streams.contains(&stream.instance()))
            })
            .cloned()
            .collect();
        let stamp = Stamp {
            destination,
            streams: app.streams.iter().map(Stream::instance).collect(),
        };
        if selected.is_empty() {
            seen.insert(app.key.clone(), stamp);
        } else {
            // A previous plan can lose the service before this one is
            // attempted. Preserve only the earlier generation until then.
            if let Some(old) = old {
                seen.insert(app.key.clone(), old.clone());
            }
            plans.push(Plan {
                profile,
                app: app.clone(),
                output: output.cloned(),
                selected,
                stamp,
            });
        }
    }
    observation.seen = seen;
    for plan in plans {
        let Ok(data) = &mut observation.snapshot else {
            break;
        };
        if plan.restore(job, data).is_ok() {
            observation.applied.push(plan.profile.key.clone());
        } else {
            observation.failed.push(plan.profile.key.clone());
            // A partial change is possible. Show only a fresh observation.
            observation.snapshot = read(job);
        }
        observation
            .seen
            .insert(plan.profile.key.clone(), plan.stamp);
    }
    observation
}
