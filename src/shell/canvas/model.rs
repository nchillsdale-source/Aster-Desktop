//! A small in-memory desktop map. Each window has one owner. Shared
//! windows appear once, even when every project can use them.
use super::*;
use crate::windows::caption;
use std::collections::HashMap;

pub(super) type Project = Option<u64>;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Target {
    Window(u32, Project),
    Tool(Page),
}

#[derive(Clone, PartialEq, Debug)]
pub(super) struct Item {
    pub target: Target,
    pub title: String,
    pub app: String,
    pub icon: Option<gio::Icon>,
    pub minimized: bool,
    pub active: bool,
    pub movable: bool,
}

impl Item {
    pub(super) fn description(&self) -> String {
        let mut label = self.title.clone();
        if !self.app.is_empty() && self.app != self.title {
            label.push_str(&format!(" · {}", self.app));
        }
        if self.minimized {
            label.push_str(&format!(" · {}", tr("Minimized")));
        } else if self.active {
            label.push_str(&format!(" · {}", tr("Active")));
        }
        label
    }

    pub(super) fn image(&self, size: i32) -> gtk::Image {
        let icon = self.icon.as_ref().map_or_else(
            || ui::icon("application-x-executable-symbolic", size),
            |icon| gtk::Image::from_gicon(icon, gtk::IconSize::Button),
        );
        icon.set_pixel_size(size);
        icon
    }
}

#[derive(Clone, PartialEq, Debug)]
pub(super) struct Desk {
    pub id: Project,
    pub label: String,
    pub current: bool,
    pub items: Vec<Item>,
}

#[derive(Default, PartialEq)]
pub(super) struct Scene {
    pub revision: u64,
    pub desks: Vec<Desk>,
    pub connected: bool,
}

impl Scene {
    pub fn current(&self) -> usize {
        self.desks
            .iter()
            .position(|p| p.current)
            .unwrap_or_default()
    }

    pub fn desk(&self, id: Project) -> Option<usize> {
        self.desks.iter().position(|d| d.id == id)
    }

    pub fn find(&self, target: Target) -> Option<&Item> {
        self.desks
            .iter()
            .flat_map(|d| &d.items)
            .find(|i| i.target == target)
    }

    pub fn capture(shell: &Shell, options: Options) -> Self {
        if shell.presenting() {
            return Self::default();
        }
        let tasks = shell.taskbar().tasks();
        let current = shell.workspaces.borrow().active().id;
        let mut desks: Vec<_> = tasks
            .project_choices()
            .into_iter()
            .map(|(id, label)| Desk {
                id: Some(id),
                label: caption(&label),
                current: id == current,
                items: vec![],
            })
            .collect();
        let clients = tasks.project_windows();
        let connected = clients.is_some();
        if let Some(clients) = clients {
            desks.push(Desk {
                id: None,
                label: tr("All Workspaces").into(),
                current: false,
                items: vec![],
            });
            let indices: HashMap<_, _> = desks.iter().enumerate().map(|(n, d)| (d.id, n)).collect();
            let apps = shell.launcher.apps();
            for client in clients {
                if client.minimized && !options.minimized {
                    continue;
                }
                let Some(&at) = indices.get(&client.project) else {
                    continue;
                };
                let app = apps.for_window(&client.app_id);
                let fallback = match client.app_id.as_str() {
                    crate::SHELL_ID => "Aster Desktop",
                    crate::lumen::APP_ID => "Lumen",
                    "" => tr("Application"),
                    other => other,
                };
                let app_name = caption(app.map_or(fallback, |app| app.name.as_str()));
                let title = if options.titles && !client.title.trim().is_empty() {
                    caption(&client.title)
                } else {
                    app_name.clone()
                };
                desks[at].items.push(Item {
                    title,
                    app: app_name,
                    target: Target::Window(client.id, client.project),
                    icon: app
                        .and_then(|app| app.info.icon())
                        .or_else(|| ui::system_icons::application_icon(&client.app_id)),
                    movable: client.app_id != crate::SHELL_ID,
                    minimized: client.minimized,
                    active: client.active,
                });
            }
            // Keep a shared drop target when there are movable clients.
            // An empty session should not have a page with no actions.
            if !desks.iter().flat_map(|d| &d.items).any(|w| w.movable) {
                desks.retain(|d| d.id.is_some() || !d.items.is_empty());
            }
        }
        // Nested Aster tools have real toplevels. In a preview the shell
        // itself owns their frames and can still return to them by page.
        if let Some(desk) = desks.iter_mut().find(|p| p.current) {
            let background = shell.background.borrow();
            let tray = shell.minimized.borrow();
            for (tool, minimized) in background
                .iter()
                .rev()
                .filter(|popup| popup.host.is_none())
                .map(|popup| (popup, false))
                .chain(
                    tray.iter()
                        .rev()
                        .filter(|_| options.minimized)
                        .map(|popup| (popup, true)),
                )
            {
                let Some(frame) = tool.page.frame() else {
                    continue;
                };
                desk.items.push(Item {
                    target: Target::Tool(tool.page),
                    title: if options.titles {
                        tr(frame.title).into()
                    } else {
                        "Aster Desktop".into()
                    },
                    app: "Aster Desktop".into(),
                    icon: Some(gio::ThemedIcon::new("preferences-system-symbolic").upcast()),
                    active: false,
                    minimized,
                    movable: false,
                });
            }
        }
        Self {
            revision: shell.workspace_revision.get(),
            desks,
            connected,
        }
    }
}

/// Logical monitor rectangles, including negative origins and spanning
/// windows. Use floats for the transforms so hostile i32 sizes never
/// overflow an intermediate coordinate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Rect(pub f64, pub f64, pub f64, pub f64);

impl Rect {
    fn union(self, other: Rect) -> Self {
        let x = self.0.min(other.0);
        let y = self.1.min(other.1);
        Self(
            x,
            y,
            (self.0 + self.2).max(other.0 + other.2) - x,
            (self.1 + self.3).max(other.1 + other.3) - y,
        )
    }

    fn relative(self, bounds: Self) -> Self {
        Self(
            (self.0 - bounds.0) / bounds.2,
            (self.1 - bounds.1) / bounds.3,
            self.2 / bounds.2,
            self.3 / bounds.3,
        )
    }

    /// Preserve positions but leave small, off-edge and unusually shaped
    /// clients large enough to hit. The text list is always equivalent.
    pub fn marker(self, w: i32, h: i32) -> gdk::Rectangle {
        let (w, h) = (f64::from(w.max(1)), f64::from(h.max(1)));
        let width = (self.2 * w).clamp(46., w.max(46.)).min(w);
        let height = (self.3 * h).clamp(44., h.max(44.)).min(h);
        let x = ((self.0 + self.2 * 0.5) * w - width * 0.5).clamp(0., w - width);
        let y = ((self.1 + self.3 * 0.5) * h - height * 0.5).clamp(0., h - height);
        gdk::Rectangle::new(x as i32, y as i32, width as i32, height as i32)
    }

    pub fn fallback(index: usize) -> Self {
        let slot = index % 6;
        Self(
            0.055 + (slot % 3) as f64 * 0.286,
            0.068 + (slot / 3) as f64 * 0.415,
            0.316,
            0.432,
        )
    }
}

#[derive(Default, Debug, PartialEq)]
pub(super) struct Geometry {
    pub displays: Vec<Rect>,
    pub clients: HashMap<u32, Rect>,
}

impl Geometry {
    pub fn capture(shell: &Shell) -> Self {
        let display = shell.controls().display();
        let screen: Vec<_> = (0..display.n_monitors())
            .filter_map(|n| {
                let r = display.monitor(n)?.geometry();
                (r.width() > 0 && r.height() > 0).then(|| {
                    (
                        crate::displays::connector(n),
                        Rect(
                            r.x().into(),
                            r.y().into(),
                            r.width().into(),
                            r.height().into(),
                        ),
                    )
                })
            })
            .collect();
        let Some(bounds) = screen.iter().map(|s| s.1).reduce(Rect::union) else {
            return Self::default();
        };
        let clients = shell
            .taskbar()
            .windows()
            .list()
            .iter()
            .filter_map(|window| {
                let (connector, (x, y, w, h)) = window.canvas_placement()?;
                let origin = if screen.len() == 1 {
                    screen[0].1
                } else {
                    let connector = connector?;
                    screen.iter().find(|s| s.0.as_deref() == Some(connector))?.1
                };
                let rect = Rect(
                    origin.0 + f64::from(x),
                    origin.1 + f64::from(y),
                    w.into(),
                    h.into(),
                );
                Some((window.id, rect.relative(bounds)))
            })
            .collect();
        Self {
            displays: screen.iter().map(|s| s.1.relative(bounds)).collect(),
            clients,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn monitor_positions_respect_negative_origins_and_spanning() {
        let left = Rect(-1920., 0., 1920., 1080.);
        let right = Rect(0., -360., 1920., 1440.);
        let bounds = left.union(right);
        assert_eq!(bounds, Rect(-1920., -360., 3840., 1440.));
        assert_eq!(left.relative(bounds), Rect(0., 0.25, 0.5, 0.75));
        assert_eq!(
            Rect(-960., 0., 1920., 720.).relative(bounds),
            Rect(0.25, 0.25, 0.5, 0.5)
        );
    }

    #[test]
    fn clipped_small_and_untrusted_rectangles_retain_a_hit_target() {
        for (w, h) in [(200, 90), (1, 1), (500, 300)] {
            for r in [
                Rect(-3., 0., 0.001, 12.),
                Rect(10., 3., 3., 0.1),
                Rect(i32::MIN as f64, 0., i32::MAX as f64, 1.),
                Rect::fallback(63),
            ] {
                let box_ = r.marker(w, h);
                assert!(box_.x() >= 0 && box_.y() >= 0);
                assert!(box_.width() >= w.min(46) && box_.height() >= h.min(44));
                assert!(box_.x() + box_.width() <= w && box_.y() + box_.height() <= h);
            }
        }
    }
}
