//! One file-list model, one text table and one reusable GTK icon view.
//! Settings and Lumen run in separate processes. Keep view choices apart
//! from window geometry and bookmarks, which Settings must never rewrite.
mod controls;
mod folders;

use super::{icons::Size, thumbnail_settings, Browser, Preferences};
use crate::{config, locale::tr};
use gtk::prelude::*;
use serde::{Deserialize, Serialize};
use std::{io, rc::Rc};

pub(super) use controls::panel;

const KEY: &str = "lumen-views";

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Mode {
    #[default]
    Details,
    Icons,
    Compact,
    Tiles,
    Gallery,
}

impl Mode {
    const ALL: [Self; 5] = [
        Self::Details,
        Self::Icons,
        Self::Compact,
        Self::Tiles,
        Self::Gallery,
    ];

    // Keep each stop useful at this view's density. In particular a
    // compact row should never turn into a 96px-high contact sheet.
    fn sizes(self) -> [Size; 4] {
        use Size::*;
        match self {
            Self::Details | Self::Compact => [Small, Details, Medium, Grid],
            Self::Icons | Self::Tiles => [Medium, Grid, Large, ExtraLarge],
            Self::Gallery => [Grid, Large, ExtraLarge, Gallery],
        }
    }

    fn defaults(self) -> Profile {
        Profile {
            size: if self == Self::Gallery { 2 } else { 1 },
            spacing: Spacing::Normal,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Spacing {
    Tight,
    #[default]
    Normal,
    Roomy,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
struct Profile {
    size: u8,
    spacing: Spacing,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Options {
    pub(super) mode: Mode,
    profiles: [Profile; Mode::ALL.len()],
}

pub(crate) fn default_view_profiles() -> serde_json::Value {
    serde_json::json!(Options::default().profiles)
}

/// The saved size is a step within one layout, not a pixel count. Keep
/// comparisons in sync with the sizes offered by the Lumen view picker.
pub(crate) fn view_icon_pixels(layout: usize, step: usize) -> Option<i32> {
    Mode::ALL.get(layout)?.sizes().get(step).map(|v| *v as i32)
}

impl Default for Options {
    fn default() -> Self {
        Self {
            mode: Mode::Details,
            profiles: Mode::ALL.map(Mode::defaults),
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum Change {
    Layout(Mode),
    Size(u8),
    Spacing(Spacing),
    Zoom(i8),
    ResetSize,
    Reset,
}

impl Options {
    fn load() -> Self {
        // A first run after upgrading inherits the previous list/grid
        // choice. Merely opening a window must not save defaults.
        let options = config::load::<Option<Self>>(KEY).unwrap_or_else(|| Self {
            mode: if Preferences::load().grid {
                Mode::Icons
            } else {
                Mode::Details
            },
            ..Self::default()
        });
        options.validated()
    }

    fn validated(mut self) -> Self {
        for profile in &mut self.profiles {
            profile.size = profile.size.min(3);
        }
        self
    }

    fn profile(self) -> Profile {
        self.profiles[self.mode as usize]
    }

    pub(super) fn size(self) -> Size {
        self.mode.sizes()[usize::from(self.profile().size)]
    }

    fn changed(mut self, change: Change) -> Self {
        let profile = &mut self.profiles[self.mode as usize];
        match change {
            Change::Layout(mode) => self.mode = mode,
            Change::Size(step) => profile.size = step.min(3),
            Change::Spacing(value) => profile.spacing = value,
            Change::Zoom(delta) => profile.size = profile.size.saturating_add_signed(delta).min(3),
            Change::ResetSize => profile.size = self.mode.defaults().size,
            Change::Reset => *profile = self.mode.defaults(),
        }
        self
    }

    fn save(change: Change) -> io::Result<Self> {
        // Merge the specific edit with the latest on-disk choices. A
        // second window may have edited a different view in the meantime.
        let current = Self::load();
        let next = current.changed(change);
        if current != next {
            config::save(KEY, &next)?;
        }
        Ok(next)
    }

    fn watch(on_change: impl Fn(Self) + 'static) -> Option<gio::FileMonitor> {
        thumbnail_settings::observe(KEY, move || on_change(Self::load()))
    }
}

impl Browser {
    pub(super) fn connect_views(self: &Rc<Self>) {
        folders::observe(self);
        let monitor = Options::watch(
            glib::clone!(@weak self as browser => move |defaults| browser.apply_view(browser.view_target().resolve(defaults))),
        );
        self.views_watch.replace(monitor);
        let options = self.view_target().load();
        self.views.set(options);
        self.prefs.borrow_mut().grid = options.mode != Mode::Details;
        self.configure_cells(options);
    }

    pub(super) fn change_view(self: &Rc<Self>, change: Change) {
        match self.view_target().save(change) {
            Ok(options) => self.view_saved(options),
            Err(_) => self.notice(tr("Could not save view options.")),
        }
    }

    /// Mirror the legacy grid flag for older Lumen versions, only for
    /// direct user changes in this window, never for Settings notifications.
    fn view_saved(self: &Rc<Self>, options: Options) {
        let grid = self.prefs.borrow().grid;
        self.apply_view(options);
        if !self.remember_views.get() && grid != self.prefs.borrow().grid {
            self.save(|prefs, current| prefs.grid = current.grid);
        }
    }

    fn apply_view(self: &Rc<Self>, options: Options) {
        if self.closed.get() || self.views.get() == options {
            return;
        }
        let have_files = !self.listing.borrow().entries.is_empty();
        if have_files {
            self.remember_for_reflow();
        }
        self.views.set(options);
        self.prefs.borrow_mut().grid = options.mode != Mode::Details;
        self.icons.borrow_mut().retain_size(options.size());
        self.configure_cells(options);
        self.layout(self.view.root.allocated_width());
        // Reuse the current page. Don't rescan the filesystem or replace
        // the loading/error message while waiting for a worker.
        if have_files {
            self.render();
        }
    }

    fn configure_cells(&self, options: Options) {
        let mode = options.mode;
        let gap = options.profile().spacing as usize;
        if mode == Mode::Details {
            for column in self.view.table.columns() {
                for cell in column.cells() {
                    let x = if cell.is::<gtk::CellRendererPixbuf>() {
                        9
                    } else {
                        5
                    };
                    cell.set_padding(x, [2, 6, 10][gap]);
                }
            }
            return;
        }

        let icons = &self.view.icons;
        let compact = mode == Mode::Compact;
        let edge = options.size() as i32;
        let width = match mode {
            Mode::Compact => 150 + edge,
            Mode::Tiles => 148 + edge / 2,
            Mode::Gallery => edge + 32,
            _ => 90 + edge / 2,
        };
        let style = icons.style_context();
        for (class, active) in [
            ("tiles", mode == Mode::Tiles),
            ("gallery", mode == Mode::Gallery),
        ] {
            if active {
                style.add_class(class);
            } else {
                style.remove_class(class);
            }
        }
        icons.set_item_orientation(if compact {
            gtk::Orientation::Horizontal
        } else {
            gtk::Orientation::Vertical
        });
        icons.set_spacing(if compact { 6 } else { 0 });
        icons.set_item_width(width);
        icons.set_item_padding(if compact {
            [2, 4, 7][gap]
        } else {
            [4, 8, 11][gap]
        });
        icons.set_row_spacing(if compact {
            [0, 2, 6][gap]
        } else {
            [2, 7, 13][gap]
        });
        icons.set_column_spacing([1, 3, 10][gap]);

        // Bound long names without a fixed pixel height. GTK measures one
        // or two lines from the actual font, including larger text settings.
        let mut text = icons
            .cells()
            .into_iter()
            .filter_map(|cell| cell.downcast::<gtk::CellRendererText>().ok());
        if let Some(name) = text.next() {
            let text_width = if compact { width - edge - 6 } else { width };
            CellRendererExt::set_alignment(&name, if compact { 0. } else { 0.5 }, 0.5);
            CellRendererTextExt::set_alignment(
                &name,
                if compact {
                    pango::Alignment::Left
                } else {
                    pango::Alignment::Center
                },
            );
            name.set_padding(if compact { 6 } else { 2 }, 2);
            name.set_fixed_size(text_width, -1);
            name.set_wrap_width(text_width - 4);
            name.set_single_paragraph_mode(mode != Mode::Icons);
            name.set_fixed_height_from_font(if mode == Mode::Icons { 2 } else { 1 });
        }
        if let Some(metadata) = text.next() {
            metadata.set_visible(mode == Mode::Tiles);
            metadata.set_fixed_size(width, -1);
            metadata.set_fixed_height_from_font(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layouts_keep_independent_sizes_and_spacing() {
        let mut options = Options::default();
        for mode in Mode::ALL {
            options = options.changed(Change::Layout(mode));
            assert_eq!(options.profile(), mode.defaults());
            for delta in [-8, 8] {
                options = options.changed(Change::Zoom(delta));
                assert_eq!(options.size(), mode.sizes()[if delta < 0 { 0 } else { 3 }]);
            }
            options = options.changed(Change::Spacing(Spacing::Tight));
        }
        let json = serde_json::to_string(&options).unwrap();
        assert_eq!(serde_json::from_str::<Options>(&json).unwrap(), options);
        for mode in Mode::ALL {
            options = options.changed(Change::Layout(mode));
            assert_eq!(options.profile().spacing, Spacing::Tight);
            assert_eq!(options.size(), mode.sizes()[3]);
            options = options.changed(Change::ResetSize);
            assert_eq!(options.profile().spacing, Spacing::Tight);
            options = options.changed(Change::Reset);
            assert_eq!(options.profile(), mode.defaults());
        }
    }
}
