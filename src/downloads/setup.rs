//! One setup form for Settings and Lumen. Loading the unpacked extension
//! and granting its two permissions are always explicit browser actions.
use super::registration::{self, Browser};
use crate::{
    locale::tr,
    ui::{
        self,
        preferences::{self, form},
    },
};
use gtk::prelude::*;
use std::{
    cell::{Cell, RefCell},
    path::Path,
    rc::Rc,
};

// A settings search may preselect the browser, but only a click can grant
// sharing or write that browser's connection file. Ambiguous searches leave
// the existing choice intact.
pub(crate) fn browser_index(query: &str) -> Option<u32> {
    let query = query.to_lowercase();
    let has = |name: &str| {
        query
            .split(|c: char| !c.is_alphanumeric())
            .any(|part| part == name)
    };
    let mut matches = Browser::ALL
        .iter()
        .enumerate()
        .filter(|(_, browser)| match browser {
            Browser::Brave => has("brave") && !has("origin"),
            Browser::BraveOrigin => has("brave") && has("origin"),
            Browser::Chrome => has("chrome"),
            Browser::Chromium => has("chromium"),
            Browser::Firefox => has("firefox"),
        });
    let (index, _) = matches.next()?;
    matches.next().is_none().then_some(index as u32)
}

fn choice(combo: &gtk::ComboBoxText) -> Browser {
    combo
        .active()
        .and_then(|i| Browser::ALL.get(i as usize))
        .copied()
        .unwrap_or(Browser::Firefox)
}

fn report(label: &gtk::Label, text: &str) {
    label.set_text(tr(text));
    label.set_visible(!text.is_empty());
}

fn address(browser: Browser) -> &'static str {
    match browser {
        Browser::Firefox => "about:debugging#/runtime/this-firefox",
        Browser::Brave | Browser::BraveOrigin => "brave://extensions",
        Browser::Chrome | Browser::Chromium => "chrome://extensions",
    }
}

fn location(browser: Browser) -> Option<String> {
    let mut path = browser.prepared()?;
    if browser == Browser::Firefox {
        path.push("manifest.json");
    }
    let value = path.to_str()?;
    (!value.chars().any(crate::text::invisible)).then(|| value.to_owned())
}

fn step(root: &gtk::Box, id: &str, copy: &gtk::Button) -> gtk::Label {
    let row = form::row();
    let label = ui::paragraph("", "download-location");
    label.set_selectable(true);
    label.set_widget_name(id);
    row.pack_start(&label, true, true, 0);
    row.pack_start(copy, false, true, 0);
    root.add(&row);
    label
}

// A new step initially has a 1×1 allocation. GTK can scroll to the top
// before the path wraps. Reveal the focused action and nearby feedback
// after layout, without taking focus back if the user has already moved.
pub(crate) fn focus_step(button: &gtk::Button) {
    button.grab_focus();
    let laid_out = Cell::new(false);
    button.add_tick_callback(move |button, _| {
        if !button.is_focus() || !button.is_mapped() {
            return glib::ControlFlow::Break;
        }
        if !laid_out.replace(true) {
            return glib::ControlFlow::Continue;
        }
        if let Some(scroll) = button
            .ancestor(gtk::ScrolledWindow::static_type())
            .and_downcast::<gtk::ScrolledWindow>()
        {
            if let Some((_, y)) = button.translate_coordinates(&scroll, 0, 0) {
                let adjustment = scroll.vadjustment();
                let top = adjustment.value() + f64::from(y);
                let height = f64::from(button.allocated_height());
                let padding = (adjustment.page_size() - height).max(0.) / 3.;
                adjustment.clamp_page(top - padding, top + height + padding);
            }
        }
        glib::ControlFlow::Break
    });
}

pub(super) fn setup(in_settings: bool) -> gtk::Widget {
    let root = preferences::group(if in_settings {
        tr("Browser Downloads")
    } else {
        ""
    });
    root.style_context().add_class("download-setup");
    let notice = form::status("settings-downloads-feedback");
    if in_settings {
        let open = form::action("settings-downloads-open", "Open Browser Downloads", false);
        open.connect_clicked(glib::clone!(@weak notice=>move |_|{
            if crate::launch_view("--lumen-tool",Path::new("downloads")).is_err(){
                report(&notice,"Could not open Lumen.");
            }else{notice.hide();}
        }));
        root.add(&open);
    }
    let privacy = if crate::session::recovery() {
        "Browser connections are off during recovery."
    } else {
        "Share filenames and progress for active and new downloads. Private downloads and web addresses stay in the browser."
    };
    let (consent, explanation) = form::explained_check(
        "settings-downloads-enable",
        "Allow connected browsers to share downloads",
        privacy,
    );
    explanation.set_widget_name("settings-downloads-privacy");
    consent.set_active(registration::enabled());
    consent.set_sensitive(!crate::session::recovery());
    root.add(&consent);
    let row = form::row();
    let combo = gtk::ComboBoxText::new();
    combo.set_widget_name("settings-downloads-browser");
    combo.set_height_request(44);
    for browser in Browser::ALL {
        combo.append_text(browser.name());
    }
    let previous = Browser::ALL.iter().position(|b| b.installed()).unwrap_or(0);
    combo.set_active(Some(previous as u32));
    ui::accessible_name(&combo, tr("Browser"));
    preferences::scroll_page_first(&combo);
    row.pack_start(&combo, true, true, 0);
    let prepare = form::action("settings-downloads-connect", "Prepare extension", true);
    prepare.show_all();
    prepare.set_no_show_all(true);
    row.pack_start(&prepare, true, true, 0);
    root.add(&row);

    let hint = form::note("");
    hint.set_no_show_all(true);
    root.add(&hint);
    root.add(&notice);

    let instructions = ui::vbox(7);
    instructions.add(&form::note(
        "1. Paste this address into your browser’s address bar.",
    ));
    let copy_address = form::action("settings-downloads-copy-address", "Copy address", false);
    let url = step(&instructions, "settings-downloads-address", &copy_address);
    let address_copied = form::status("settings-downloads-address-copied");
    instructions.add(&address_copied);
    let guide = form::note("");
    instructions.add(&guide);
    let copy = form::action("settings-downloads-copy", "Copy path", false);
    let path = step(&instructions, "settings-downloads-path", &copy);
    let copied = form::status("settings-downloads-copied");
    instructions.add(&copied);
    instructions.add(&form::note(
        "Approve Lumen Downloads in the browser to finish.",
    ));
    instructions.show_all();
    instructions.set_no_show_all(true);
    instructions.hide();
    root.add(&instructions);
    let disconnect = form::action(
        "settings-downloads-remove",
        "Remove browser connection",
        false,
    );
    disconnect.show_all();
    disconnect.set_no_show_all(true);
    root.add(&disconnect);
    let sync = Rc::new(Cell::new(false));
    let update = glib::clone!(@weak combo,@weak consent,@weak prepare,@weak disconnect,@weak instructions,@weak hint,@weak guide,@weak path,@weak url,@weak copied,@weak address_copied,@strong sync=>move ||{
        sync.set(true);
        let enabled=registration::enabled();
        let browser=choice(&combo);
        let registered=browser.installed();
        consent.set_active(enabled);
        disconnect.set_visible(registered);
        let target = if enabled && registered {location(browser)} else {None};
        prepare.set_sensitive(enabled);
        prepare.set_visible(target.is_none());
        hint.set_visible(enabled && target.is_none());
        if enabled && target.is_none() {
            hint.set_text(tr(if registered {
                "The extension is missing or changed. Prepare it again or remove this browser connection."
            } else {
                "Prepare creates a local extension and connection file. You’ll load the extension in the browser."
            }));
        }
        copied.hide();
        address_copied.hide();
        instructions.set_visible(target.is_some());
        if let Some(target)=target {
            url.set_text(address(browser));
            let text = if browser == Browser::Firefox {
                "2. Choose Load Temporary Add-on and select this file. Repeat after restarting Firefox."
            } else {
                "2. Turn on Developer mode, choose Load unpacked and select this folder."
            };
            guide.set_text(tr(text));
            path.set_text(&target);
        } else {
            path.set_text("");
        }
        sync.set(false);
    });
    update();
    copy_address.connect_clicked(
        glib::clone!(@weak combo,@weak copied,@weak address_copied=>move |button|{
            if button.is_mapped(){
                button.clipboard(&gdk::SELECTION_CLIPBOARD).set_text(address(choice(&combo)));
                copied.hide();
                report(&address_copied,"Address copied.");
                focus_step(button);
            }
        }),
    );
    copy.connect_clicked(glib::clone!(@weak combo,@weak path,@weak copied,@weak address_copied,@weak notice,@strong update=>move |button|{
        if !button.is_mapped() {return;}
        if location(choice(&combo)).as_deref() != Some(path.text().as_str()) {
            update();
            report(&notice,"Setup changed. Check the selected browser and prepare the extension again.");
            combo.grab_focus();
            return;
        }
        button.clipboard(&gdk::SELECTION_CLIPBOARD).set_text(&path.text());
        address_copied.hide();
        report(&copied,"Path copied. Paste it in the browser’s file chooser.");
        focus_step(button);
    }));
    combo.connect_changed(glib::clone!(@weak notice,@strong update=>move |_|{
        notice.hide();
        update();
    }));
    consent.connect_toggled(glib::clone!(@weak notice,@strong update=>move |toggle|{
        if sync.get() || !toggle.is_mapped(){return;}
        if registration::allow(toggle.is_active()).is_err(){
            report(&notice,"Could not save browser access. Check your Aster settings folder.");
        }else if toggle.is_active(){
            notice.hide();
        }else{report(&notice,"Sharing is off. Browser downloads continue as usual.");}
        update();
    }));
    prepare.connect_clicked(glib::clone!(@weak combo,@weak notice,@weak copy_address,@weak instructions,@strong update=>move |_|{
        let result=choice(&combo).prepare();
        update();
        match result{
            Ok(_) if instructions.is_visible()=>{
                notice.hide();
                focus_step(&copy_address);
            },
            Err(e) if e.kind()==std::io::ErrorKind::AlreadyExists=>report(&notice,"Setup found different files. They were left unchanged."),
            _=>report(&notice,"Could not prepare the extension. Check your browser folders and the installed Aster version."),
        }
    }));
    disconnect.connect_clicked(glib::clone!(@weak combo,@weak notice,@strong update=>move |_|{
        if choice(&combo).disconnect().is_ok(){
            report(&notice,"Connection removed. Remove Lumen Downloads in the browser to finish.");
        }else{report(&notice,"Could not remove the connection. Turn off sharing above to block access.");}
        combo.grab_focus();
        update();
    }));
    let monitor = Rc::new(RefCell::new(None));
    root.connect_map(glib::clone!(@strong monitor=>move |_|{
        monitor.replace(crate::lumen::thumbnail_settings::observe(registration::PERMISSION,update.clone()));
        update();
    }));
    root.connect_unmap(move |_| {
        if let Some(m) = monitor.take() {
            m.cancel();
        }
    });
    root.upcast()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_selects_only_one_exact_browser_and_never_registers() {
        for (query, expected) in [
            ("Firefox", Some(0)),
            ("Brave downloads", Some(1)),
            ("Descargas de BRAVE Origin", Some(2)),
            ("Chromium extension", Some(3)),
            ("Google Chrome", Some(4)),
            ("extensión del navegador", None),
            ("Bravely", None),
            ("Firefox + Brave", None),
        ] {
            assert_eq!(browser_index(query), expected, "{query}");
        }
    }
}
