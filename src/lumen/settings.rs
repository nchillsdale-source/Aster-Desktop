//! Independent preferences for the searchable Lumen page. The shell and the
//! browser must never overwrite each other's bookmarks, geometry or tabs.
use super::*;
use serde::{Deserialize, Serialize};

pub(super) const KEY: &str = "lumen-tools";
const FOLDER_SIZES: &str = "Show Folder Sizes";
const SIZE_HELP: &str = "Show totals for local folders in Details and Tiles, including hidden files and subfolders. Turn this off to stop counting and clear cached totals.";

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default)]
pub(super) struct Options {
    pub split: bool,
    pub drive_space: bool,
    pub folder_sizes: bool,
    pub remember_views: bool,
    pub drag_select: bool,
    pub edit_images: bool,
    pub archives: bool,
    pub appimages: bool,
    pub tags: bool,
    pub saved_searches: bool,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            split: false,
            drive_space: true,
            folder_sizes: true,
            remember_views: true,
            drag_select: true,
            edit_images: true,
            archives: false,
            appimages: true,
            tags: true,
            saved_searches: true,
        }
    }
}

pub(super) fn options() -> Options {
    config::load(KEY)
}

#[derive(Clone, Copy)]
enum Setting {
    Split,
    DriveSpace,
    FolderSizes,
    RememberViews,
    DragSelect,
    EditImages,
    Archives,
    AppImages,
    Tags,
    SavedSearches,
}
impl Setting {
    fn value(self, options: &mut Options) -> &mut bool {
        match self {
            Self::Split => &mut options.split,
            Self::DriveSpace => &mut options.drive_space,
            Self::FolderSizes => &mut options.folder_sizes,
            Self::RememberViews => &mut options.remember_views,
            Self::DragSelect => &mut options.drag_select,
            Self::EditImages => &mut options.edit_images,
            Self::Archives => &mut options.archives,
            Self::AppImages => &mut options.appimages,
            Self::Tags => &mut options.tags,
            Self::SavedSearches => &mut options.saved_searches,
        }
    }
}

// The F10 menu and Settings share one write path. A file monitor may
// update either check while it is open, including during a failed save.
fn bind(
    toggle: &gtk::CheckButton,
    setting: Setting,
    saved: impl Fn(std::io::Result<bool>) + 'static,
) -> impl Fn(Options) + Clone + 'static {
    let syncing = Rc::new(Cell::new(false));
    let reflect = glib::clone!(@weak toggle, @strong syncing => move |mut prefs: Options| {
        syncing.set(true);
        toggle.set_active(*setting.value(&mut prefs));
        syncing.set(false);
    });
    toggle.connect_toggled(glib::clone!(@strong reflect => move |button| {
        if syncing.get() || !button.is_mapped() || !button.is_sensitive() {
            return;
        }
        let mut prefs = options();
        let active = button.is_active();
        *setting.value(&mut prefs) = active;
        let result = config::save(KEY, &prefs);
        if result.is_err() {
            reflect(options());
        }
        saved(result.map(|()| active));
    }));
    reflect
}

fn check(
    group: &gtk::Box,
    error: &gtk::Label,
    setting: Setting,
    id: &str,
    title: &'static str,
    help: &'static str,
) -> (gtk::CheckButton, impl Fn(Options) + Clone + 'static) {
    let toggle = gtk::CheckButton::with_label(tr(title));
    toggle.set_widget_name(&format!("settings-lumen-{id}"));
    toggle.style_context().add_class("pref-check");
    toggle.set_height_request(44);
    if let Some(child) = toggle.child().and_downcast::<gtk::Label>() {
        child.set_line_wrap(true);
        child.set_xalign(0.);
        child.set_line_wrap_mode(pango::WrapMode::WordChar);
    }
    if let Some(info) = toggle.accessible() {
        info.set_name(tr(title));
        info.set_description(tr(help));
    }
    let hint = ui::paragraph(tr(help), "pref-help");
    hint.set_margin_start(24);
    group.add(&toggle);
    group.add(&hint);
    let reflect = bind(
        &toggle,
        setting,
        glib::clone!(@weak error => move |result| {
            if result.is_ok() {
                error.hide();
            } else {
                error.set_text(tr("Could not save Lumen settings."));
                error.show();
            }
        }),
    );
    (toggle, reflect)
}

// All controls in a group read the same document. Keep one monitor while
// the group is mapped and apply a single snapshot to every toggle.
fn watch(group: &impl IsA<gtk::Widget>, checks: Vec<impl Fn(Options) + Clone + 'static>) {
    let reflect = move || {
        let prefs = options();
        for check in &checks {
            check(prefs);
        }
    };
    let observer = Rc::new(Cell::new(None));
    group.connect_map(glib::clone!(@strong observer=>move |_|{
        observer.set(thumbnail_settings::observe(KEY,reflect.clone()));
        reflect();
    }));
    group.connect_unmap(move |_| {
        if let Some(monitor) = observer.take() {
            monitor.cancel();
        }
    });
}

// Only fixed navigation requests can cross the application boundary. No
// filename, server address or write operation is accepted through this path.
const SHORTCUTS: [(&str, &str); 5] = [
    ("tools", "Open File Tools"),
    ("shelf", "File Shelf…"),
    ("tags", "Tagged Items…"),
    ("server", "Connect to Server…"),
    ("searches", "Saved Searches"),
];

pub(super) fn shortcut(name: &str) -> Option<String> {
    if matches!(name, "transfers" | "downloads") {
        return Some(format!("aster-lumen://open/{name}"));
    }
    SHORTCUTS
        .iter()
        .find(|(id, _)| *id == name)
        .map(|_| format!("aster-lumen://open/{name}"))
}
pub(super) fn launch(application: &gtk::Application, uri: &str) {
    for name in ["transfers", "downloads"] {
        if shortcut(name).as_deref() == Some(uri) {
            transfers::present(Some(application), name == "downloads");
            return;
        }
    }
    let Some((id, _)) = SHORTCUTS
        .iter()
        .find(|(id, _)| shortcut(id).as_deref() == Some(uri))
    else {
        return;
    };
    let browser = Browser::open(Some(application), glib::home_dir());
    let epoch = browser.navigation.get();
    // Give the header and its anchor a real allocation before positioning
    // the popover, including when an existing process handles the request.
    browser.view.root.add_tick_callback(
        glib::clone!(@weak browser => @default-return glib::ControlFlow::Break, move |_, _| {
            browser.open_tool_when_ready(epoch, id);
            glib::ControlFlow::Break
        }),
    );
}

impl Browser {
    pub(super) fn folder_size_menu(self: &Rc<Self>, menu: &gtk::Popover) -> gtk::CheckButton {
        let toggle = gtk::CheckButton::with_label(tr(FOLDER_SIZES));
        toggle.set_widget_name("lumen-show-folder-sizes");
        if let Some(info) = toggle.accessible() {
            info.set_name(tr(FOLDER_SIZES));
            info.set_description(tr(SIZE_HELP));
        }
        let reflect = bind(
            &toggle,
            Setting::FolderSizes,
            glib::clone!(@weak self as browser, @weak menu => move |result| {
                menu.popdown();
                if let Ok(active) = result {
                    browser.show_folder_sizes(active);
                } else {
                    browser.notice(tr("Could not save Lumen settings."));
                }
            }),
        );
        watch(&toggle, vec![reflect]);
        toggle
    }

    pub(super) fn connect_tool_settings(self: &Rc<Self>) {
        let apply = glib::clone!(@weak self as browser => move || {
            let prefs = options();
            browser.view.table.set_rubber_banding(prefs.drag_select);
            browser.show_drive_space(prefs.drive_space);
            browser.show_folder_sizes(prefs.folder_sizes);
            browser.show_tags(prefs.tags);
            if browser.show_searches.replace(prefs.saved_searches)!=prefs.saved_searches {
                browser.places();
            }
            if browser.remember_views.replace(prefs.remember_views) != prefs.remember_views {
                browser.restore_view();
            }
        });
        self.tools_watch
            .replace(thumbnail_settings::observe(KEY, apply.clone()));
        apply();
    }

    /// File Shelf and File Tools capture a destination or action sensitivity
    /// when opened. Wait for the folder, even if the first frame is ready.
    pub(super) fn open_tool_when_ready(self: &Rc<Self>, epoch: u64, id: &'static str) {
        if self.closed.get() || !self.is_current() || epoch != self.navigation.get() {
            return;
        }
        if matches!(id, "shelf" | "tools") && self.current.borrow().is_some() {
            self.pending_tool.set(Some((epoch, id)));
            return;
        }
        match id {
            "shelf" => self.run_tool(tools::Tool::Shelf),
            "tags" => self.run_tool(tools::Tool::Tagged),
            "server" => self.run_tool(tools::Tool::Server),
            "tools" => self.file_tools(),
            "searches" => self.saved_searches(),
            _ => {}
        }
    }
}

fn single_check(
    group: &gtk::Box,
    setting: Setting,
    id: &str,
    title: &'static str,
    help: &'static str,
) -> gtk::CheckButton {
    let error = ui::paragraph("", "warning");
    error.set_no_show_all(true);
    if let Some(info) = error.accessible() {
        info.set_role(gtk::atk::Role::Alert);
    }
    let (toggle, reflect) = check(group, &error, setting, id, title, help);
    watch(group, vec![reflect]);
    group.add(&error);
    toggle
}

pub(super) fn folder_sizes(group: &gtk::Box) -> gtk::CheckButton {
    single_check(
        group,
        Setting::FolderSizes,
        "folder-sizes",
        FOLDER_SIZES,
        SIZE_HELP,
    )
}

pub(super) fn view_memory(group: &gtk::Box) {
    single_check(
        group, Setting::RememberViews, "remember-views",
        "Remember Each Folder’s View",
        "Save layout, icon size and spacing for each folder. Turn this off to use one view everywhere without losing saved choices.",
    );
}

pub(crate) fn search_controls(group: &gtk::Box) -> gtk::Button {
    let warning = ui::paragraph("", "warning");
    warning.set_no_show_all(true);
    if let Some(a) = warning.accessible() {
        a.set_role(gtk::atk::Role::Alert);
    }
    let (_,reflect)=check(group,&warning,Setting::SavedSearches,"saved-searches",
        "Show Saved Searches in Lumen’s Places",
        "Hide the shortcut without removing any saved searches. You can still open them from Filters.");
    watch(group, vec![reflect]);
    let button = ui::button(tr("Manage Saved Searches"), "secondary");
    button.set_widget_name("file-search-saved");
    button.set_height_request(42);
    button.connect_clicked(glib::clone!(@weak warning=>move |b|{
        if !b.is_mapped() || !b.is_sensitive(){return;}
        if crate::launch_view("--lumen-tool",Path::new("searches")).is_err() {
            warning.set_text(tr("Could not open Lumen."));
            warning.show();
        }else{warning.hide();}
    }));
    group.add(&button);
    group.add(&warning);
    button
}

pub(super) fn panel() -> gtk::Box {
    let group = ui::preferences::group(tr("File Tools"));
    let error = ui::paragraph("", "warning");
    error.set_no_show_all(true);
    if let Some(info) = error.accessible() {
        info.set_role(gtk::atk::Role::Alert);
    }
    let transfers = ui::button(tr("Transfer Manager"), "secondary");
    transfers.set_widget_name("settings-lumen-open-transfers");
    transfers.set_height_request(44);
    if let Some(label) = transfers.child().and_downcast::<gtk::Label>() {
        label.set_line_wrap(true);
        label.set_line_wrap_mode(pango::WrapMode::WordChar);
    }
    let help = tr("Set speed limits, verification, history and browser downloads.");
    if let Some(info) = transfers.accessible() {
        info.set_description(help);
    }
    transfers.connect_clicked(glib::clone!(@weak error => move |_| {
        if crate::launch_view("--transfer-settings",Path::new("transfers")).is_err(){
            error.set_text(tr("Could not open transfer settings."));
            error.show();
        } else {
            error.hide();
        }
    }));
    group.add(&transfers);
    group.add(&ui::paragraph(help, "pref-help"));
    let mut checks = Vec::new();
    let mut add = |setting, id, title, help| {
        checks.push(check(&group, &error, setting, id, title, help).1);
    };
    add(
        Setting::Split,
        "split",
        "Start in Split View",
        "Open new windows with two folders. Press F3 to toggle split view and F6 to switch panes.",
    );
    add(
        Setting::DriveSpace,
        "drive-space",
        "Show Drive Space",
        "Show available and total space for mounted local drives under Devices.",
    );
    add(
        Setting::DragSelect,
        "drag-select",
        "Drag to Select Files",
        "Drag across empty space to select several files. Drag a selected item to move or copy the group.",
    );
    add(
        Setting::EditImages,
        "edit-images",
        "Enable Image Editing",
        "Edit and draw on PNG or JPEG images in the larger preview. Save the still image from a Motion Photo or Ultra HDR JPEG as a copy.",
    );
    add(Setting::Archives,"archives","Browse Archives on Open",
        "Open supported ZIP and TAR files in Lumen. Open With still lets you choose another application.");
    add(
        Setting::AppImages,
        "appimages",
        "Review AppImages on Open",
        "Ask before running an AppImage. Turn this off to use Open With instead. Run AppImage… always asks for confirmation.",
    );
    add(
        Setting::Tags,
        "tags",
        "Show Color Tags",
        "Show tag symbols beside file and folder names. Turning this off keeps your saved tags.",
    );
    watch(&group, checks);
    group.add(&ui::paragraph(tr("Press F8 in Lumen to browse archives, rename files in batches, compare checksums, find duplicates or explore disk usage. Collect items from different folders on the file shelf."),"pref-help"));
    let actions = gtk::Grid::new();
    actions.set_column_homogeneous(true);
    actions.set_column_spacing(8);
    actions.set_row_spacing(6);
    for (i, (id, text)) in SHORTCUTS.iter().copied().enumerate() {
        let button = ui::button(tr(text), "secondary");
        button.set_widget_name(&format!("settings-lumen-open-{id}"));
        button.set_height_request(42);
        if let Some(child) = button.child().and_downcast::<gtk::Label>() {
            child.set_line_wrap(true);
            child.set_line_wrap_mode(pango::WrapMode::WordChar);
        }
        button.connect_clicked(glib::clone!(@weak error=>move |_|{
            if crate::launch_view("--lumen-tool",Path::new(id)).is_err(){
                error.set_text(tr("Could not open Lumen."));
                error.show();
            }else{error.hide();}
        }));
        actions.attach(
            &button,
            (i % 2) as i32,
            (i / 2) as i32,
            if id == "searches" { 2 } else { 1 },
            1,
        );
    }
    group.add(&actions);
    group.add(&error);
    group
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn updating_does_not_change_default_handlers_or_layout() {
        let prefs: Options = serde_json::from_str("{}").unwrap();
        assert!(prefs.edit_images && prefs.drag_select && prefs.folder_sizes);
        assert!(!prefs.archives && !prefs.split && prefs.tags && prefs.appimages);
        let prefs: Options = serde_json::from_str(r#"{"split":true}"#).unwrap();
        assert!(
            prefs.split && prefs.tags && !prefs.archives && prefs.appimages && prefs.drive_space
        );
        let prefs: Options = serde_json::from_str(r#"{"drive_space":false}"#).unwrap();
        assert!(
            !prefs.drive_space
                && prefs.folder_sizes
                && prefs.tags
                && !prefs.split
                && prefs.appimages
        );
        let prefs: Options = serde_json::from_str(r#"{"folder_sizes":false}"#).unwrap();
        assert!(!prefs.folder_sizes && prefs.drive_space && prefs.drag_select);
        let prefs: Options = serde_json::from_str(r#"{"appimages":false}"#).unwrap();
        assert!(!prefs.appimages && prefs.tags && !prefs.split && !prefs.archives);
        for (id, _) in SHORTCUTS {
            assert!(shortcut(id).is_some());
        }
        for name in ["transfers", "downloads"] {
            assert_eq!(shortcut(name), Some(format!("aster-lumen://open/{name}")));
        }
        for invalid in [
            "transfers?path=/tmp",
            "downloads/other",
            "delete",
            "/shelf",
            "server/smb://example",
            "tools?path=.",
            "",
        ] {
            assert!(shortcut(invalid).is_none());
        }
    }
}
