//! Short-lived window streams for the visible Alt+Tab ring. The shell owns
//! the view. Workers own the private Wayland connections, never GTK widgets.
//! Removing a card cancels its read, even when a different window with an
//! identical caption takes its place before the compositor replies.
#[cfg(test)]
mod tests;
use super::{allowed, HUB};
use crate::portals::{frames, live::Pixels};
use gdk_pixbuf::Pixbuf;
use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

const RETAINED_PIXELS: u64 = 10 * 1024 * 1024;
const MAX_READS: usize = 2;
const POLL: Duration = Duration::from_millis(20);

#[derive(Clone)]
pub(crate) struct Target {
    pub id: u32,
    pub lease: u64,
    pub source: String,
    pub distance: u32,
}

impl Target {
    pub(crate) fn matches(&self, other: &Self) -> bool {
        self.id == other.id && self.lease == other.lease && self.source == other.source
    }

    fn interval(&self, evicted: bool) -> Duration {
        // An evicted session must read a complete frame next time. Avoid
        // repeatedly reopening large background windows at foreground rates.
        Duration::from_millis(match (self.distance, evicted) {
            (0, _) => 64,
            (1, false) => 128,
            (_, false) => 240,
            (1, true) => 360,
            (_, true) => 560,
        })
    }
}

pub(crate) trait Receiver {
    fn current(&self, target: &Target) -> bool;
    fn update(&self, target: &Target, frame: Option<Pixbuf>);
    fn revoked(&self);
}

// Count work even when the user ends a turn and immediately starts another.
// The counter belongs to the shell's main thread, as do both RAII endpoints.
thread_local! {
    static READING: Cell<usize> = const { Cell::new(0) };
}

struct Permit;

impl Permit {
    fn reserve() -> Option<Self> {
        READING.with(|count| {
            if count.get() >= MAX_READS {
                return None;
            }
            count.set(count.get() + 1);
            Some(Self)
        })
    }
}

impl Drop for Permit {
    fn drop(&mut self) {
        READING.with(|count| count.set(count.get() - 1));
    }
}

#[derive(Default)]
struct Reader {
    stream: Option<frames::Stream>,
    cost: u64,
    previous: Option<Pixels>,
}

impl Reader {
    fn read(mut self, id: &str, stop: &AtomicBool) -> Result<(Self, Option<Pixels>), &'static str> {
        if self.stream.is_none() {
            self.stream = Some(frames::thumbnail(id, stop)?);
        }
        let stream = self.stream.as_mut().ok_or(frames::CHANGED)?;
        let frame = stream.next_reuse(stop, Vec::new(), None)?;
        self.cost = u64::from(frame.width) * u64::from(frame.height);
        if stream.unchanged() || stop.load(Ordering::Acquire) {
            return Ok((self, None));
        }
        let pixels = Pixels::fit(frame, (1024, 600))?;
        // Damage can include a window's shadow or an area outside its
        // visible content. Avoid rasterization and GL uploads in that case.
        if self.previous.as_ref() == Some(&pixels) {
            return Ok((self, None));
        }
        self.previous = Some(pixels.clone());
        Ok((self, Some(pixels)))
    }
}

struct Slot {
    target: Target,
    cancel: Arc<AtomicBool>,
    // Absent while reading or after a permanent refusal.
    reader: Option<Reader>,
    last: Option<Instant>,
    resizing: u8,
}

impl Slot {
    fn new(target: Target) -> Self {
        Self {
            target,
            cancel: Arc::default(),
            reader: Some(Reader::default()),
            last: None,
            resizing: 0,
        }
    }

    fn deadline(&self) -> Option<Instant> {
        let reader = self.reader.as_ref()?;
        let evicted = reader.stream.is_none() && reader.previous.is_some();
        self.last.map(|last| last + self.target.interval(evicted))
    }

    fn ready(&self, now: Instant) -> bool {
        self.reader.is_some() && self.deadline().is_none_or(|due| due <= now)
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
}

// At most two reads in flight (each bounded by frames::thumbnail) plus
// one 4K-sized pixel budget across *all* idle streams. Keep the closest
// ones open for damage tracking. Eviction releases the full-size Wayland
// buffer, retaining only the small current image for comparison.
fn trim(slots: &mut [Slot]) {
    let mut remaining = RETAINED_PIXELS;
    for reader in slots.iter_mut().filter_map(|s| s.reader.as_mut()) {
        if reader.cost > remaining {
            reader.stream.take();
            reader.cost = 0;
        }
        remaining -= reader.cost;
    }
}

pub(crate) struct Cards {
    receiver: Weak<dyn Receiver>,
    slots: RefCell<Vec<Slot>>,
    timer: RefCell<Option<glib::SourceId>>,
    stopped: Cell<bool>,
}

impl Cards {
    pub(crate) fn open(receiver: Rc<dyn Receiver>) -> Option<Rc<Self>> {
        HUB.with(|hub| {
            allowed(hub)?;
            if hub.previews.cards.borrow().upgrade().is_some() {
                return None;
            }
            hub.previews.stop_hover();
            allowed(hub)?;
            let deck = Rc::new(Self {
                receiver: Rc::downgrade(&receiver),
                slots: RefCell::default(),
                timer: RefCell::default(),
                stopped: Cell::new(false),
            });
            hub.previews.cards.replace(Rc::downgrade(&deck));
            let weak = Rc::downgrade(&deck);
            deck.timer
                .replace(Some(glib::timeout_add_local(POLL, move || {
                    let Some(deck) = weak.upgrade() else {
                        return glib::ControlFlow::Break;
                    };
                    deck.fill();
                    glib::ControlFlow::Continue
                })));
            Some(deck)
        })
    }

    pub(crate) fn set(self: &Rc<Self>, mut targets: Vec<Target>) {
        if self.stopped.get() {
            return;
        }
        targets.sort_by_key(|t| t.distance);
        targets.truncate(crate::svg::carousel_gpu::MAX_CARDS);
        let mut old = self.slots.take();
        let mut next = Vec::with_capacity(targets.len());
        for target in targets {
            if let Some(i) = old.iter().position(|s| s.target.matches(&target)) {
                let mut slot = old.swap_remove(i);
                if target.distance == 0 && slot.target.distance != 0 {
                    slot.last = None;
                }
                slot.target = target;
                next.push(slot);
            } else {
                next.push(Slot::new(target));
            }
        }
        drop(old);
        trim(&mut next);
        self.slots.replace(next);
        self.fill();
    }

    pub(super) fn revoke(&self) {
        if !self.stopped.replace(true) {
            self.slots.borrow_mut().clear();
            if let Some(receiver) = self.receiver.upgrade() {
                receiver.revoked();
            }
        }
    }

    fn authorized(self: &Rc<Self>) -> bool {
        !self.stopped.get()
            && HUB.with(|hub| {
                allowed(hub).is_some()
                    && hub
                        .previews
                        .cards
                        .borrow()
                        .upgrade()
                        .is_some_and(|current| Rc::ptr_eq(&current, self))
            })
    }

    fn fill(self: &Rc<Self>) {
        if !self.authorized() {
            self.revoke();
            return;
        }
        let Some(receiver) = self.receiver.upgrade() else {
            return;
        };
        while let Some(permit) = Permit::reserve() {
            let now = Instant::now();
            let mut slots = self.slots.borrow_mut();
            // Prioritize new cards before refreshing the ones already
            // displayed. Distances are relative to the current selection.
            let Some(slot) = slots
                .iter_mut()
                .filter(|s| s.ready(now))
                .min_by_key(|s| (s.deadline(), s.target.distance))
            else {
                return;
            };
            let Some(reader) = slot.reader.take() else {
                return;
            };
            let target = slot.target.clone();
            let stop = slot.cancel.clone();
            slot.last = Some(now);
            drop(slots);
            if !receiver.current(&target) {
                receiver.update(&target, None);
                continue;
            }
            let weak = Rc::downgrade(self);
            glib::spawn_future_local(async move {
                let source = target.source.clone();
                let cancelled = stop.clone();
                let result = gio::spawn_blocking(move || reader.read(&source, &cancelled))
                    .await
                    .unwrap_or(Err("Preview stopped"));
                drop(permit);
                let Some(deck) = weak.upgrade().filter(|d| d.authorized()) else {
                    return;
                };
                if !stop.load(Ordering::Acquire) {
                    deck.complete(&target, &stop, result);
                }
                deck.fill();
            });
        }
    }

    fn complete(
        &self,
        target: &Target,
        stop: &Arc<AtomicBool>,
        result: Result<(Reader, Option<Pixels>), &'static str>,
    ) {
        let Some(receiver) = self.receiver.upgrade() else {
            return;
        };
        let mut slots = self.slots.borrow_mut();
        let Some(slot) = slots.iter_mut().find(|s| Arc::ptr_eq(&s.cancel, stop)) else {
            return;
        };
        if !receiver.current(target) {
            drop(slots);
            receiver.update(target, None);
            return;
        }
        let pixels = match result {
            Ok((reader, pixels)) => {
                slot.resizing = 0;
                slot.reader = Some(reader);
                trim(&mut slots);
                let Some(frame) = pixels else { return };
                Some(frame.pixbuf())
            }
            Err(frames::CHANGED) if slot.resizing < 3 => {
                // Discard the old geometry immediately. Only this exact
                // source can be reopened. Never substitute another window.
                slot.resizing += 1;
                slot.reader = Some(Reader::default());
                None
            }
            Err(_) => None,
        };
        drop(slots);
        receiver.update(target, pixels);
    }
}

impl Drop for Cards {
    fn drop(&mut self) {
        if let Some(source) = self.timer.take() {
            source.remove();
        }
    }
}
