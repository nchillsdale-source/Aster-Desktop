use super::super::tests::{find, wait};
use super::*;

#[test]
#[ignore = "scripts/test-wayland performance_check"]
fn performance_check() {
    exercise(false);
}

#[test]
#[ignore = "scripts/test-wayland performance_check_spanish"]
fn performance_check_spanish() {
    exercise(true);
}

fn exercise(spanish: bool) {
    assert_eq!(std::env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    assert_eq!(
        std::env::var("ASTER_TEST_OUTPUT").as_deref(),
        Ok("/case/results")
    );
    if spanish {
        std::env::set_var("XDG_CONFIG_HOME", "/case/fixture/diagnostics-es");
        crate::config::save("language", &serde_json::json!({"language":"spanish"})).unwrap();
        crate::config::save(
            "accessibility",
            &serde_json::json!({"size":"larger", "contrast":true}),
        )
        .unwrap();
        crate::locale::initialize();
        assert_eq!(tr("Start check"), "Iniciar prueba");
    }
    gtk::init().unwrap();
    crate::install_styles();
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_decorated(false);
    window.set_default_size(420, if spanish { 350 } else { 630 });
    let page = panel(None);
    let button =
        |view: &gtk::Widget, id: &str| find(view, id).unwrap().downcast::<gtk::Button>().unwrap();
    let run = button(&page, "diagnostics-run");
    let clear = button(&page, "diagnostics-clear");
    window.add(&page);
    window.show_all();
    wait(|| run.is_mapped() && run.allocated_width() > 20);
    assert!(!clear.is_visible());
    run.emit_clicked();
    assert_eq!(run.label().as_deref(), Some(tr("Cancel")));
    run.emit_clicked();
    wait(|| run.label().as_deref() == Some(tr("Start check")));
    assert!(!clear.is_visible());
    // A different monitor surface can pick up an ongoing check and its
    // finished report even if the initiating popup has been destroyed.
    run.emit_clicked();
    window.remove(&page);
    drop(page);
    let other = panel(None);
    window.add(&other);
    window.show_all();
    let clear = button(&other, "diagnostics-clear");
    let run = button(&other, "diagnostics-run");
    wait(|| run.is_mapped());
    assert_eq!(run.label().as_deref(), Some(tr("Cancel")));
    wait(|| clear.is_mapped() && clear.allocated_width() > 20);
    assert_eq!(run.label().as_deref(), Some(tr("Run again")));
    let scroll = other.downcast_ref::<gtk::ScrolledWindow>().unwrap();
    assert!(scroll.hadjustment().upper() <= scroll.hadjustment().page_size() + 1.);
    assert!(window.allocated_width() <= 420);
    ui::capture_widget(
        &window,
        if spanish {
            "diagnostics-es"
        } else {
            "diagnostics"
        },
    );
    clear.emit_clicked();
    assert!(!clear.is_visible());
    assert_eq!(run.label().as_deref(), Some(tr("Start check")));
    assert!(run.is_focus());
    window.close();
}
