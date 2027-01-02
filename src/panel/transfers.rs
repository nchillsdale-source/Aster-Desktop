//! A transient progress control. It occupies no panel space at idle and
//! has a fixed compact width while bytes, count or progress change.
use super::*;

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(crate) struct TransferStatus {
    pub count: u64,
    pub paused: u64,
    pub waiting: u64,
    pub percent: Option<u8>,
    pub browser_only: bool,
}

pub(super) struct Indicator {
    pub button: gtk::Button,
    label: gtk::Label,
    current: Rc<Cell<TransferStatus>>,
}

impl Indicator {
    pub fn new(shell: &Rc<Shell>) -> Self {
        let button = gtk::Button::new();
        button.set_widget_name("panel-transfers");
        button.set_focus_on_click(false);
        button.set_no_show_all(true);
        let content = ui::hbox(4);
        let icon = ui::icon("aster-transfers", 18);
        let label = ui::label("", "panel-transfer-count");
        label.set_width_chars(3);
        label.set_xalign(0.5);
        content.add(&icon);
        content.add(&label);
        content.show_all();
        button.add(&content);
        let current = Rc::new(Cell::new(TransferStatus::default()));
        button.connect_clicked(glib::clone!(@weak shell, @strong current=>move |button|{
            if button.is_mapped(){
                shell.show_transfers(current.get().browser_only);
            }
        }));
        Self {
            button,
            label,
            current,
        }
    }

    fn text(&self) {
        let state = self.current.get();
        if state.count == 0 {
            return;
        }
        let mut hint = format!("{} · {}", tr("Transfer Manager"), state.count);
        if let Some(pct) = state.percent {
            hint.push_str(&format!(" · {pct}%"));
        }
        if state.paused > 0 {
            hint.push_str(&format!(" · {} {}", state.paused, tr("paused")));
        }
        if state.waiting > 0 {
            hint.push_str(&format!(" · {} ({})", tr("Needs attention"), state.waiting));
        }
        hint.push_str(" · Super+Shift+J");
        self.button.set_tooltip_text(Some(&hint));
        ui::accessible_name(&self.button, &hint);
        let text = if state.waiting > 0 {
            "!".to_owned()
        } else if state.count > 99 {
            "99+".to_owned()
        } else {
            state.count.to_string()
        };
        if self.label.text().as_str() != text {
            self.label.set_text(&text);
        }
        flag(&self.button, "transfer-attention", state.waiting > 0);
    }

    pub fn style(&self, presenting: bool, narrow: bool) {
        let visible = self.current.get().count > 0 && !presenting;
        self.button.set_visible(visible);
        self.label.set_visible(!narrow);
        if visible {
            self.text();
        }
    }
}

impl Panel {
    pub(crate) fn transfer_progress(&self, status: TransferStatus) {
        let old = self.transfers.current.replace(status);
        if (old.count == 0) != (status.count == 0) {
            self.style();
        } else if old != status && self.transfers.button.get_visible() {
            self.transfers.text();
        }
    }
}
