//! Desktop calculator. Keep the last answer, history and memory local to
//! this workspace and card. A template never includes calculation history.
mod edit;
mod engine;
mod keys;
#[cfg(test)]
mod tests;
use super::{model::Card, Binding};
use crate::{locale::tr, ui};
use engine::{display, Error};
use gtk::prelude::*;
use serde::{Deserialize, Serialize};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

#[derive(Default, PartialEq, Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct State {
    scientific: bool,
    radians: bool,
    memory: Option<f64>,
    answer: Option<f64>,
    history: Vec<Calculation>,
    // Some("") represents AC. Only completed calculations go to disk.
    #[serde(skip)]
    draft: Option<String>,
}

#[derive(PartialEq, Clone, Debug, Serialize, Deserialize)]
struct Calculation {
    expression: String,
    result: f64,
    #[serde(default)]
    radians: bool,
}

const HISTORY: usize = 20;

fn uses_angles(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    ["sin", "cos", "tan"]
        .iter()
        .any(|name| lower.contains(name))
}

struct Pad {
    binding: Binding,
    state: RefCell<State>,
    done: Cell<bool>,
    alternate: Cell<bool>,
    entry: gtk::Entry,
    result: gtk::Label,
    copy: gtk::Button,
    mode: gtk::ToggleButton,
    angle: gtk::Button,
    clear_memory: gtk::Button,
    recall: gtk::Button,
    history: gtk::ToggleButton,
    body: gtk::Stack,
    rows: gtk::Box,
}

fn key(label: &str, description: &str) -> gtk::Button {
    let button = ui::button(label, "calc-key");
    button.set_focus_on_click(false);
    button.set_tooltip_text(Some(tr(description)));
    ui::accessible_name(&button, tr(description));
    button
}

fn toggle(label: &str, description: &str) -> gtk::ToggleButton {
    let button = gtk::ToggleButton::with_label(label);
    button.style_context().add_class("calc-key");
    button.set_focus_on_click(false);
    button.set_tooltip_text(Some(tr(description)));
    ui::accessible_name(&button, tr(description));
    button
}

pub(super) fn build(outer: &gtk::Box, card: &Card, binding: Binding) {
    let mut state = card.calculator.clone();
    state.history.retain(|row| {
        row.result.is_finite()
            && row.expression.chars().count() <= engine::LIMIT as usize
            && !row.expression.chars().any(crate::text::invisible)
    });
    state.history.truncate(HISTORY);
    if state.draft.is_none() {
        if let Some(row) = state
            .history
            .first()
            .filter(|row| row.radians != state.radians && uses_angles(&row.expression))
        {
            state.draft = Some(row.expression.clone());
        }
    }
    let body = gtk::Stack::new();
    let entry = gtk::Entry::new();
    entry.set_widget_name("calc-input");
    entry.style_context().add_class("aster-search");
    ui::accessible_name(&entry, tr("Calculation"));
    entry.set_width_chars(5);
    entry.set_max_length(engine::LIMIT);
    entry.set_placeholder_text(Some("0"));
    EntryExt::set_alignment(&entry, 1.);
    entry.set_input_purpose(gtk::InputPurpose::FreeForm);
    let result = ui::short("0", "calc-result", 1);
    result.set_xalign(1.);
    result.set_widget_name("calc-result");
    super::fit_number(&result);
    if let Some(info) = result.accessible() {
        info.set_role(gtk::atk::Role::Statusbar);
    }
    let copy = ui::icon_button("edit-copy-symbolic", tr("Copy result"));
    copy.set_widget_name("calc-copy");
    copy.set_focus_on_click(false);
    let output = ui::hbox(5);
    output.pack_start(&result, true, true, 0);
    output.add(&copy);
    let root = ui::vbox(5);
    root.style_context().add_class("calculator");
    root.add(&entry);
    root.add(&output);

    let mode = toggle("ƒx", "Scientific mode");
    mode.set_widget_name("calc-scientific");
    mode.set_active(state.scientific);
    let angle = key("", "Switch between degrees and radians");
    angle.set_widget_name("calc-angle");
    let clear_memory = key("MC", "Clear memory");
    let recall = key("MR", "Recall memory");
    let plus = key("M+", "Add to memory");
    let minus = key("M−", "Subtract from memory");
    let history = toggle("", "Calculation history");
    history.set_widget_name("calc-history");
    history.set_image(Some(&ui::icon("document-open-recent-symbolic", 15)));
    history.set_always_show_image(true);
    let tools = ui::hbox(3);
    tools.style_context().add_class("calc-tools");
    for button in [
        mode.upcast_ref(),
        &angle,
        &clear_memory,
        &recall,
        &plus,
        &minus,
        history.upcast_ref(),
    ] {
        tools.pack_start(button, true, true, 0);
    }
    root.add(&tools);
    let past = ui::vbox(4);
    let rows = ui::vbox(4);
    let scroll = ui::scroll(&rows);
    past.pack_start(&scroll, true, true, 0);
    let forget = key(tr("Clear History"), "Clear History");
    forget.set_widget_name("calc-clear-history");
    past.add(&forget);
    body.add_named(&past, "history");
    root.pack_start(&body, true, true, 0);
    outer.pack_start(&root, true, true, 0);
    let pad = Rc::new(Pad {
        state: RefCell::new(state),
        binding,
        done: Cell::new(false),
        alternate: Cell::new(false),
        entry,
        result,
        copy,
        mode,
        angle,
        clear_memory,
        recall,
        history,
        body,
        rows,
    });
    for scientific in [false, true] {
        for alternate in [false, true] {
            if !scientific && alternate {
                continue;
            }
            let grid = pad.keys(scientific, alternate);
            pad.body.add_named(&grid, page(scientific, alternate));
        }
    }
    root.show_all();
    pad.refresh_controls();
    if let Some(draft) = &pad.state.borrow().draft {
        pad.entry.set_text(draft);
        pad.entry.set_position(-1);
        pad.preview();
    } else if let Some(value) = pad.state.borrow().answer {
        if let Some(row) = pad.state.borrow().history.first() {
            pad.entry.set_text(&row.expression);
            pad.entry.set_position(-1);
        }
        pad.done.set(true);
        pad.show(&display(value), false);
    }
    pad.connect(&plus, &minus, &forget);
    // Descendant callbacks hold weak references. The outer card is the
    // sole owner of the controller, even when a workspace is replaced.
    outer.connect_destroy(move |_| {
        let _ = &pad;
    });
}

fn page(scientific: bool, alternate: bool) -> &'static str {
    match (scientific, alternate) {
        (false, _) => "basic",
        (true, false) => "science",
        (true, true) => "inverse",
    }
}

impl Pad {
    fn connect(self: &Rc<Self>, plus: &gtk::Button, minus: &gtk::Button, forget: &gtk::Button) {
        // Reject a long paste as a unit. Evaluating just the prefix that
        // fitted in a GtkEntry can yield a plausible but incorrect answer.
        self.entry
            .connect_insert_text(glib::clone!(@weak self as pad => move |entry,text,_| {
                let free = (engine::LIMIT - i32::from(entry.text_length())).max(0) as usize;
                if text.chars().nth(free).is_some() {
                    entry.stop_signal_emission_by_name("insert-text");
                    pad.error(Error::Complexity);
                }
            }));
        self.entry
            .connect_changed(glib::clone!(@weak self as pad => move |_| {
                pad.remember_input();
                pad.preview();
            }));
        self.entry
            .connect_activate(glib::clone!(@weak self as pad => move |_| pad.press("=")));
        self.entry
            .connect_paste_clipboard(glib::clone!(@weak self as pad => move |entry| {
                if pad.done.get() && entry.selection_bounds().is_none() {
                    entry.select_region(0, -1);
                }
            }));
        self.entry.connect_key_press_event(glib::clone!(@weak self as pad => @default-return glib::Propagation::Proceed, move |entry,event| {
            use gdk::keys::constants as k;
            let key = event.keyval();
            let modifiers = event.state() & gtk::accelerator_get_default_mod_mask();
            if modifiers == gdk::ModifierType::CONTROL_MASK && key == k::c
                && entry.selection_bounds().is_none() && pad.copy.is_sensitive() {
                pad.copy.emit_clicked();
                return glib::Propagation::Stop;
            }
            if modifiers.intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::MOD1_MASK | gdk::ModifierType::SUPER_MASK) {
                return glib::Propagation::Proceed;
            }
            if matches!(key,k::equal|k::KP_Equal|k::Escape) {
                pad.press(if key==k::Escape { "AC" } else { "=" });
                return glib::Propagation::Stop;
            }
            if pad.done.get() {
                if let Some(c) = key.to_unicode().filter(|c| !c.is_control()) {
                    // Allow spaces around a typed operator after Enter.
                    // A leading space must not discard the completed answer.
                    if c.is_whitespace() && entry.selection_bounds().is_none()
                        && entry.position() == i32::from(entry.text_length()) {
                        return glib::Propagation::Stop;
                    }
                    pad.start(&c.to_string());
                } else if matches!(key, k::Left | k::Right | k::Home | k::End | k::Delete | k::BackSpace
                    | k::KP_Left | k::KP_Right | k::KP_Home | k::KP_End | k::KP_Delete) {
                    // Only editing/navigation should leave result mode. Shift
                    // by itself is the first keystroke of +, * and %.
                    pad.done.set(false);
                }
            }
            glib::Propagation::Proceed
        }));
        self.copy
            .connect_clicked(glib::clone!(@weak self as pad => move |_| {
                if pad.binding.current() {
                    gtk::Clipboard::get(&gdk::SELECTION_CLIPBOARD).set_text(&pad.result.text());
                }
            }));
        self.mode
            .connect_toggled(glib::clone!(@weak self as pad => move |button| {
                pad.state.borrow_mut().scientific = button.is_active();
                pad.alternate.set(false);
                pad.history.set_active(false);
                pad.save();
            }));
        self.history
            .connect_toggled(glib::clone!(@weak self as pad => move |_| pad.refresh_controls()));
        self.angle
            .connect_clicked(glib::clone!(@weak self as pad => move |_| {
                let radians = pad.state.borrow().radians;
                pad.state.borrow_mut().radians = !radians;
                if uses_angles(&pad.entry.text()) {
                    pad.remember_input();
                }
                pad.save();
                if !pad.done.get() { pad.preview(); }
            }));
        forget.connect_clicked(glib::clone!(@weak self as pad => move |_| {
            pad.state.borrow_mut().history.clear();
            pad.state.borrow_mut().answer = None;
            if pad.done.get() {
                pad.press("AC");
            } else {
                pad.preview();
            }
            pad.save();
        }));
        for (button, action) in [
            (plus, "M+"),
            (minus, "M−"),
            (&self.clear_memory, "MC"),
            (&self.recall, "MR"),
        ] {
            button.connect_clicked(glib::clone!(@weak self as pad => move |_| pad.press(action)));
        }
    }

    fn refresh_controls(self: &Rc<Self>) {
        let state = self.state.borrow();
        self.angle
            .set_label(if state.radians { "RAD" } else { "DEG" });
        ui::accessible_name(
            &self.angle,
            if state.radians {
                tr("Radians")
            } else {
                tr("Degrees")
            },
        );
        self.clear_memory.set_sensitive(state.memory.is_some());
        self.recall.set_sensitive(state.memory.is_some());
        if self.history.is_active() {
            for child in self.rows.children() {
                self.rows.remove(&child);
            }
            if state.history.is_empty() {
                self.rows
                    .add(&ui::paragraph(tr("No calculations yet"), "muted"));
            }
            for row in &state.history {
                let value = display(row.result);
                let units = if !uses_angles(&row.expression) {
                    ""
                } else if row.radians {
                    "RAD · "
                } else {
                    "DEG · "
                };
                let expression = format!("{units}{}", row.expression);
                let line = format!("{expression} = {value}");
                let item = gtk::Button::new();
                item.style_context().add_class("calc-key");
                // The button recalls the result, so keep that number visible
                // even when the expression occupies several hundred characters.
                let content = ui::hbox(4);
                content.style_context().add_class("calc-history-line");
                let text = ui::short(&expression, "calc-history-expression", 1);
                text.set_ellipsize(pango::EllipsizeMode::Middle);
                text.set_xalign(1.);
                let answer = ui::label(&format!("= {value}"), "calc-history-result");
                content.pack_start(&text, true, true, 0);
                content.pack_end(&answer, false, false, 0);
                item.add(&content);
                ui::accessible_name(&item, &line);
                item.set_tooltip_text(Some(&format!("{}\n{line}", tr("Use this result"))));
                let n = row.result;
                item.connect_clicked(glib::clone!(@weak self as pad => move |_| {
                    pad.history.set_active(false);
                    pad.insert("MR", Some(n));
                }));
                self.rows.add(&item);
            }
            self.rows.show_all();
            self.body.set_visible_child_name("history");
        } else {
            self.body
                .set_visible_child_name(page(state.scientific, self.alternate.get()));
        }
    }

    fn remember_input(&self) {
        self.done.set(false);
        let draft = Some(self.entry.text().to_string());
        self.state.borrow_mut().draft = draft.clone();
        self.binding.edit(|card| card.calculator.draft = draft);
    }

    fn save(self: &Rc<Self>) {
        self.binding
            .update(|card| card.calculator = self.state.borrow().clone());
        self.refresh_controls();
    }

    fn show(&self, text: &str, error: bool) {
        self.result.set_text(text);
        self.result.set_tooltip_text(Some(text));
        self.copy.set_sensitive(!error && !text.is_empty());
        let style = self.result.style_context();
        if error {
            style.add_class("calc-error");
        } else {
            style.remove_class("calc-error");
        }
    }

    fn eval(&self, text: &str) -> Result<f64, Error> {
        let state = self.state.borrow();
        engine::evaluate(text, state.radians, state.answer)
    }

    fn preview(&self) {
        let text = self.entry.text();
        if text.is_empty() {
            self.show("0", false);
            return;
        }
        match self.eval(&text) {
            Ok(n) => self.show(&display(n), false),
            Err(Error::Zero) => self.error(Error::Zero),
            Err(Error::Domain) => self.error(Error::Domain),
            Err(_) => self.show("", false),
        }
    }

    fn error(&self, err: Error) {
        self.show(
            tr(match err {
                Error::Incomplete | Error::Syntax => "Check the expression",
                Error::Domain => "Undefined",
                Error::Zero => "Cannot divide by zero",
                Error::Range => "Outside number range",
                Error::Complexity => "Expression too long",
                Error::NoAnswer => "No previous answer",
            }),
            true,
        );
    }

    fn start(&self, key: &str) {
        if self.done.replace(false) {
            if key == "⌫"
                || self.entry.selection_bounds().is_some()
                || self.entry.position() < self.entry.text_length().into()
            {
                return;
            }
            let answer = self.state.borrow().answer;
            let continue_with = matches!(
                key,
                "+" | "-"
                    | "−"
                    | "×"
                    | "*"
                    | "x"
                    | "X"
                    | "÷"
                    | "/"
                    | "^"
                    | "%"
                    | "xʸ"
                    | "x²"
                    | "x³"
                    | "²"
                    | "³"
                    | "n!"
                    | "!"
                    | "±"
                    | "1/x"
                    | "√"
                    | "∛"
                    | "sin"
                    | "cos"
                    | "tan"
                    | "asin"
                    | "acos"
                    | "atan"
                    | "ln"
                    | "log"
                    | "exp"
                    | "abs"
                    | "10ˣ"
            );
            let text = answer
                .filter(|_| continue_with)
                .map(edit::literal)
                .unwrap_or_default();
            self.entry.set_text(&text);
            self.entry.set_position(-1);
        }
    }

    fn press(self: &Rc<Self>, key: &str) {
        if !self.binding.current() {
            return;
        }
        if key == "2nd" {
            self.alternate.set(!self.alternate.get());
            self.refresh_controls();
            return;
        }
        if key == "MC" {
            self.state.borrow_mut().memory = None;
            self.save();
            return;
        }
        let expression = edit::close(&self.entry.text());
        if matches!(key, "=" | "M+" | "M−") {
            let value = match self.state.borrow().answer.filter(|_| self.done.get()) {
                Some(n) => Ok(n),
                None => self.eval(&expression),
            };
            let Ok(n) = value else {
                self.error(value.unwrap_err());
                return;
            };
            if key == "=" {
                if self.done.get() {
                    return;
                }
                if self.entry.text().as_str() != expression {
                    self.entry.set_text(&expression);
                    self.entry.set_position(-1);
                }
                let mut state = self.state.borrow_mut();
                state.answer = Some(n);
                state.draft = None;
                let radians = state.radians;
                state.history.insert(
                    0,
                    Calculation {
                        expression,
                        result: n,
                        radians,
                    },
                );
                state.history.truncate(HISTORY);
                self.done.set(true);
                self.show(&display(n), false);
            } else {
                let old = self.state.borrow().memory.unwrap_or_default();
                let sum = engine::sum(old, if key == "M+" { n } else { -n });
                if !sum.is_finite() {
                    self.error(Error::Range);
                    return;
                }
                self.state.borrow_mut().memory = Some(sum);
            }
            self.save();
            return;
        }
        if key == "AC" {
            self.done.set(false);
            self.entry.set_text("");
            self.show("0", false);
            self.entry.grab_focus();
            return;
        }
        let recalled = if key == "MR" {
            self.state.borrow().memory
        } else {
            self.state.borrow().answer
        };
        self.insert(key, recalled);
    }

    fn insert(&self, key: &str, recalled: Option<f64>) {
        if !self.binding.current() {
            return;
        }
        self.start(key);
        let entry = &self.entry;
        let (a, b) = entry
            .selection_bounds()
            .unwrap_or_else(|| (entry.position(), entry.position()));
        if let Some((text, pos)) = edit::edit(&entry.text(), (a, b), key, recalled) {
            entry.grab_focus();
            entry.set_text(&text);
            entry.set_position(pos);
        } else {
            self.error(if key == "Ans" && recalled.is_none() {
                Error::NoAnswer
            } else {
                Error::Complexity
            });
        }
    }
}
