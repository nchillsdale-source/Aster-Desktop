//! Exercise the central settings page with no drawer, no tabs and no PTY.
use super::*;

pub(super) fn control(page: &gtk::Widget, name: &str) -> gtk::Widget {
    fn find(parent: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
        if parent.widget_name() == name {
            return Some(parent.clone());
        }
        parent
            .downcast_ref::<gtk::Container>()?
            .children()
            .into_iter()
            .find_map(|child| find(&child, name))
    }
    find(page, name).unwrap_or_else(|| panic!("Missing {name}"))
}

fn scale(page: &gtk::Widget, name: &str) -> gtk::Scale {
    control(page, name).downcast().unwrap()
}

fn open_fonts(button: &gtk::MenuButton) -> (gtk::Popover, gtk::Entry, gtk::TreeView) {
    let popover = button.popover().unwrap();
    let search = control(popover.upcast_ref(), "terminal-font-search")
        .downcast::<gtk::Entry>()
        .unwrap();
    let list = control(popover.upcast_ref(), "terminal-font-list")
        .downcast::<gtk::TreeView>()
        .unwrap();
    wait_until(|| button.is_mapped() && button.allocated_width() > 1);
    button.clicked();
    wait_until(|| {
        popover.is_mapped() && search.allocated_height() > 1 && list.visible_range().is_some()
    });
    assert!(search.text().is_empty());
    assert!(list.selection().selected().is_some());
    (popover, search, list)
}

/// Exercise the same explicit selection in the drawer and Settings.
pub(super) fn choose_font(button: &gtk::MenuButton) -> String {
    let original = button.tooltip_text();
    let (popover, search, list) = open_fonts(button);
    let model = list.model().unwrap();
    let next = model
        .iter_nth_child(None, 1)
        .expect("one installed fixed-width font");
    let family = model.value(&next, 1).get::<String>().unwrap();
    search.set_text(&family);
    assert_eq!(
        button.tooltip_text(),
        original,
        "filtering is not a font change"
    );
    search.emit_activate();
    wait_until(|| !popover.is_mapped());
    assert_eq!(button.tooltip_text().as_deref(), Some(family.as_str()));
    family
}

fn cancel_fonts(popup: &gtk::Popover) {
    let button = control(popup.upcast_ref(), "terminal-font-family")
        .downcast::<gtk::MenuButton>()
        .unwrap();
    let original = button.tooltip_text();
    let (popover, search, list) = open_fonts(&button);
    let start = Instant::now();
    wait_until(|| start.elapsed() > Duration::from_millis(190));
    let (width, height) = (popover.allocated_width(), popover.allocated_height());
    assert!(
        (235..430).contains(&width) && (95..410).contains(&height),
        "{width}×{height}"
    );
    let (_, y) = search.translate_coordinates(&popover, 0, 0).unwrap();
    assert!(
        (0..48).contains(&y),
        "unexpected space above font search {y}"
    );
    assert!(search.is_focus());
    if std::env::var("ASTER_TEST_OUTPUT").as_deref() == Ok("/case/results") {
        let image = cairo::ImageSurface::create(cairo::Format::ARgb32, width, height).unwrap();
        popover.draw(&cairo::Context::new(&image).unwrap());
        let mut file = std::fs::File::create("/case/results/terminal-font-picker.png").unwrap();
        image.write_to_png(&mut file).unwrap();
    }
    search.set_text("no such font in aster");
    assert!(list.selection().selected().is_none());
    search.emit_activate();
    assert!(popover.is_mapped());
    let mut event = gdk::Event::new(gdk::EventType::KeyPress);
    event
        .downcast_mut::<gdk::EventKey>()
        .unwrap()
        .as_mut()
        .keyval = *key::Escape;
    assert!(search.emit_by_name::<bool>("key-press-event", &[&event]));
    wait_until(|| !popover.is_mapped());
    assert!(popup.is_mapped(), "dismiss only the font list");
    assert_eq!(button.tooltip_text(), original);
    assert!(button.is_focus());
}

#[test]
#[ignore = "Needs a private GTK display and disposable settings"]
fn compact_drawer_settings() {
    if !private_case("terminal::tests::preferences::compact_drawer_settings") {
        return;
    }
    config::save(
        "accessibility",
        &serde_json::json!({
            "size":"larger", "contrast":true, "reduce_motion":true
        }),
    )
    .unwrap();
    crate::accessibility::install(false);
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_decorated(false);
    window.set_resizable(false);
    window.set_default_size(700, 450);
    let host = gtk::Overlay::new();
    host.add(&gtk::Label::new(Some("Workspace")));
    let terminal = Terminal::new();
    host.add_overlay(&terminal.widget());
    window.add(&host);
    window.show_all();
    // A missing private project displays the real controls without a shell.
    terminal.switch_workspace(1, Some(&glib::home_dir().join("missing")));
    terminal.show();
    assert!(terminal.0.opening_since.get().is_none(), "Reduce Motion");
    let gear = terminal.test_gear();
    wait_until(|| gear.is_mapped() && gear.allocated_width() > 1);
    gear.emit_clicked();
    let popup = terminal.test_popover().unwrap();
    cancel_fonts(&popup);
    let attached = control(popup.upcast_ref(), "terminal-attached")
        .downcast::<gtk::CheckButton>()
        .unwrap();
    assert!(attached.is_active());
    assert!(attached.can_focus());
    attached.set_active(false);
    assert_eq!(terminal.0.notebook.tab_pos(), gtk::PositionType::Top);
    attached.set_active(true);
    assert_eq!(terminal.0.notebook.tab_pos(), gtk::PositionType::Bottom);
    let done = control(popup.upcast_ref(), "terminal-settings-done");
    wait_until(|| done.is_mapped() && done.allocated_height() > 1);
    done.grab_focus();
    let start = Instant::now();
    wait_until(|| start.elapsed() > Duration::from_millis(170));
    let (x, y) = done.translate_coordinates(&host, 0, 0).unwrap();
    eprintln!(
        "host {}×{}, popup {}×{}, Done at ({x},{y}) {}×{}",
        host.allocated_width(),
        host.allocated_height(),
        popup.allocated_width(),
        popup.allocated_height(),
        done.allocated_width(),
        done.allocated_height()
    );
    assert!(done.is_focus());
    assert!(
        x >= 0
            && y >= 0
            && x + done.allocated_width() <= host.allocated_width()
            && y + done.allocated_height() <= host.allocated_height(),
        "Done is clipped"
    );
    done.downcast::<gtk::Button>().unwrap().emit_clicked();
    assert!(terminal.test_popover().is_none());
    assert!(!terminal.has_running_sessions());
    window.hide();
}

/// The settings page starts from the gear's latest values. Check a live
/// edit and its reversal without disturbing the rest of the tab exercise.
pub(super) fn preview_live_tabs(terminal: &Terminal) {
    let page = terminal.preferences();
    let size = scale(&page, "terminal-font-size");
    let original = size.value();
    assert_eq!(original, 16.);
    assert_eq!(scale(&page, "terminal-opacity").value(), 35.);
    for points in [13., original] {
        size.set_value(points);
        let open = terminal.0.tabs.borrow();
        assert_eq!(open.len(), 2);
        for tab in open.iter() {
            assert_eq!(tab.shell.font().size(), points as i32 * pango::SCALE);
        }
    }
}

#[test]
#[ignore = "Needs a private GTK display and disposable settings"]
fn embedded_preferences() {
    if !private_case("terminal::tests::preferences::embedded_preferences") {
        return;
    }
    let window: gtk::Window = if std::env::var_os("ASTER_TERMINAL_TEST_NATIVE").is_some() {
        gtk::Window::new(gtk::WindowType::Toplevel)
    } else {
        gtk::OffscreenWindow::new().upcast()
    };
    window.set_default_size(520, 460);
    window.set_size_request(520, 460);
    let stack = gtk::Stack::new();
    stack.set_transition_type(gtk::StackTransitionType::None);
    let terminal = Terminal::new();
    let page = terminal.preferences();
    stack.add_named(&page, "terminal");
    stack.add_named(&gtk::Label::new(Some("Other section")), "other");
    window.add(&stack);
    window.show_all();
    wait_until(|| page.is_mapped());
    let appearance_file = config::directory().join("terminal-appearance.json");
    let layout_file = config::directory().join("terminal.json");
    let picker = control(&page, "terminal-font-family")
        .downcast::<gtk::MenuButton>()
        .unwrap();
    assert_eq!(picker.tooltip_text().as_deref(), Some("Monospace"));
    let selected = choose_font(&picker);
    scale(&page, "terminal-font-size").set_value(17.);
    scale(&page, "terminal-opacity").set_value(60.);
    let expected = Appearance {
        font_family: selected,
        font_size: 17,
        opacity: 60,
    };
    assert_eq!(*terminal.0.appearance.borrow(), expected);
    assert!(!appearance_file.exists() && !layout_file.exists());
    assert!(!terminal.is_visible());
    assert!(!terminal.has_running_sessions());

    // Switching sections commits only the changed group. Keeping the
    // original page alive also exercises later remapping of stale controls.
    stack.set_visible_child_name("other");
    wait_until(|| !page.is_mapped());
    assert_eq!(config::load::<Appearance>("terminal-appearance"), expected);
    assert!(!layout_file.exists());
    {
        let detached = terminal.preferences();
        scale(&detached, "terminal-width").set_value(72.);
        assert!(!layout_file.exists());
    }
    wait_until(|| layout_file.exists());
    assert_eq!(config::load::<Geometry>("terminal").width, 72);
    stack.set_visible_child_name("terminal");
    wait_until(|| page.is_mapped());
    assert_eq!(scale(&page, "terminal-width").value(), 72.);
    scale(&page, "terminal-height").set_value(61.);
    scale(&page, "terminal-horizontal").set_value(80.);
    scale(&page, "terminal-vertical").set_value(20.);
    let attached = control(&page, "terminal-attached")
        .downcast::<gtk::CheckButton>()
        .unwrap();
    assert!(!attached.is_active());
    attached.set_active(true);
    assert_eq!(scale(&page, "terminal-vertical").value(), 0.);
    assert_eq!(terminal.0.notebook.tab_pos(), gtk::PositionType::Bottom);
    attached.set_active(false);
    assert_eq!(scale(&page, "terminal-vertical").value(), 20.);
    assert_eq!(terminal.0.notebook.tab_pos(), gtk::PositionType::Top);
    window.hide();
    let layout = Geometry {
        width: 72,
        height: 61,
        horizontal: 80,
        vertical: 20,
    };
    assert_eq!(config::load::<Geometry>("terminal"), layout);
    assert_eq!(config::load::<Appearance>("terminal-appearance"), expected);

    // A reset after an earlier commit returns to the original opening
    // values. This must still replace the edited files on disk.
    window.show_all();
    wait_until(|| page.is_mapped());
    // A keyboard or drag commit in a second frame updates this mapped
    // page immediately without reselecting the Terminal section.
    terminal.0.toggle_attachment();
    assert!(attached.is_active());
    assert_eq!(scale(&page, "terminal-vertical").value(), 0.);
    terminal.0.toggle_attachment();
    assert!(!attached.is_active());
    assert_eq!(scale(&page, "terminal-vertical").value(), 20.);
    control(&page, "terminal-reset")
        .downcast::<gtk::Button>()
        .unwrap()
        .emit_clicked();
    assert_eq!(picker.tooltip_text().as_deref(), Some("Monospace"));
    stack.remove(&page);
    assert_eq!(config::load::<Geometry>("terminal"), Geometry::default());
    assert!(attached.is_active());
    assert_eq!(
        config::load::<Appearance>("terminal-appearance"),
        Appearance::default()
    );
    assert!(terminal.0.tabs.borrow().is_empty());
    assert!(terminal.0.popup.upgrade().is_none());
    assert_eq!(terminal.0.next_number.get(), 1);

    // Owner teardown can precede page destruction on application exit.
    scale(&page, "terminal-font-size").set_value(14.);
    let weak = Rc::downgrade(&terminal.0);
    drop(terminal);
    assert!(weak.upgrade().is_none());
    assert_eq!(
        config::load::<Appearance>("terminal-appearance").font_size,
        14
    );
    window.hide();
}
