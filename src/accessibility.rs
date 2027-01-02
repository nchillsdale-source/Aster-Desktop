//! A profile-wide reading and motion policy. Save the three choices as
//! one record. A failed save leaves the previous UI and animation state
//! intact, even if a radio button has already changed its GTK selection.
mod style;
pub(crate) use style::{install, restyle};

use crate::{config, locale::tr, panel::Panel, ui, widgets::Board};
use gtk::prelude::*;
use serde::{Deserialize, Serialize};
use std::{
    cell::Cell,
    rc::{Rc, Weak},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Size {
    #[default]
    Standard,
    Large,
    Larger,
}
impl Size {
    fn percent(self) -> u16 {
        match self {
            Self::Standard => 100,
            Self::Large => 110,
            Self::Larger => 125,
        }
    }
}
const SIZES: [Size; 3] = [Size::Standard, Size::Large, Size::Larger];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
struct Preferences {
    size: Size,
    contrast: bool,
    reduce_motion: bool,
}

thread_local! {
    static CURRENT: Cell<Preferences> = Cell::new(Preferences::default());
}

pub(crate) fn high_contrast() -> bool {
    CURRENT.get().contrast
}

pub(crate) fn reduce_motion() -> bool {
    CURRENT.get().reduce_motion
}

/// Quick Setup can change the motion policy while Settings stays mapped.
/// The panel already receives accessibility changes to update its own
/// animation. Reuse that notification, ignoring ordinary panel edits.
pub(crate) fn observe_motion(
    panel: &Panel,
    owner: &impl IsA<gtk::Widget>,
    update: impl Fn(bool) + 'static,
) {
    let seen = Cell::new(None);
    panel.observe_preferences(owner, move || {
        let reduced = reduce_motion();
        if seen.replace(Some(reduced)) != Some(reduced) {
            update(reduced);
        }
    });
}

/// Use the same motion policy in Quick Setup and Accessibility. Save before
/// notifying either surface, and preserve text size and contrast preferences.
pub(crate) fn stage_reduce_motion<'a>(
    setup: &mut config::setup::Setup<'a>,
    enabled: bool,
    board: &'a Board,
    panel: &'a Panel,
) -> std::io::Result<()> {
    let next = Preferences {
        reduce_motion: enabled,
        ..CURRENT.get()
    };
    if next != CURRENT.get() {
        setup.stage(0, "accessibility", &next)?;
        setup.after_commit(move || apply(next, Some(board), Some(panel)));
    }
    Ok(())
}

fn apply(next: Preferences, board: Option<&Board>, panel: Option<&Panel>) {
    let old = CURRENT.get();
    style::apply(next);
    if old.contrast != next.contrast {
        crate::appearance::sync_compositor();
    }
    if old.reduce_motion != next.reduce_motion {
        crate::effects::sync();
        if let Some(board) = board {
            board.apply_motion_preference();
        }
    }
    if old.reduce_motion != next.reduce_motion
        || old.size != next.size
        || old.contrast != next.contrast
    {
        if let Some(panel) = panel {
            panel.refresh_accessibility();
        }
    }
}

/// Layout breakpoints use logical room at the current text size. No change
/// to a physical display's DPI, resolution, scaling or refresh is involved.
pub(crate) fn sidebar_width() -> i32 {
    210 * i32::from(CURRENT.get().size.percent()) / 100
}

pub(crate) fn reading_width(width: i32) -> i32 {
    width.saturating_mul(100) / i32::from(CURRENT.get().size.percent())
}

/// Match the rounding applied to the bundled CSS for user-sized text.
pub(crate) fn font_pixels(px: i32) -> i32 {
    (px * i32::from(CURRENT.get().size.percent()) + 50) / 100
}

struct Controls {
    board: Weak<Board>,
    panel: Weak<Panel>,
    sizes: Vec<gtk::RadioButton>,
    contrast: gtk::CheckButton,
    still: gtk::CheckButton,
    reset: gtk::Button,
    status: gtk::Label,
    syncing: Cell<bool>,
}

impl Controls {
    fn reflect(&self, value: Preferences) {
        self.syncing.set(true);
        for (button, size) in self.sizes.iter().zip(SIZES) {
            if size == value.size {
                button.set_active(true);
            }
        }
        self.contrast.set_active(value.contrast);
        self.still.set_active(value.reduce_motion);
        self.reset.set_sensitive(value != Preferences::default());
        self.syncing.set(false);
    }

    fn change(&self, edit: impl FnOnce(&mut Preferences)) {
        if self.syncing.get() {
            return;
        }
        let old = CURRENT.get();
        let mut next = old;
        edit(&mut next);
        if next == old {
            return;
        }
        if config::save("accessibility", &next).is_err() {
            self.reflect(old);
            self.status.set_text(tr(
                "Could not save accessibility settings. The previous choices are still active.",
            ));
            self.status.show();
            return;
        }
        self.status.hide();
        apply(
            next,
            self.board.upgrade().as_deref(),
            self.panel.upgrade().as_deref(),
        );
        self.reflect(next);
    }
}

/// Setup stages this choice, while the Settings page applies it live.
pub(crate) fn motion_choice(id: &str) -> gtk::CheckButton {
    let (button, _) = ui::preferences::form::explained_check(
        id,
        "Reduce Motion",
        "Pause animated wallpapers and Dock zoom. Reduce transitions without changing saved settings.",
    );
    button.set_active(reduce_motion());
    button
}

pub(crate) fn panel(board: &Rc<Board>, panel: &Rc<Panel>) -> gtk::Widget {
    let root = ui::vbox(12);
    root.style_context().add_class("reading-page");
    let type_group = ui::preferences::group("");
    let title = ui::hbox(9);
    title.add(&ui::icon("aster-zoom-text", 20));
    title.add(&ui::label(tr("Text Size"), "pref-title"));
    type_group.add(&title);
    type_group.add(&ui::paragraph(
        tr("Adjust menus and labels in Aster and Lumen. The terminal keeps its own font size."),
        "pref-help",
    ));
    let options = ui::hbox(2);
    options.style_context().add_class("pref-segments");
    options.set_homogeneous(true);
    let mut sizes: Vec<gtk::RadioButton> = Vec::new();
    for size in SIZES {
        let percent = size.percent();
        let button = gtk::RadioButton::with_label(&format!("{percent}%"));
        button.set_widget_name(&format!("access-size-{percent}"));
        if let Some(first) = sizes.first() {
            button.join_group(Some(first));
        }
        button.set_mode(false);
        if let Some(a) = button.accessible() {
            a.set_name(&format!("{}, {percent}%", tr("Text Size")));
        }
        options.add(&button);
        sizes.push(button);
    }
    type_group.add(&options);
    root.add(&type_group);

    let appearance = ui::preferences::group("");
    let (contrast, _) = ui::preferences::form::explained_check(
        "access-contrast",
        "High Contrast",
        "Brighten text, control edges and keyboard focus. Scrollbars stay in their own space.",
    );
    appearance.add(&contrast);
    appearance.add(&gtk::Separator::new(gtk::Orientation::Horizontal));
    let still = motion_choice("access-motion");
    appearance.add(&still);
    root.add(&appearance);

    let row = ui::hbox(12);
    let reset = ui::preferences::form::action("access-reset", "Use Defaults", false);
    reset.set_valign(gtk::Align::Center);
    let help = ui::paragraph(tr("These options only affect Aster apps."), "pref-help");
    row.pack_start(&help, true, true, 0);
    row.add(&reset);
    root.add(&row);
    let status = ui::paragraph("", "warning");
    status.set_widget_name("access-error");
    status.set_no_show_all(true);
    if let Some(info) = status.accessible() {
        info.set_role(gtk::atk::Role::Alert);
    }
    status.connect_label_notify(|label| ui::accessible_name(label, &label.text()));
    root.add(&status);
    let form = Rc::new(Controls {
        board: Rc::downgrade(board),
        panel: Rc::downgrade(panel),
        sizes,
        contrast,
        still,
        reset,
        status,
        syncing: Cell::new(false),
    });
    form.reflect(CURRENT.get());
    for (button, size) in form.sizes.iter().zip(SIZES) {
        button.connect_toggled(glib::clone!(@weak form=>move |b| {
            if b.is_active() && b.is_mapped(){form.change(|next|next.size=size);}
        }));
    }
    form.contrast
        .connect_toggled(glib::clone!(@weak form=>move |b|{
            if b.is_mapped(){form.change(|next|next.contrast=b.is_active());}
        }));
    form.still
        .connect_toggled(glib::clone!(@weak form=>move |b|{
            if b.is_mapped(){form.change(|next|next.reduce_motion=b.is_active());}
        }));
    form.reset
        .connect_clicked(glib::clone!(@weak form=>move |b|{
            if b.is_mapped(){form.change(|next|*next=Preferences::default());}
        }));
    // The page alone owns the controls. Its buttons and live board
    // references are weak, including through a Settings close and reopen.
    observe_motion(panel, &root, move |_| form.reflect(CURRENT.get()));
    root.upcast()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_known_steps_can_scale_the_interface() {
        let prefs =
            serde_json::from_str::<Preferences>(r#"{"size":"larger","contrast":true}"#).unwrap();
        assert_eq!(prefs.size.percent(), 125);
        assert!(prefs.contrast && !prefs.reduce_motion);
        assert!(serde_json::from_str::<Preferences>(r#"{"size":"90px"}"#).is_err());
        assert!(serde_json::from_str::<Preferences>(r#"{"size":999999}"#).is_err());
        assert_eq!(reading_width(1000), 1000);
        CURRENT.set(prefs);
        assert_eq!(reading_width(1000), 800);
        CURRENT.set(Preferences::default());
    }
}
