//! Small responsive controls used by the source and review views.
use super::*;

pub(super) use crate::ui::preferences::form::{action, check, note, row, status};

pub(super) struct Field {
    pub view: gtk::TextView,
    pub buffer: gtk::TextBuffer,
    pub scroll: gtk::ScrolledWindow,
}

impl Field {
    pub fn new(
        desk: &Rc<Desk>,
        id: &str,
        label: &str,
        height: i32,
        limit: i32,
        error: &gtk::Label,
    ) -> Self {
        let view = gtk::TextView::new();
        view.set_widget_name(id);
        ui::accessible_name(&view, tr(label));
        view.set_wrap_mode(gtk::WrapMode::WordChar);
        // Keep the first and last character clear of both focus outlines.
        view.set_left_margin(6);
        view.set_right_margin(6);
        view.set_top_margin(5);
        view.set_bottom_margin(5);
        let owner = Rc::downgrade(desk);
        super::protect(&view, limit, error, move |view| {
            owner.upgrade().is_some_and(|desk| desk.ready(view))
        });
        let buffer = view.buffer().expect("GTK text view has a buffer");
        let scroll = ui::wrapped_scroll(&view);
        scroll.set_min_content_height(height);
        scroll.style_context().add_class("field");
        Self {
            view,
            buffer,
            scroll,
        }
    }
    pub fn text(&self) -> String {
        let (start, end) = self.buffer.bounds();
        self.buffer
            .text(&start, &end, true)
            .unwrap_or_default()
            .into()
    }
}

/// Shared by the source, review and Assistant evidence editors. Attach
/// once before realizing a view. The callback must also check the current
/// workspace and should hold only weak references to its host.
pub(crate) fn protect(
    view: &gtk::TextView,
    limit: i32,
    error: &gtk::Label,
    ready: impl Fn(&gtk::TextView) -> bool + 'static,
) {
    let ready = Rc::new(move |w: &gtk::TextView| w.is_mapped() && w.is_sensitive() && ready(w));
    view.set_accepts_tab(false);
    view.set_input_hints(gtk::InputHints::NO_SPELLCHECK);
    let buffer = view.buffer().expect("GTK text view has a buffer");
    // Only accept plain text. Avoid hidden rich text and avoid
    // deleting a selected passage if an incoming paste cannot fit.
    // A late clipboard reply cannot write into a parked or revoked
    // view, replace a newer edit, or trigger any sharing action.
    let changes = Rc::new(Cell::new(0u64));
    buffer.connect_changed(glib::clone!(@strong changes, @strong error => move |_| {
        changes.set(changes.get().wrapping_add(1));
        error.hide();
    }));
    buffer.connect_insert_text(glib::clone!(@strong error => move |buffer, _, text| {
        if !allowed(&error, text, buffer.char_count(), limit) {
            buffer.stop_signal_emission_by_name("insert-text");
        }
    }));
    view.connect_paste_clipboard(glib::clone!(@strong error, @strong ready, @strong changes => move |view| {
        view.stop_signal_emission_by_name("paste-clipboard");
        if !ready(view) || !view.is_editable() { return; }
        let Some(buffer) = view.buffer() else { return };
        let before = changes.get();
        let cursor = buffer.cursor_position();
        let selection = selected(&buffer);
        let board = view.clipboard(&gdk::SELECTION_CLIPBOARD);
        board.request_text(glib::clone!(@strong error, @weak view, @strong ready, @strong changes => move |_, value| {
            let Some(buffer) = view.buffer() else { return };
            if !ready(&view) || !view.is_editable() || before != changes.get()
                || cursor != buffer.cursor_position() || selection != selected(&buffer)
            { return; }
            let Some(text) = value.filter(|s| !s.is_empty()) else { return };
            let count = buffer.char_count() - selection.map_or(0, |(a,b)| b - a);
            if !allowed(&error, text, count, limit) { return; }
            buffer.begin_user_action();
            buffer.delete_selection(true, true);
            buffer.insert_at_cursor(text);
            buffer.end_user_action();
            if let Some(mark) = buffer.get_insert() { view.scroll_mark_onscreen(&mark); }
        }));
    }));
    view.drag_dest_set_target_list(Some(&gtk::TargetList::new(&[])));
    ui::private_selection(view);
    view.connect_copy_clipboard(glib::clone!(@strong ready => move |view| {
        view.stop_signal_emission_by_name("copy-clipboard");
        if ready(view) { copy_selection(view, false); }
    }));
    view.connect_cut_clipboard(glib::clone!(@strong ready => move |view| {
        view.stop_signal_emission_by_name("cut-clipboard");
        if ready(view) { copy_selection(view, true); }
    }));
}

pub(crate) fn copy_text(text: String) -> bool {
    !text.is_empty() && text.chars().all(visible) && copy(text.into_bytes(), false)
}

fn selected(buffer: &gtk::TextBuffer) -> Option<(i32, i32)> {
    buffer
        .selection_bounds()
        .map(|(a, b)| (a.offset(), b.offset()))
}

fn allowed(error: &gtk::Label, text: &str, current: i32, limit: i32) -> bool {
    let available = limit.saturating_sub(current).max(0) as usize;
    let message = if text.len() > available * 4 || text.chars().count() > available {
        tr("Text exceeds the limit of {n} characters. Paste a shorter excerpt.")
            .replace("{n}", &limit.to_string())
    } else if !text.chars().all(visible) {
        tr("This text contains hidden control characters. Paste plain text instead.").to_owned()
    } else {
        return true;
    };
    error.set_text(&message);
    error.show();
    false
}

fn copy_selection(view: &gtk::TextView, cut: bool) {
    let Some(buffer) = view.buffer() else { return };
    let Some((a, b)) = buffer.selection_bounds() else {
        return;
    };
    let Some(text) = buffer.text(&a, &b, true) else {
        return;
    };
    if copy_text(text.into()) && cut && view.is_editable() {
        buffer.delete_selection(true, true);
    }
}

/// Aster and KDE clipboard managers understand this private-data hint.
/// Recipients can still read any deliberate copy, so the UI also warns.
pub(super) fn copy(bytes: impl AsRef<[u8]> + 'static, image: bool) -> bool {
    let board = gtk::Clipboard::get(&gdk::SELECTION_CLIPBOARD);
    let targets: &[&str] = if image {
        &["image/png"]
    } else {
        &["UTF8_STRING", "text/plain;charset=utf-8", "text/plain"]
    };
    let mut formats: Vec<_> = targets
        .iter()
        .map(|name| gtk::TargetEntry::new(name, gtk::TargetFlags::empty(), 0))
        .collect();
    formats.push(gtk::TargetEntry::new(
        "application/x-kde-passwordManagerHint",
        gtk::TargetFlags::empty(),
        1,
    ));
    board.set_with_data(&formats, move |_, selection, hint| {
        let value = if hint == 1 { b"secret" } else { bytes.as_ref() };
        selection.set(&selection.target(), 8, value);
    })
}
