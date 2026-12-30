//! The standalone compositor owns its keymap. Plasma and the nested
//! preview deliberately keep their host input configuration untouched.
mod catalog;
mod config;
mod editor;
mod xkb;

use crate::{locale::tr, ui};
use gtk::prelude::*;
use std::path::PathBuf;

type Result<T> = std::result::Result<T, &'static str>;

#[derive(Clone)]
enum Scope {
    Preview,
    Login,
    #[cfg(test)]
    Fixture(PathBuf),
}

impl Scope {
    fn path(&self) -> Option<PathBuf> {
        match self {
            Self::Login if !cfg!(test) && crate::session::standalone() => {
                Some(crate::config::directory().join("compositor"))
            }
            #[cfg(test)]
            Self::Fixture(root) => Some(root.clone()),
            _ => None,
        }
    }
}

pub(crate) fn panel(nested: bool) -> gtk::Box {
    let scope = if nested && crate::session::standalone() {
        Scope::Login
    } else {
        Scope::Preview
    };
    build(scope)
}

#[cfg(test)]
pub(crate) fn test_panel(root: PathBuf) -> gtk::Box {
    build(Scope::Fixture(root))
}

fn build(scope: Scope) -> gtk::Box {
    let root = ui::vbox(14);
    root.style_context().add_class("layouts-page");
    load(&root, scope);
    root
}

/// Each refresh replaces the child form and its editor together. The
/// previous layout list and any callbacks then lose their last owner.
/// Refresh is unavailable until the user applies or resets a draft.
fn load(root: &gtk::Box, scope: Scope) {
    for old in root.children() {
        root.remove(&old);
    }
    let pending = ui::label(tr("Reading installed keyboard layouts…"), "pref-help");
    root.add(&pending);
    pending.show();
    let weak = root.downgrade();
    glib::MainContext::default().spawn_local(async move {
        let source = scope.clone();
        let loaded = gio::spawn_blocking(move || {
            let catalog = catalog::Catalog::load()?;
            let saved = source
                .path()
                .map(|root| config::load(&root, &catalog))
                .transpose();
            Ok::<_, &'static str>((catalog, saved))
        })
        .await
        .unwrap_or(Err("The keyboard catalog could not be opened."));
        let Some(root) = weak.upgrade() else {
            return;
        };
        if pending.parent().as_ref() != Some(root.upcast_ref()) {
            return;
        }
        root.remove(&pending);
        let content = ui::vbox(14);
        root.add(&content);
        let refresh = ui::button(tr("Refresh"), "secondary");
        refresh.set_widget_name("layout-refresh");
        let icon = ui::icon("view-refresh-symbolic", 16);
        icon.set_margin_end(6);
        refresh.set_image(Some(&icon));
        refresh.set_always_show_image(true);
        refresh.set_valign(gtk::Align::Start);
        refresh.connect_clicked(glib::clone!(@weak root, @strong scope => move |button| {
            if button.is_mapped() && button.is_sensitive() {
                load(&root, scope.clone());
            }
        }));
        match loaded {
            Ok((catalog, saved)) => editor::build(&content, scope, catalog, saved, refresh),
            Err(message) => {
                content.add(&ui::paragraph(tr(message), "warning"));
                refresh.set_halign(gtk::Align::Start);
                content.add(&refresh);
                content.show_all();
            }
        }
    });
}

#[cfg(test)]
mod tests;
