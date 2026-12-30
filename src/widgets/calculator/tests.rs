//! Exercise real buttons, keyboard entry, editing, the delayed workspace
//! writer and the card's minimum allocation in the isolated Wayland fixture.
use super::*;
use crate::{
    config,
    widgets::{
        model::{Desktop, Kind, Recipe, Size},
        tests::{descendants, settle},
        Board,
    },
};

#[test]
#[ignore = "private Wayland fixture"]
fn calculator_widget() {
    exercise(false);
}

#[test]
#[ignore = "private Wayland fixture"]
fn calculator_widget_spanish_large() {
    exercise(true);
}

fn named<T: IsA<gtk::Widget>>(root: &gtk::Widget, id: &str) -> T {
    descendants(root)
        .into_iter()
        .find(|w| w.widget_name() == id)
        .unwrap_or_else(|| panic!("No control {id}"))
        .downcast::<T>()
        .unwrap()
}

fn button(root: &gtk::Widget, name: &str) -> gtk::Button {
    descendants(root)
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Button>().ok())
        .find(|b| b.is_mapped() && b.label().as_deref() == Some(name))
        .unwrap_or_else(|| panic!("No visible key {name}"))
}

fn exercise(large: bool) {
    assert_eq!(std::env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    let tmp = tempfile::tempdir().unwrap();
    std::env::set_var("XDG_CONFIG_HOME", tmp.path());
    gtk::init().unwrap();
    if large {
        config::save("language", &serde_json::json!({"language":"spanish"})).unwrap();
        config::save(
            "accessibility",
            &serde_json::json!({"size":"larger","contrast":true,"reduce_motion":true}),
        )
        .unwrap();
        crate::locale::initialize();
        assert_eq!(tr("Calculator"), "Calculadora");
    }
    crate::install_styles();
    let surface = Board::new(|_| {}, |m| panic!("{m}"));
    let board = surface.active.borrow().clone();
    board.desktop.borrow_mut().widgets.clear();
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_default_size(780, 590);
    window.add(&board.canvas);
    window.show_all();
    let mut recipe = Recipe::new(Kind::Calculator);
    if large {
        // Combine the largest text, Spanish controls and narrowest keypad.
        recipe.size = Size::Small;
    }
    let card = || {
        settle();
        board.views.borrow()[0]
            .widget
            .clone()
            .upcast::<gtk::Widget>()
    };
    board.apply(None, recipe.clone());
    let initial = card();
    let press = |keys: &[&str]| {
        for k in keys {
            let b = button(&initial, k);
            assert!(b.is_sensitive(), "{k}");
            b.emit_clicked();
        }
    };
    let result: gtk::Label = named(&initial, "calc-result");
    let entry: gtk::Entry = named(&initial, "calc-input");
    let mode: gtk::ToggleButton = named(&initial, "calc-scientific");
    let past: gtk::ToggleButton = named(&initial, "calc-history");
    let copy: gtk::Button = named(&initial, "calc-copy");
    let state = || board.desktop.borrow().widgets[0].calculator.clone();
    let suffix = if large { "-es" } else { "" };
    press(&["2", "+", "3", "×", "4", "="]);
    assert_eq!(result.text(), "14");
    assert!(entry.is_focus());
    settle();
    ui::capture_widget(&initial, &format!("calculator-basic{suffix}"));
    assert!(!button(&initial, "MR").is_sensitive());
    press(&["M+", "AC", "MR", "÷", "2", "="]);
    assert_eq!(result.text(), "7");
    press(&["M−", "AC", "MR", "="]);
    assert_eq!(result.text(), "7");
    press(&["1", "÷", "3", "=", "×", "3", "="]);
    assert_eq!(result.text(), "1");
    press(&[
        "MC", "AC", ".", "1", "M+", "AC", ".", "2", "M+", "AC", ".", "3", "M−", "AC", "MR",
    ]);
    assert_eq!(result.text(), "0");
    mode.emit_clicked();
    settle();
    press(&["AC", "sin", "3", "0", "="]);
    assert_eq!(result.text(), "0.5");
    press(&["DEG", "="]);
    assert_eq!(result.text(), display(30f64.sin()));
    assert!(state().history[0].radians && !state().history[1].radians);
    press(&["RAD", "="]);
    assert_eq!(result.text(), "0.5");
    press(&["MC", "M+", "AC", "MR"]);
    assert_eq!(entry.text(), "0.5");
    press(&["2nd", "asin", "="]);
    assert_eq!(result.text(), "30");
    press(&["2", "x³", "x³", "="]);
    assert_eq!(entry.text(), "(2³)³");
    assert_eq!(result.text(), "512");
    press(&["3", "10ˣ", "±", "="]);
    assert_eq!(result.text(), "-1000");
    press(&["2", "MR", "="]);
    assert_eq!(entry.text(), "2×0.5");
    assert_eq!(result.text(), "1");
    press(&["3", "Ans", "="]);
    assert_eq!(entry.text(), "3×1");
    assert_eq!(result.text(), "3");
    press(&["4"]);
    past.emit_clicked();
    settle();
    let history_row = descendants(&initial)
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Button>().ok())
        .find(|b| {
            b.is_mapped() && b.accessible().and_then(|a| a.name()).as_deref() == Some("3×1 = 3")
        })
        .expect("most recent result should be selectable");
    history_row.emit_clicked();
    assert!(!past.is_active());
    assert_eq!(entry.text(), "4×3");
    assert_eq!(result.text(), "12");
    press(&["DEG"]);
    entry.set_text("sin(π/2)");
    entry.emit_activate();
    assert_eq!(result.text(), "1");
    assert!(state().radians);
    entry.set_text("1/0");
    entry.emit_activate();
    assert_eq!(result.text(), tr("Cannot divide by zero"));
    assert!(!copy.is_sensitive());
    entry.set_text("200+10%");
    entry.emit_activate();
    assert_eq!(result.text(), "220");
    assert!(copy.is_sensitive());
    press(&["2nd"]);
    entry.set_text("2+3");
    entry.emit_activate();
    entry.select_region(0, -1);
    press(&["x²", "="]);
    assert_eq!(result.text(), "25");
    press(&["AC"]);
    entry.insert_text(&"9".repeat(engine::LIMIT as usize + 1), &mut 0);
    assert!(entry.text().is_empty());
    assert_eq!(result.text(), tr("Expression too long"));
    for i in 0..25 {
        entry.set_text(&format!("{i}²"));
        entry.emit_activate();
    }
    assert_eq!(state().history.len(), HISTORY);
    assert_eq!(state().history[0].result, 576.);
    entry.set_text(&format!("{}-1.23456789012345e-200", "0+".repeat(90)));
    entry.emit_activate();
    past.emit_clicked();
    settle();
    let long_result = descendants(&initial)
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Label>().ok())
        .find(|label| label.is_mapped() && label.text() == "= -1.23456789012345e-200")
        .expect("a long expression must not hide its result");
    let (left, _) = long_result.translate_coordinates(&initial, 0, 0).unwrap();
    assert!(left >= 0 && left + long_result.allocated_width() <= initial.allocated_width());
    assert!(long_result.preferred_width().0 <= long_result.allocated_width());
    ui::capture_widget(&initial, &format!("calculator-history{suffix}"));
    let clear: gtk::Button = named(&initial, "calc-clear-history");
    assert!(clear.is_mapped());
    clear.emit_clicked();
    assert!(state().history.is_empty());
    assert!(state().answer.is_none());
    assert!(entry.text().is_empty());
    assert!(state().memory.is_some());
    past.emit_clicked();
    press(&["AC", "π", "×", "2", "="]);
    let saved = state();
    let stale = button(&initial, "MC");
    for (size, label) in [
        (Size::Small, "small"),
        (Size::Medium, "medium"),
        (Size::Large, "large"),
    ] {
        recipe.size = size;
        board.apply(Some(0), recipe.clone());
        let view = card();
        stale.emit_clicked();
        assert_eq!(state(), saved);
        let answer: gtk::Label = named(&view, "calc-result");
        assert_eq!(answer.text(), display(2. * std::f64::consts::PI));
        assert!(
            !answer.layout().unwrap().is_ellipsized(),
            "Clipped result {:?}",
            answer.text()
        );
        let second = button(&view, "2nd");
        second.emit_clicked();
        settle();
        button(&view, "asin").grab_focus();
        settle();
        ui::capture_widget(&view, &format!("calculator-{label}{suffix}"));
        assert_eq!(
            (view.allocated_width(), view.allocated_height()),
            (recipe.width(), recipe.height())
        );
        for b in descendants(&view)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Button>().ok())
            .filter(|b| b.is_mapped() && b.style_context().has_class("calc-key"))
        {
            assert!(
                b.allocated_width() >= 24 && b.allocated_height() >= 24,
                "Small target {:?}",
                b.label()
            );
            if let Some(text) = b.child().and_downcast::<gtk::Label>() {
                assert!(
                    !text.layout().unwrap().is_ellipsized(),
                    "Clipped key {:?}",
                    b.label()
                );
            }
        }
    }
    // Simulate a small preview and the bottom taskbar. The layout can
    // shrink a large keypad without editing the user's saved recipe.
    // Use insets rather than a toplevel resize request the compositor
    // may ignore. This leaves the same 500 - 57 px of usable height.
    let spare = board.space().1 - (500 - 57);
    assert!(spare > 0);
    surface.set_insets(0, spare);
    let short = card();
    let equals = button(&short, "=");
    let (_, top) = equals.translate_coordinates(&board.layout, 0, 0).unwrap();
    assert_eq!(board.space().1, 443);
    assert!(top >= 0 && top + equals.allocated_height() <= board.space().1);
    assert_eq!(short.allocated_height(), board.space().1);
    assert_eq!(board.desktop.borrow().widgets[0].size().1, board.space().1);
    ui::capture_widget(&board.canvas, &format!("calculator-short{suffix}"));
    surface.set_insets(0, 0);
    assert_eq!(card().allocated_height(), recipe.height());
    let disk: Desktop = config::load("desktop");
    assert_eq!(disk.widgets[0].calculator, saved);
    assert!(!serde_json::to_string(&disk.widgets[0].recipe)
        .unwrap()
        .contains("history"));
    // Rebuilding the board must keep an unfinished calculation and an
    // intentional AC, without adding either to templates or the history.
    let input: gtk::Entry = named(&card(), "calc-input");
    input.set_text("789+123×");
    board.apply(None, recipe.clone());
    let rebuilt = card();
    let input: gtk::Entry = named(&rebuilt, "calc-input");
    assert_eq!(input.text(), "789+123×");
    assert!(!serde_json::to_string(&state()).unwrap().contains("789+123"));
    button(&rebuilt, "AC").emit_clicked();
    recipe.size = Size::Small;
    board.apply(Some(0), recipe);
    let rebuilt = card();
    let input: gtk::Entry = named(&rebuilt, "calc-input");
    assert!(input.text().is_empty());
    let display: gtk::Label = named(&rebuilt, "calc-result");
    assert_eq!(display.text(), "0");
    assert_eq!(state().answer, saved.answer);
    assert_eq!(
        board.desktop.borrow().widgets[1].calculator,
        State::default()
    );
    window.close();
}
