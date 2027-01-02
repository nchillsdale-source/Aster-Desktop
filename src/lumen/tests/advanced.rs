//! Run against the private guest only. Never exercise project or home
//! searches on the developer's account.
use super::*;
use crate::file_search::filters::{Category, Period};
use batch::fixture::until;
use gdk::{keys::constants as key, ModifierType as M};
use gtk::ResponseType as Response;

fn dialog(id: &str) -> gtk::Dialog {
    let find = || {
        gtk::Window::list_toplevels()
            .into_iter()
            .find(|w| w.widget_name() == id && w.is_mapped())
            .and_downcast::<gtk::Dialog>()
    };
    until(|| find().is_some());
    pump(180);
    find().unwrap()
}

fn button(parent: &impl IsA<gtk::Widget>, id: &str) -> gtk::Button {
    named(parent, id)
        .unwrap_or_else(|| panic!("missing {id}"))
        .downcast()
        .unwrap()
}

fn entry(parent: &impl IsA<gtk::Widget>, id: &str) -> gtk::Entry {
    named(parent, id)
        .unwrap_or_else(|| panic!("missing {id}"))
        .downcast()
        .unwrap()
}

fn combo(parent: &impl IsA<gtk::Widget>, id: &str) -> gtk::ComboBoxText {
    named(parent, id)
        .unwrap_or_else(|| panic!("missing {id}"))
        .downcast()
        .unwrap()
}

#[test]
#[ignore = "requires the private Wayland compositor"]
fn lumen_advanced_search() {
    workflow(false);
}

#[test]
#[ignore = "requires the private Wayland compositor"]
fn lumen_advanced_scaled() {
    workflow(true);
}

fn workflow(scaled: bool) {
    let root = batch::fixture::init();
    let _shell = crate::lock_profile(&config::directory()).unwrap();
    if scaled {
        config::save("language", &serde_json::json!({"language":"spanish"})).unwrap();
        crate::locale::initialize();
        config::save(
            "accessibility",
            &serde_json::json!({"size":"larger","contrast":true,"reduce_motion":true}),
        )
        .unwrap();
        until(crate::accessibility::reduce_motion);
        config::save(
            "lumen",
            &Preferences {
                width: 750,
                height: 500,
                ..Default::default()
            },
        )
        .unwrap();
    }
    let project = root.path().join("Harbor");
    fs::create_dir_all(project.join("Reports")).unwrap();
    for (path, text) in [
        ("Reports/chart.PDF", "report"),
        ("Reports/chart.csv", "report"),
        ("Reports/chart-small.pdf", "x"),
        ("Reports/.chart.pdf", "report"),
        ("Reports/chart-2.pdf", "too much"),
        ("Reports/notes.pdf", "report"),
    ] {
        fs::write(project.join(path), text).unwrap();
    }
    let mut book = crate::workspaces::Registry::default();
    book.open(&project, "Harbor").unwrap();
    book.save(&crate::workspaces::Registry::default()).unwrap();
    let before = fs::read(config::directory().join("workspaces.json")).unwrap();
    let browser = batch::fixture::open(root.path());
    let view = &browser.view;
    assert!(browser.key(key::g, M::CONTROL_MASK));
    let edit = dialog("lumen-search-editor");
    if scaled {
        edit.resize(460, 414);
        pump(180);
    }
    assert!(entry(&edit, "search-filter-name").is_focus());
    let scope = combo(&edit, "search-filter-location");
    until(|| scope.model().unwrap().iter_n_children(None) >= 3);
    scope.set_active(Some(2));
    assert!(scope.active_text().unwrap().contains("Harbor"));
    assert!(named(&edit, "search-filter-recursive")
        .and_downcast::<gtk::CheckButton>()
        .unwrap()
        .is_active());
    entry(&edit, "search-filter-name").set_text("chart");
    combo(&edit, "search-filter-type").set_active(Some(Category::Pdf as u32));
    combo(&edit, "search-filter-modified").set_active(Some(Period::Seven as u32));
    entry(&edit, "search-filter-min").set_text("6");
    entry(&edit, "search-filter-max").set_text("6 B");
    let capture_dialog = |dialog: &gtk::Dialog, title: &str| {
        pump(170);
        capture_window(
            dialog.upcast_ref(),
            &format!("advanced-{title}{}", if scaled { "-es" } else { "" }),
        );
    };
    capture_dialog(&edit, "editor");
    for id in [
        "search-filter-name",
        "search-filter-max",
        "search-filter-reset",
        "search-filter-saved",
        "search-filter-save",
        "search-filter-apply",
    ] {
        let control = named(&edit, id).unwrap();
        let (x, y) = control.translate_coordinates(&edit, 0, 0).unwrap();
        assert!(
            x >= 0 && x + control.allocated_width() <= edit.allocated_width(),
            "{id} clipped on x"
        );
        if id.ends_with("save") || id.ends_with("apply") {
            assert!(
                y >= 0 && y + control.allocated_height() <= edit.allocated_height(),
                "{id} clipped on y"
            );
        }
    }
    button(&edit, "search-filter-save").clicked();
    let canceled = dialog("lumen-search-name");
    canceled.response(Response::Cancel);
    until(|| !canceled.is_mapped());
    assert!(button(&edit, "search-filter-save").is_focus());
    button(&edit, "search-filter-save").clicked();
    let save = dialog("lumen-search-name");
    let title = entry(&save, "search-saved-name");
    title.set_text("   ");
    title.emit_activate();
    let invalid = named(&save, "search-saved-warning")
        .and_downcast::<gtk::Label>()
        .unwrap();
    until(|| invalid.is_mapped());
    capture_dialog(&save, "invalid");
    let ok = save.widget_for_response(Response::Accept).unwrap();
    let (_, start) = invalid.translate_coordinates(&save, 0, 0).unwrap();
    let (_, bottom) = ok.translate_coordinates(&save, 0, 0).unwrap();
    assert!(
        start + invalid.allocated_height() <= bottom,
        "warning obscured by button"
    );
    title.set_text("Harbor reports");
    assert!(!invalid.is_mapped());
    capture_dialog(&save, "name");
    title.emit_activate();
    until(|| !browser.search_dialog.get());
    ready(&browser);
    assert_eq!(browser.folder(), project);
    assert_eq!(browser.listing.borrow().entries.len(), 1);
    assert_eq!(
        browser.listing.borrow().entries[0].path,
        project.join("Reports/chart.PDF")
    );
    assert!(view.filters.is_mapped() && view.below.is_active());
    assert!(view.filters.label().unwrap().contains("(5)"));
    capture(
        &browser,
        if scaled {
            "advanced-results-es"
        } else {
            "advanced-results"
        },
    );
    if scaled {
        browser.window.upgrade().unwrap().resize(560, 420);
        pump(150);
        browser.toggle_split();
        let right = browser.peer().unwrap();
        ready(&right);
        capture(&browser, "advanced-split-es");
        assert!(
            view.search.allocated_width() >= 180,
            "split search too narrow"
        );
        assert!(!view.below.label().unwrap().is_empty());
        assert!(view.filters.is_mapped());
        let (left, _) = view
            .filters
            .translate_coordinates(&view.root, 0, 0)
            .unwrap();
        assert!(left >= 0 && left + view.filters.allocated_width() <= view.root.allocated_width());
        browser.toggle_split();
        ready(&browser);
    }
    browser.step(false);
    ready(&browser);
    assert_eq!(browser.folder(), root.path());
    browser.step(true);
    ready(&browser);
    assert_eq!(browser.listing.borrow().entries.len(), 1);
    browser.end_search();
    ready(&browser);
    assert!(!view.search_row.is_visible());
    assert_eq!(
        browser.listing.borrow().entries[0].path,
        project.join("Reports")
    );
    browser.change(root.path().to_path_buf());
    ready(&browser);
    let path = config::directory().join("lumen-searches.json");
    let raw = fs::read_to_string(&path).unwrap();
    assert!(raw.contains("Seven") && !raw.contains("chart.PDF"));
    fs::write(project.join("Reports/chart-3.pdf"), "newpdf").unwrap();
    button(&view.root, "lumen-saved-searches").clicked();
    let manager = dialog("lumen-saved-list");
    capture_dialog(&manager, "list");
    button(&manager, "search-saved-rename-0").clicked();
    let rename = dialog("lumen-search-name");
    entry(&rename, "search-saved-name").set_text("Weekly charts");
    rename.response(Response::Accept);
    let alert = named(&rename, "search-saved-warning")
        .and_downcast::<gtk::Label>()
        .unwrap();
    until(|| !rename.is_mapped() || alert.is_mapped());
    assert!(!rename.is_mapped(), "rename still open. {}", alert.text());
    until(|| {
        button(&manager, "search-saved-open-0")
            .tooltip_text()
            .unwrap()
            .contains("Weekly charts")
    });
    button(&manager, "search-saved-open-0").clicked();
    until(|| !browser.search_dialog.get());
    ready(&browser);
    assert_eq!(browser.listing.borrow().entries.len(), 2);
    assert_eq!(
        before,
        fs::read(config::directory().join("workspaces.json")).unwrap()
    );
    assert_eq!(view.search.text(), "chart");
    assert!(view.below.is_active());
    view.filters.clicked();
    let edit = dialog("lumen-search-editor");
    assert_eq!(
        combo(&edit, "search-filter-modified").active(),
        Some(Period::Seven as u32)
    );
    assert_eq!(entry(&edit, "search-filter-min").text(), "6 B");
    edit.response(Response::Cancel);
    until(|| !browser.search_dialog.get());
    browser.change(root.path().to_owned());
    ready(&browser);
    let mut preferences = settings::options();
    preferences.saved_searches = false;
    config::save(settings::KEY, &preferences).unwrap();
    until(|| named(&view.root, "lumen-saved-searches").is_none());
    let previous = book.clone();
    book.archive(book.active().id).unwrap();
    book.save(&previous).unwrap();
    assert!(browser.key(key::g, M::CONTROL_MASK));
    let edit = dialog("lumen-search-editor");
    button(&edit, "search-filter-saved").clicked();
    let list = dialog("lumen-saved-list");
    button(&list, "search-saved-open-0").clicked();
    until(|| named(&list, "search-saved-warning").unwrap().is_visible());
    assert!(button(&list, "search-saved-open-0").is_focus());
    list.response(Response::Cancel);
    until(|| !list.is_mapped());
    assert!(button(&edit, "search-filter-saved").is_focus());
    edit.response(Response::Cancel);
    until(|| !browser.search_dialog.get());
    assert_eq!(browser.folder(), root.path());
    let mut restored = previous;
    restored.save(&book).unwrap();
    fs::rename(&project, root.path().join("Original")).unwrap();
    fs::create_dir(&project).unwrap();
    browser.saved_searches();
    let manager = dialog("lumen-saved-list");
    button(&manager, "search-saved-open-0").clicked();
    until(|| {
        manager.is_sensitive()
            && manager.is_mapped()
            && named(&manager, "search-saved-warning")
                .unwrap()
                .is_visible()
    });
    assert_eq!(browser.folder(), root.path());
    capture_dialog(&manager, "unavailable");
    assert!(button(&manager, "search-saved-open-0").is_focus());
    button(&manager, "search-saved-remove-0").clicked();
    let remove = dialog("lumen-search-remove");
    remove.response(Response::Reject);
    until(|| named(&manager, "search-saved-open-0").is_none());
    assert!(manager
        .widget_for_response(Response::Cancel)
        .unwrap()
        .is_focus());
    assert_eq!(fs::read_to_string(path).unwrap().trim(), "[]");
    assert!(root.path().join("Original/Reports/chart.PDF").exists());
    manager.response(Response::Cancel);
    until(|| !browser.search_dialog.get());
    browser.window.upgrade().unwrap().close();
    until(|| browser.closed.get());
}

#[test]
fn recursive_filters_walk_mismatching_directories_and_never_follow_links() {
    use crate::file_search::filters::Filters;
    use std::os::unix::fs::symlink;
    let fixture = tempfile::tempdir().unwrap();
    let folder = fixture.path().join("Visible");
    fs::create_dir_all(folder.join("Other/Nested")).unwrap();
    fs::create_dir_all(folder.join(".Hidden")).unwrap();
    for p in [
        "Visible/Other/Nested/Guide.PDF",
        "Visible/Other/.hidden.pdf",
        "Visible/.Hidden/private.pdf",
        "Visible/name.pdf.txt",
        "Visible/old.pdf",
        "outside.pdf",
    ] {
        fs::write(fixture.path().join(p), b"data").unwrap();
    }
    fs::File::options()
        .write(true)
        .open(folder.join("old.pdf"))
        .unwrap()
        .set_modified(std::time::UNIX_EPOCH)
        .unwrap();
    symlink(fixture.path(), folder.join("loop")).unwrap();
    symlink(fixture.path().join("outside.pdf"), folder.join("other.pdf")).unwrap();
    let mut plan = scan(&folder);
    let cancel = AtomicBool::new(false);
    plan.filters = Filters {
        category: Category::Pdf,
        modified: Period::Seven,
        min: Some(4),
        max: Some(4),
        ..Default::default()
    };
    assert!(plan.run(&cancel).unwrap().entries.is_empty());
    plan.recursive = true;
    let list = plan.run(&cancel).unwrap();
    assert_eq!(list.entries.len(), 1);
    assert_eq!(list.entries[0].path, folder.join("Other/Nested/Guide.PDF"));
    plan.hidden = true;
    assert_eq!(plan.run(&cancel).unwrap().entries.len(), 3);
    plan.query = "Guide".into();
    assert_eq!(plan.run(&cancel).unwrap().entries.len(), 1);
    cancel.store(true, Ordering::Relaxed);
    assert_eq!(
        plan.run(&cancel).unwrap_err().kind(),
        std::io::ErrorKind::Interrupted
    );
}
