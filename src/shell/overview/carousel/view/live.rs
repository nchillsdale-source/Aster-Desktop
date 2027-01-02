//! Bind an eligible compositor source to exactly one visible card. The
//! fallback is available while the window loads or capture is unavailable.
use super::*;
use crate::portals::previews::{
    self,
    cards::{Cards, Receiver, Target},
};
use gdk_pixbuf::Pixbuf;

pub(super) struct Frame {
    pub target: Target,
    pub serial: u64,
    pub image: cairo::ImageSurface,
}

#[derive(Default)]
pub(super) struct Images {
    subscription: RefCell<Option<Rc<Cards>>>,
    backing: RefCell<art::Backing>,
    pub frames: RefCell<HashMap<u32, Frame>>,
}

impl Images {
    #[cfg(test)]
    pub fn disconnected(&self) -> bool {
        self.subscription.borrow().is_none()
    }

    pub fn clear(&self) {
        self.subscription.take();
        self.backing.take();
        self.frames.borrow_mut().clear();
    }
}

fn enabled(shell: &Shell) -> bool {
    let prefs = effects::switcher();
    prefs.carousel && prefs.live_previews && shell.carousel_available()
}

impl View {
    /// Fill distant cards first while the front capture is in flight.
    /// Yield after each card so GTK can handle input and incoming frames
    /// before the first GL draw. A new burst never inherits old artwork.
    pub(super) fn warm_local(self: &Rc<Self>) {
        let tiles = self.tiles.borrow();
        let mut work: Vec<_> = self
            .cards
            .borrow()
            .iter()
            .filter_map(|card| {
                Some((
                    card.offset.unsigned_abs(),
                    card.id,
                    tiles.get(&card.id)?.lease,
                ))
            })
            .collect();
        work.sort_unstable();
        glib::source::idle_add_local_full(
            glib::Priority::HIGH_IDLE,
            glib::clone!(
                @weak self as view => @default-return glib::ControlFlow::Break, move || {
                    if !view.active() || !view.live.frames.borrow().is_empty() {
                        return glib::ControlFlow::Break;
                    }
                    let Some((_, id, lease)) = work.pop() else {
                        return glib::ControlFlow::Break;
                    };
                    if let Some(tile) = view.tiles.borrow().get(&id).filter(|t| t.lease == lease) {
                        tile.fallback(&view.area);
                    }
                    glib::ControlFlow::Continue
                }
            ),
        );
    }

    pub(in crate::shell::overview::carousel) fn refresh_live(self: &Rc<Self>, shell: &Shell) {
        let images = &self.live;
        if !self.active() || !enabled(shell) || previews::ticket().is_none() {
            images.clear();
            self.area.queue_render();
            return;
        }
        let windows = shell.taskbar().windows();
        let eligible = shell.taskbar().tasks().cycle_ids();
        let targets: Vec<_> = self
            .cards
            .borrow()
            .iter()
            .filter(|position| eligible.contains(&position.id))
            .filter_map(|position| {
                Some(Target {
                    id: position.id,
                    lease: self.tiles.borrow().get(&position.id)?.lease,
                    source: windows.preview_source(position.id)?,
                    distance: position.offset.unsigned_abs(),
                })
            })
            .collect();
        let removed = {
            let mut frames = images.frames.borrow_mut();
            let old = frames.len();
            frames.retain(|_, frame| targets.iter().any(|t| t.matches(&frame.target)));
            frames.len() != old
        };
        if removed {
            self.area.queue_render();
        }
        if targets.is_empty() {
            images.clear();
            return;
        }
        if images.subscription.borrow().is_none() {
            let Some(feed) = Cards::open(self.clone()) else {
                return;
            };
            images.subscription.replace(Some(feed));
        }
        let feed = images.subscription.borrow().clone();
        if let Some(feed) = feed {
            feed.set(targets);
        }
    }
}

impl Receiver for View {
    fn current(&self, target: &Target) -> bool {
        if !self.active()
            || !self
                .tiles
                .borrow()
                .get(&target.id)
                .is_some_and(|tile| tile.lease == target.lease)
        {
            return false;
        }
        self.owner.upgrade().is_some_and(|shell| {
            enabled(&shell)
                && shell.taskbar().tasks().cycle_ids().contains(&target.id)
                && shell
                    .taskbar()
                    .windows()
                    .preview_source(target.id)
                    .is_some_and(|source| source == target.source)
        })
    }

    fn update(&self, target: &Target, frame: Option<Pixbuf>) {
        let image = frame.and_then(|frame| {
            let mut tiles = self.tiles.borrow_mut();
            let tile = tiles
                .get_mut(&target.id)
                .filter(|t| t.lease == target.lease)?;
            tile.live(&self.area, &frame, &mut self.live.backing.borrow_mut())
        });
        let mut frames = self.live.frames.borrow_mut();
        if let Some(image) = image {
            frames.insert(
                target.id,
                Frame {
                    target: target.clone(),
                    serial: self.next_serial(),
                    image,
                },
            );
        } else if frames
            .get(&target.id)
            .is_some_and(|f| f.target.matches(target))
        {
            frames.remove(&target.id);
        } else {
            return;
        }
        self.area.queue_render();
    }

    fn revoked(&self) {
        // Locking, turning off capture, Print or a sharing request must
        // retire the visible texture as well as any read still in flight.
        self.live.clear();
        if let Some(shell) = self.owner.upgrade().filter(|_| self.active()) {
            shell.dismiss_carousel();
        }
    }
}
