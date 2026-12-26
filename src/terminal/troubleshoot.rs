//! The drawer only hands off text. The shell still has to show an editable
//! review, check the active workspace's policy and receive a separate Run.
//! Never infer permission from shell prompts, exit codes or the foreground job.

use super::*;
use crate::locale::tr;

pub(super) fn excerpt(text: &str) -> String {
    // Reserve room in an 8 KiB agent draft for the user's question and
    // instructions. The last lines usually contain the actual error.
    const MAX_BYTES: usize = 6 * 1024;
    let text = text.trim_end();
    let mut start = text.len().saturating_sub(MAX_BYTES);
    while !text.is_char_boundary(start) {
        start += 1;
    }
    let mut output = String::new();
    if start > 0 {
        output.push_str("…\n");
    }
    output.extend(text[start..].chars().filter(|c| {
        matches!(c, '\n' | '\t')
            || (!c.is_control()
                && !matches!(c, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
    }));
    output
}

impl Terminal {
    pub(crate) fn on_troubleshoot(&self, callback: Troubleshoot) {
        self.0.troubleshoot.replace(Some(callback));
    }
}

impl Inner {
    pub(super) fn troubleshoot_current(self: &Rc<Self>) {
        let Some(tab) = self.current_tab().filter(|tab| tab.page.is_mapped()) else {
            return;
        };
        if let Some(open) = self.troubleshoot.borrow().clone() {
            let recent = config::load::<bool>("terminal-recent-lines");
            open(tab.shell.diagnostic_text(recent));
        }
    }

    pub(super) fn attach_troubleshooting(self: &Rc<Self>, tab: &Tab) {
        let weak = Rc::downgrade(self);
        tab.shell.widget().connect_button_press_event(move |view, event| {
            // Leave Shift+right-click and terminal selections alone.
            if event.button() != 3 || event.state().contains(ModifierType::SHIFT_MASK) {
                return glib::Propagation::Proceed;
            }
            let Some(inner) = weak.upgrade().filter(|inner| inner.popup.upgrade().is_none()) else {
                return glib::Propagation::Proceed;
            };
            let Some(current) = inner.current_tab().filter(|tab| tab.shell.widget() == view) else {
                return glib::Propagation::Proceed;
            };
            let popup = gtk::Popover::new(Some(view));
            popup.style_context().add_class("terminal-layout");
            let (x, y) = event.position();
            popup.set_pointing_to(&gdk::Rectangle::new(x as i32, y as i32, 1, 1));
            let body = ui::vbox(4);
            body.set_border_width(6);
            for label in ["Copy", "Paste", "Troubleshoot Terminal"] {
                let button = ui::button(tr(label), "flat");
                button.set_sensitive(label != "Copy" || current.shell.has_selection());
                let weak = Rc::downgrade(&inner);
                button.connect_clicked(glib::clone!(@weak popup, @weak view => move |button| {
                    let Some(inner) = weak.upgrade().filter(|i| button.is_mapped()
                        && i.popup.upgrade().as_ref() == Some(&popup)) else { return };
                    let Some(tab) = inner.current_tab().filter(|tab| tab.shell.widget() == &view) else {
                        return;
                    };
                    popup.popdown();
                    match label {
                        "Copy" => tab.shell.copy_selection(),
                        "Paste" => tab.shell.paste(),
                        _ => inner.troubleshoot_current(),
                    }
                }));
                body.add(&button);
            }
            inner.open_popup(&popup, &body);
            glib::Propagation::Stop
        });
    }
}

#[cfg(test)]
mod tests {
    use super::excerpt;

    #[test]
    fn bounded_plain_text_keeps_the_failure_utf8_and_plain_spacing() {
        let text = format!("{}: failed\n\tfile.rs:23\u{202e}\r\n", "ü".repeat(4900));
        let result = excerpt(&text);
        assert!(result.len() <= 6148);
        assert!(result.starts_with("…\n"));
        assert!(result.ends_with(": failed\n\tfile.rs:23"));
        assert_eq!(excerpt("  test\u{0}\t1\n"), "  test\t1");
    }
}
