//! The selected monitor has one draft and one Apply button across all
//! sections. These are links within the form, never independent save tabs.
use super::{ui, Draft, Page, Request, Scope};
use crate::locale::tr;
use glib::clone;
use gtk::prelude::*;
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Section {
    Modes,
    Color,
    Motion,
    Desktop,
}

#[derive(Clone, Copy)]
pub(super) struct Destination(Section, &'static [&'static str]);

impl Destination {
    /// More specific terms come first. A hidden calibration control
    /// leads to HDR, and an unavailable feature leads to its explanation.
    pub(super) fn search(query: &str) -> Option<Self> {
        use Section::*;
        let query = query.to_lowercase();
        let words = query.split(|c: char| !c.is_alphanumeric());
        let routes: &[(&str, Section, &'static [&str])] = &[
            ("white blanco sdr", Color, &["display-paper-white", "display-hdr"]),
            ("peak nits luminance luminancia calibrate calibration calibración calibracion calibrar", Color, &["display-peak", "display-hdr"]),
            ("hdr hdr10 pq dynamic rango dinámico dinamico", Color, &["display-hdr"]),
            ("brightness dimming brillo", Color, &["display-brightness"]),
            ("icc icm", Color, &["display-choose-icc", "display-hdr"]),
            ("intensity intensidad", Color, &["display-intensity", "display-profile"]),
            ("accuracy precisión precision", Color, &["display-accuracy"]),
            ("color colors colour colours profile profiles gamut srgb perfil perfiles", Color, &["display-profile", "display-choose-icc", "display-hdr"]),
            ("tearing fullscreen desgarro completa", Motion, &["display-tearing"]),
            ("vrr variable adaptive adaptivesync sync freesync gsync flicker flickering static parpadeo interferencias sincronización sincronizacion adaptativa", Motion, &["display-adaptive-sync"]),
            ("x11 xwayland legacy antiguas", Desktop, &["display-x11"]),
            ("primary desktop principal escritorio", Desktop, &["display-primary"]),
            ("scale scaling fractional exact custom escala escalado dpi", Modes, &["display-scale-value", "display-scale"]),
            ("orientation rotation rotate girar orientación rotación rotacion", Modes, &["display-rotation"]),
            ("refresh hz frecuencia", Modes, &["display-refresh-rate"]),
            ("resolution resolución resolucion", Modes, &["display-resolution"]),
        ];
        routes.iter().find_map(|&(terms, section, ids)| {
            words
                .clone()
                .any(|w| {
                    terms
                        .split_whitespace()
                        .any(|t| t == w || (w.len() >= 4 && t.starts_with(w)))
                })
                .then_some(Self(section, ids))
        })
    }
}

impl Section {
    fn strings(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Modes => ("display-modes", "Display", "aster-displays"),
            Self::Color => ("display-color", "Color & HDR", "aster-theme"),
            Self::Motion => ("display-motion", "Motion", "aster-gaming"),
            Self::Desktop => ("display-desktop", "Desktop", "aster-computer"),
        }
    }

    pub(super) fn card(self) -> gtk::Box {
        let (id, title, icon) = self.strings();
        let body = ui::preferences::group("");
        body.set_widget_name(id);
        body.set_spacing(12);
        let row = ui::hbox(8);
        row.add(&ui::icon(icon, 18));
        let heading = ui::label(tr(title), "display-section");
        if let Some(a) = heading.accessible() {
            a.set_role(gtk::atk::Role::Heading);
        }
        row.add(&heading);
        body.add(&row);
        body
    }

    pub(super) fn shortcut(self, page: &Rc<Page>) -> gtk::Button {
        let (id, title, _) = self.strings();
        let button = ui::button(tr(title), "display-link");
        button.set_widget_name(&format!("{id}-link"));
        let hint = tr("Jump to {section}").replace("{section}", tr(title));
        button.set_tooltip_text(Some(&hint));
        if let Some(a) = button.accessible() {
            a.set_description(&hint);
        }
        button.connect_clicked(clone!(@weak page => move |_| page.jump(Destination(self, &[]))));
        button
    }
}

impl Page {
    pub(super) fn jump(&self, Destination(section, fields): Destination) {
        let Some(root) = self.root.upgrade().filter(|w| w.is_mapped()) else {
            return;
        };
        let target = root
            .children()
            .into_iter()
            .find(|w| w.widget_name() == section.strings().0);
        let find = |name: &str| super::find_field(root.upcast_ref(), name);
        let field = fields
            .iter()
            .find_map(|id| find(id))
            .or_else(|| fields.iter().find_map(|id| find(&format!("{id}-info"))))
            .or_else(|| {
                // A read-only preview and an older compositor expose
                // their limitations in place of hardware controls.
                if target.is_some() && fields.is_empty() {
                    return None;
                }
                match section {
                    Section::Color => find("display-color-info"),
                    Section::Motion => find("display-adaptive-sync-info"),
                    _ => find("display-readonly"),
                }
            });
        let Some(anchor) = target.as_ref().or(field.as_ref()) else {
            return;
        };
        let Some(scroll) = root
            .ancestor(gtk::ScrolledWindow::static_type())
            .and_then(|w| w.downcast::<gtk::ScrolledWindow>().ok())
        else {
            return;
        };
        if let Some((_, y)) = anchor.translate_coordinates(&root, 0, 0) {
            let adjustment = scroll.vadjustment();
            adjustment.set_value(f64::from(y));
            if let Some(field) = &field {
                if let Some(explanation) = field.downcast_ref::<gtk::Label>() {
                    // GtkLabel delegates keyboard focus to its text
                    // selection machinery. Keep ordinary help out of Tab
                    // order until the user asks to see that explanation.
                    field.style_context().add_class("display-explanation");
                    explanation.set_selectable(true);
                    explanation.grab_focus();
                    explanation.select_region(0, 0);
                } else {
                    field.grab_focus();
                }
                if let Some((_, top)) = field.translate_coordinates(&root, 0, 0) {
                    // Keep the control's caption in view, even when the
                    // whole section cannot fit in the viewport.
                    adjustment.clamp_page(
                        f64::from(top - 42),
                        f64::from(top + field.allocated_height() + 12),
                    );
                }
            } else if !anchor.child_focus(gtk::DirectionType::TabForward) {
                // A section link can lead to a group with only
                // explanations. Keep Tab at the visible destination.
                anchor.set_can_focus(true);
                anchor.style_context().add_class("display-explanation");
                anchor.grab_focus();
            }
        }
    }

    /// A horizontal range and its exact numeric entry share a single GTK
    /// adjustment. Update the draft and footer in place so dragging the
    /// thumb or typing a multi-digit number never destroys the active field.
    pub(super) fn adjust(&self, edit: impl FnOnce(&mut Draft)) {
        let mut data = self.draft.borrow_mut();
        if let (Some(d), Some(review)) = (data.as_mut(), self.review.borrow().as_ref()) {
            edit(d);
            review.update(d, "");
        }
    }

    pub(super) fn actions(
        self: &Rc<Self>,
        scope: Scope,
        root: &gtk::Box,
        d: &Draft,
        message: &str,
    ) {
        let Some(footer) = self.footer.upgrade() else {
            return;
        };
        let desktop = (scope == Scope::Login).then(|| {
            let body = Section::Desktop.card();
            let (primary, hint) = self.desktop_picker(&body, &d.layout);
            self.x11(&body, d);
            let profiles = self.related_button();
            profiles.set_halign(gtk::Align::Start);
            body.add(&profiles);
            root.add(&body);
            (primary, hint, profiles)
        });

        let summary = ui::paragraph("", "pref-value");
        summary.set_widget_name("display-changes");
        summary.set_no_show_all(true);
        ui::accessible_name(&summary, tr("Unsaved Changes"));
        root.add(&summary);

        let buttons = ui::hbox(8);
        let hint = ui::paragraph("", "pref-help");
        hint.set_widget_name("display-state");
        if let Some(a) = hint.accessible() {
            a.set_role(gtk::atk::Role::Statusbar);
        }
        buttons.pack_start(&hint, true, true, 0);
        let reset = ui::button(tr("Reset"), "secondary");
        reset.set_widget_name("display-reset");
        reset.connect_clicked(clone!(@weak self as page => move |b| {
            if b.is_mapped() && b.is_sensitive() { page.change(Draft::reset); }
        }));
        buttons.add(&reset);
        let apply = ui::button(tr("Apply"), "primary");
        apply.set_widget_name("display-apply");
        apply.connect_clicked(clone!(@weak self as page => move |b| {
            if !b.is_mapped() || !b.is_sensitive() { return }
            let data = page.draft.borrow();
            if let Some(d) = data.as_ref() {
                let request = Request::Preview(d.layout.serial, super::guard::Trial::Draft(d.choices.clone()));
                drop(data);
                page.request(request);
            }
        }));
        buttons.add(&apply);
        footer.add(&buttons);
        let review = Review {
            scope,
            desktop,
            summary,
            hint,
            reset,
            apply,
        };
        review.update(d, message);
        self.review.replace(Some(review));
        buttons.show_all();
        footer.show();
    }
}

/// Keep only widgets in the current form. Their callbacks hold weak page
/// references, and removing a form drops the old controls immediately.
pub(super) struct Review {
    scope: Scope,
    desktop: Option<(gtk::ComboBoxText, gtk::Label, gtk::Button)>,
    summary: gtk::Label,
    hint: gtk::Label,
    reset: gtk::Button,
    apply: gtk::Button,
}

impl Review {
    fn update(&self, d: &Draft, message: &str) {
        let result = d.layout.validate(self.scope, &d.choices);
        let changes = d.changes();
        let changed = !d.layout.matches(&d.choices);
        self.summary.set_text(&changes.join("\n"));
        self.summary.set_visible(changed);
        if let Some((desktop, hint, profiles)) = &self.desktop {
            desktop.set_sensitive(!changed);
            profiles.set_sensitive(!changed);
            hint.set_text(tr(if changed {
                "Apply or reset your layout first."
            } else {
                "Move the Aster desktop and panel immediately."
            }));
        }
        let style = self.hint.style_context();
        // The selected control may be far below the top of the page. Keep
        // the result beside Apply until the next edit or refresh.
        style.remove_class("accent");
        if let Err(error) = result {
            style.remove_class("pref-help");
            style.add_class("warning");
            self.hint.set_text(tr(error));
        } else if !message.is_empty() {
            style.remove_class("pref-help");
            style.add_class("accent");
            self.hint.set_text(tr(message));
        } else {
            style.remove_class("warning");
            style.add_class("pref-help");
            self.hint.set_text(tr(if self.scope == Scope::Virtual {
                "Only this window scales. Confirm within 15 seconds to keep it."
            } else if changed {
                "Unsaved changes. Apply to try them for 15 seconds."
            } else {
                "Changes revert after 15 seconds unless confirmed."
            }));
        }
        self.reset.set_sensitive(changed);
        self.apply.set_sensitive(changed && result.is_ok());
    }
}
