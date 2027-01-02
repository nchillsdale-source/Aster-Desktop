//! Native, searchable preferences. A lightweight index comes first. Only
//! visiting a page creates its controls, starts observations or asks a
//! system service for data. The palette uses the very same catalog.
mod catalog;
mod effects;
mod mouse;
mod navigation;
mod startup;
pub(crate) mod startup_apps;
mod tools;
mod verify;
pub(super) mod windows;

use super::*;
use crate::locale::tr;
pub(super) use catalog::{keyword, ENTRIES};
use catalog::{Entry, Section::*};

pub(super) type Destination = Option<&'static Entry>;

pub(super) use crate::ui::preferences::form::explained_check as toggle;
const SEARCH_KEYS: &str = "↓ Browse results · Enter to open · Esc to clear";

pub(super) struct Browser {
    shell: Weak<Shell>,
    search: glib::WeakRef<gtk::SearchEntry>,
    back: gtk::Button,
    forward: gtk::Button,
    stack: gtk::Stack,
    results: gtk::Box,
    result_count: gtk::Label,
    result_hint: gtk::Label,
    result_list: gtk::Box,
    first_result: glib::WeakRef<gtk::Button>,
    saved_input: RefCell<Option<navigation::SavedInput>>,
    home: RefCell<Option<navigation::Index>>,
    sidebar: gtk::ScrolledWindow,
    navigation: gtk::Box,
    work: gtk::Box,
    detail: gtk::Box,
    presentation_cover: OnceCell<gtk::Box>,
    content: glib::WeakRef<gtk::Widget>,
    header: gtk::Box,
    title: gtk::Label,
    scope: gtk::Label,
    expanded: Cell<usize>,
    columns: Cell<usize>,
    compact: Cell<bool>,
    selected: Cell<Destination>,
    history: RefCell<navigation::History>,
    // Keep one unsaved permissions draft across navigation within this
    // window. Explicit Save is still the only path to committing it.
    workspace: OnceCell<gtk::Widget>,
    studio: OnceCell<gtk::Widget>,
}

impl Shell {
    /// Only publish public page names. The in-process MCP bridge does not
    /// need to construct controls or read any values to offer navigation.
    pub(crate) fn setting_destinations() -> impl Iterator<Item = (&'static str, &'static str)> {
        ENTRIES.iter().map(|entry| (entry.id, entry.label))
    }

    /// A direct link reuses a minimized Settings window. Recreating it
    /// would lose any permissions draft when coming from the palette.
    pub(crate) fn show_setting(self: &Rc<Self>, id: &'static str) {
        let target = ENTRIES.iter().find(|entry| entry.id == id);
        if self.has_popup()
            && self.active_page() == Some(Page::Settings)
            && self
                .settings_search
                .upgrade()
                .is_some_and(|s| s.is_mapped())
        {
            if let Some(browser) = self.settings_browser.borrow().upgrade() {
                browser.go(target);
                return;
            }
        }
        self.show_at(Page::Settings, target);
    }

    pub(super) fn settings_panel(self: &Rc<Self>, target: Destination) -> gtk::Widget {
        let title = ui::window::header(
            tr("Aster Settings"),
            "aster-settings",
            tr("Close Aster Settings"),
        );
        let back = ui::icon_button("go-previous-symbolic", tr("Back · Alt+Left"));
        let forward = ui::icon_button("go-next-symbolic", tr("Forward · Alt+Right"));
        let home = ui::icon_button("aster-home", tr("All Settings · Alt+Home"));
        for (button, id) in [(&back, "back"), (&forward, "forward"), (&home, "home")] {
            button.set_widget_name(&format!("settings-{id}"));
            title.add(button);
        }
        let search = gtk::SearchEntry::new();
        search.set_widget_name("settings-search");
        search.set_placeholder_text(Some(tr("Search settings")));
        search.set_tooltip_text(Some(tr("Search settings · Ctrl+F")));
        search.set_width_chars(12);
        search.set_max_length(96);
        if let Some(a) = search.accessible() {
            a.set_name(tr("Search settings"));
            a.set_description(tr(SEARCH_KEYS));
        }
        search.style_context().add_class("settings-find");
        search.style_context().add_class("aster-search");
        self.settings_search.set(Some(&search));
        title.pack_start(&search, true, true, 0);

        let window = navigation::body();
        window.set_widget_name("aster-settings");
        let stack = gtk::Stack::new();
        stack.set_homogeneous(false);
        window.pack_start(&stack, true, true, 0);
        let main = ui::hbox(18);
        stack.add_named(&main, "page");
        let navigation = ui::vbox(3);
        navigation.style_context().add_class("settings-nav");
        let sidebar = ui::scroll(&navigation);
        // The sidebar must not raise the toplevel's minimum width. The
        // compositor needs to be able to restore a compact width *before*
        // the next allocation tells us to hide the sidebar. Let the viewport
        // advertise the preferred width of the links without requiring it.
        sidebar.set_policy(gtk::PolicyType::External, gtk::PolicyType::Automatic);
        sidebar.set_propagate_natural_width(true);
        sidebar.set_max_content_width(crate::accessibility::sidebar_width());
        sidebar.set_no_show_all(true);
        main.add(&sidebar);
        let work = ui::vbox(12);
        main.pack_start(&work, true, true, 0);
        let header = ui::hbox(9);
        header.set_no_show_all(true);
        header.style_context().add_class("settings-heading");
        let heading = ui::paragraph("", "settings-title");
        heading.set_lines(2);
        heading.set_ellipsize(pango::EllipsizeMode::End);
        if let Some(info) = heading.accessible() {
            info.set_role(gtk::atk::Role::Heading);
        }
        header.pack_start(&heading, true, true, 0);
        let scope = ui::paragraph("", "settings-scope");
        scope.set_xalign(1.);
        scope.set_justify(gtk::Justification::Right);
        header.add(&scope);
        work.add(&header);
        let detail = ui::vbox(0);
        detail.style_context().add_class("settings-detail");
        work.pack_start(&detail, true, true, 0);
        let results = ui::vbox(9);
        stack.add_named(&results, "results");
        let browser = Rc::new(Browser {
            shell: Rc::downgrade(self),
            search: search.downgrade(),
            sidebar,
            navigation,
            stack,
            results,
            result_count: ui::paragraph("", "settings-title"),
            result_hint: ui::paragraph("", "pref-help"),
            result_list: ui::vbox(0),
            first_result: glib::WeakRef::new(),
            saved_input: RefCell::default(),
            home: RefCell::default(),
            work,
            detail,
            presentation_cover: OnceCell::new(),
            content: glib::WeakRef::new(),
            header,
            title: heading,
            scope,
            back,
            forward,
            expanded: Cell::new(0),
            // Add columns and the sidebar only once we know they fit.
            columns: Cell::new(1),
            compact: Cell::new(true),
            selected: Cell::new(None),
            history: RefCell::default(),
            workspace: OnceCell::new(),
            studio: OnceCell::new(),
        });
        self.settings_browser.replace(Rc::downgrade(&browser));
        browser.bind(&home, &window, &search);
        if target.is_some() {
            // Record Home in history without constructing all its buttons.
            browser.go(target);
        } else {
            browser.display(None);
        }
        // The search entry is the sole owner. All child-button callbacks
        // hold weak references so closing Settings drops the whole view.
        search.connect_changed(move |entry| browser.filter(&entry.text()));
        let frame = ui::window::wrap(&title, &window);
        frame.style_context().add_class("aster-settings");
        frame.upcast()
    }
}

fn clear(container: &gtk::Box) {
    for widget in container.children() {
        container.remove(&widget);
    }
}

impl Browser {
    // The Settings header and search stay usable while an editor's values
    // are hidden. Never open a sensitive page solely to cover it. A page
    // already in use keeps its controls and unsaved edits across the toggle.
    fn cover_private_settings(&self, shell: &Rc<Shell>) -> bool {
        let covered = shell.presenting()
            && self
                .selected
                .get()
                .is_some_and(|item| item.private_when_presenting());
        self.detail.set_no_show_all(covered);
        self.detail.set_visible(!covered);
        if covered {
            let cover = self.presentation_cover.get_or_init(|| {
                let cover = shell.presentation_guard();
                self.work.pack_start(&cover, true, true, 0);
                cover.show_all();
                cover.set_no_show_all(true);
                cover
            });
            cover.show();
        } else if let Some(cover) = self.presentation_cover.get() {
            cover.hide();
        }
        covered
    }

    pub(in crate::shell) fn presentation_changed(self: &Rc<Self>) {
        let Some(shell) = self.shell.upgrade() else {
            return;
        };
        let Some(item) = self
            .selected
            .get()
            .filter(|item| item.private_when_presenting())
        else {
            return;
        };
        // Display Profiles closes its editor and reverts any trial on
        // unmap, keeping only the typed name. Cancelling first loses it.
        // The timeline's inline Back button also handles Escape. Keep its
        // unscheduled selection when the whole page is briefly covered.
        if !matches!(item.section, DisplayProfiles | TimeMachine) {
            if let Some(picker) = ui::picker::actions(&self.detail) {
                picker.activate_action("cancel", None);
            }
        }
        let focused = self.detail.focus_child().is_some()
            || self
                .presentation_cover
                .get()
                .is_some_and(|cover| cover.focus_child().is_some());
        if !self.cover_private_settings(&shell) && self.content.upgrade().is_none() {
            self.display(Some(item));
        }
        if focused {
            if let Some(search) = self.search.upgrade().filter(|w| w.is_mapped()) {
                search.grab_focus_without_selecting();
            }
        }
    }

    fn display(self: &Rc<Self>, target: Destination) {
        let Some(shell) = self.shell.upgrade() else {
            return;
        };
        if let Some(picker) = ui::picker::actions(&self.detail) {
            picker.activate_action("cancel", None);
        }
        if self
            .selected
            .replace(target)
            .is_some_and(|e| e.section == Panel)
        {
            shell.taskbar().flush();
        }
        self.home.take();
        self.content.set(None);
        clear(&self.detail);
        clear(&self.navigation);
        self.sidebar
            .set_visible(target.is_some() && !self.compact.get());
        self.header.set_visible(target.is_some());
        let covered = self.cover_private_settings(&shell);
        let Some(item) = target else {
            self.index();
            self.navigation_state();
            return;
        };
        self.detail
            .set_widget_name(&format!("settings-page-{}", item.id));
        self.title.set_text(tr(item.label));
        self.title.set_tooltip_text(Some(tr(item.label)));
        self.expanded.set(item.group);
        self.navigation_state();
        self.sections();
        if covered {
            return;
        }
        let content = match item.section {
            Panel => shell.taskbar().preferences(None),
            Start => shell.launcher.preferences(None),
            ThemeStudio => self
                .studio
                .get_or_init(|| crate::appearance::panel(&shell))
                .clone(),
            Wallpaper => shell.board.wallpaper_preferences(),
            LockScreen => shell.lock_screen_preferences(),
            Graphics => shell.board.graphics_preferences(),
            Widgets => shell.board.widget_preferences(),
            Accessibility => crate::accessibility::panel(&shell.board, shell.taskbar()),
            Language => crate::locale::panel(),
            DefaultApps => crate::default_apps::panel(),
            StartupApps => startup_apps::page(&shell),
            StartupInsights => startup_apps::insights::page(&shell),
            FileSearch => shell.file_search.panel(),
            Lumen => crate::lumen::thumbnail_settings::panel(),
            Transfers => crate::lumen::transfers::panel(),
            Canvas => shell.canvas_preferences(),
            Terminal => shell.terminal.preferences().upcast(),
            Mouse => mouse::panel(),
            Keyboard => shell.keyboard_menu(false),
            Clipboard => clipboard(&shell),
            ProjectApps => shell.project_apps(),
            Support => crate::support::preferences(
                glib::clone!(@weak shell => move |mode| shell.show(Page::Support(mode))),
            ),
            System => crate::tray::system::monitor(&shell, None),
            Presentation => shell.presentation_panel(),
            Gaming => shell.gaming_panel(),
            Displays => crate::displays::panel(
                shell.nested,
                glib::clone!(@weak shell => move || shell.show_setting("display-profiles")),
            ),
            DisplayProfiles => crate::displays::profiles_panel(
                shell.nested,
                glib::clone!(@weak shell => move || shell.show_setting("displays")),
            ),
            Portals => crate::portals::panel(
                glib::clone!(@weak shell => move |mode| shell.open_capture(mode)),
            ),
            Session => shell.lock_preferences(),
            TimeMachine => shell.timeline_panel(),
            Backups => crate::backups::panel(),
            Layouts => crate::layouts::panel(shell.nested).upcast(),
            Network => crate::devices::network(),
            Bluetooth => crate::devices::bluetooth(),
            AudioProfiles => shell.audio_profiles.panel(),
            Audio => crate::devices::audio(),
            Power => crate::devices::power(),
            Workspace => self
                .workspace
                .get_or_init(|| shell.workspace_preferences())
                .clone(),
            Mcp => shell.bridge.preferences(),
            Windows => windows::panel(&shell),
            SnapZones => windows::zones::panel(&shell),
            WindowTools => windows::organize::panel(&shell),
            Effects => effects::panel(&shell),
            Compatibility => startup::compatibility(shell.nested),
            Updates => startup::updates(),
            Activity => shell.agents.activity_settings(&shell.project()),
            AiTools => tools::ai(&shell),
            Help => tools::help(&shell),
        };
        self.content.set(Some(&content));
        // These pages already scroll their dynamic bodies and keep their
        // action rows fixed. The others must also fit a 760 × 560 desktop.
        if matches!(
            item.section,
            Workspace
                | Mcp
                | Keyboard
                | Presentation
                | Displays
                | DisplayProfiles
                | System
                | Support
                | StartupApps
                | StartupInsights
                | ThemeStudio
        ) {
            self.detail.pack_start(&content, true, true, 0);
        } else {
            // Reserve breathing room *inside* the viewport, where it
            // protects right-aligned values and actions. The scrollbar
            // itself stays near the frame edge, even when pages change.
            content.set_margin_end(content.margin_end().max(10));
            let fit = ui::scroll(&content);
            fit.set_policy(gtk::PolicyType::Automatic, gtk::PolicyType::Automatic);
            self.detail.pack_start(&fit, true, true, 0);
        }
        self.detail.show_all();
    }
}

fn clipboard(shell: &Rc<Shell>) -> gtk::Widget {
    let page = ui::vbox(12);
    page.add(&shell.tray.clipboard_preferences());
    let tools = ui::preferences::group(tr("Manage Items"));
    // Reuse the live tray review, even if its icon has been hidden. A
    // Settings search or opening this page must never authorize a purge.
    for (label, hint, icon, action, name, target) in [
        (
            "Clipboard History",
            "Review, paste or clear recent copies.",
            "aster-clipboard",
            "Open",
            "Open Clipboard History",
            Page::Clipboard,
        ),
        (
            "Recycle Bin",
            "Restore items or review the count before emptying the bin on your home drive.",
            "aster-bin",
            "Manage Bin",
            "Manage Recycle Bin",
            Page::Trash,
        ),
    ] {
        let row = ui::hbox(12);
        row.add(&ui::icon(icon, 20));
        let text = ui::vbox(4);
        text.add(&ui::label(tr(label), "pref-title"));
        text.add(&ui::paragraph(tr(hint), "pref-help"));
        row.pack_start(&text, true, true, 0);
        let button = ui::button(tr(action), "secondary");
        button.set_valign(gtk::Align::Center);
        button.set_tooltip_text(Some(tr(label)));
        ui::accessible_name(&button, tr(name));
        button.connect_clicked(glib::clone!(@weak shell => move |b| {
            if b.is_mapped() {
                shell.show(target);
            }
        }));
        row.add(&button);
        tools.add(&row);
    }
    page.add(&tools);
    page.upcast()
}
