//! Offline help and an inspectable local-model prompt. Only the public
//! reference is sent to external clients. Keep both views tied to the
//! same embedded text so documentation can never drift between windows.
use super::*;
use crate::{locale::tr, shell::GuideOrigin};

/// Keep full keyboard shortcuts, hyphenated names and Markdown labels
/// searchable with ordinary words (Wi-Fi, wifi, Super+A and Super A).
fn key(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

pub fn page(shell: &Rc<Shell>, origin: GuideOrigin, search: &gtk::SearchEntry) -> gtk::Widget {
    let head = ui::window::header(
        tr("Aster User Guide"),
        "aster-user-guide",
        tr("Close Aster User Guide"),
    );
    if origin.parent().is_some() {
        let back = ui::icon_button("go-previous-symbolic", tr("Back from Aster User Guide"));
        back.connect_clicked(glib::clone!(@weak shell =>move |_| shell.leave_guide(origin)));
        head.add(&back);
    }
    let inspect = gtk::ToggleButton::with_label(tr("AI Instructions"));
    inspect.style_context().add_class("secondary");
    inspect.set_widget_name("guide-inspect");
    inspect.set_tooltip_text(Some(tr("Inspect the instructions for local AI")));
    head.add(&inspect);

    let stack = gtk::Stack::new();
    stack.set_homogeneous(false);
    let reference = ui::vbox(12);
    search.set_widget_name("guide-search");
    search.style_context().add_class("aster-search");
    search.set_placeholder_text(Some(tr("Search the guide")));
    search.set_tooltip_text(Some(tr("Search the guide · Ctrl+F")));
    search.set_max_length(120);
    search.set_width_chars(10);
    if let Some(info) = search.accessible() {
        info.set_name(tr("Search the guide"));
    }
    reference.add(search);

    let topics = ui::vbox(16);
    topics.set_margin_end(6);
    let mut sections = Vec::new();
    // Each level-two heading marks a whole task. Show all steps of each
    // matching task, including warnings, even if just one line matches.
    for (i, section) in MANUAL.split("\n## ").enumerate() {
        let article = if i == 0 {
            markdown::reply(section)
        } else {
            markdown::reply(&format!("## {section}"))
        };
        topics.add(&article);
        sections.push((key(section), article));
    }
    let empty = ui::paragraph(
        tr("No matching topics. Try a shortcut or a name like Wi-Fi."),
        "muted",
    );
    empty.set_widget_name("guide-empty");
    empty.set_no_show_all(true);
    topics.add(&empty);
    let view = ui::scroll(&topics);
    view.set_widget_name("aster-guide");
    reference.pack_start(&view, true, true, 0);
    stack.add_named(&reference, "manual");

    // A short, bounded index avoids parsing or constructing new GTK widgets
    // for every keystroke. Move the first match into view after filtering.
    search.connect_changed(glib::clone!(@weak view => move |entry| {
        let text = entry.text();
        let words: Vec<_> = text.split_whitespace().map(key).filter(|s|!s.is_empty()).collect();
        let mut matched = false;
        for (topic, widget) in &sections {
            let show = words.iter().all(|word| topic.contains(word));
            widget.set_visible(show);
            matched |= show;
        }
        empty.set_visible(!matched);
        view.vadjustment().set_value(0.);
    }));

    let prompt = ui::vbox(12);
    prompt.add(&ui::paragraph(tr("Assistant and local Agent Center tasks receive this guide with the current mode and permissions. External clients receive the public guide without those details."), "caption"));
    let raw = ui::paragraph("", "guide-prompt");
    raw.set_widget_name("guide-prompt");
    raw.set_selectable(true);
    raw.set_margin_end(6);
    let source = ui::scroll(&raw);
    prompt.pack_start(&source, true, true, 0);
    stack.add_named(&prompt, "prompt");
    // Refresh the flag snapshot when reopening a minimized guide, too.
    raw.connect_map(glib::clone!(@weak shell => move |label| {
        label.set_text(&Guide::new(&shell.project(), shell.nested).system());
    }));
    inspect.connect_toggled(glib::clone!(@weak stack, @weak search => move |toggle| {
        if toggle.is_active() {
            stack.set_visible_child_name("prompt");
        } else {
            stack.set_visible_child_name("manual");
            search.grab_focus();
        }
    }));
    let body = ui::vbox(0);
    body.pack_start(&stack, true, true, 0);
    ui::window::wrap(&head, &body).upcast()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn topics_also_match_plain_shortcut_and_network_queries() {
        let doc = key(MANUAL);
        for term in [
            "Ctrl Alt S",
            "Super+A",
            "wifi",
            "backup & restore",
            "high contrast",
        ] {
            assert!(doc.contains(&key(term)), "missing {term}");
        }
    }
}
