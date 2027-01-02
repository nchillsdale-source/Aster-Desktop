//! One GTK application serves both the Plasma preview and the nested shell.
//! Commands sent to an existing instance reuse its widgets and terminal tabs.
mod accessibility;
mod agents;
mod appearance;
mod assistant;
mod backups;
mod calendar;
mod clients;
mod clip_editor;
mod config;
mod default_apps;
mod devices;
mod displays;
mod downloads;
mod effects;
mod file_search;
mod guidance;
mod indicators;
mod landscape;
mod launcher;
mod layouts;
mod locale;
mod lumen;
mod mcp;
mod nested;
mod panel;
mod portals;
mod session;
mod shell;
mod shortcuts;
mod support;
mod svg;
mod tasks;
mod terminal;
mod text;
mod tray;
mod ui;
mod widgets;
mod windows;
mod workspaces;

use gtk::prelude::*;
use shell::{Page, Shell};
use std::{cell::RefCell, rc::Rc};

const SHELL_ID: &str = "io.asterdesktop.Shell";

const STYLE: &str = concat!(
    include_str!("../assets/base.css"),
    "\n",
    include_str!("../assets/backups.css"),
    "\n",
    include_str!("../assets/calendar.css"),
    "\n",
    include_str!("../assets/devices.css"),
    "\n",
    include_str!("../assets/displays.css"),
    "\n",
    include_str!("../assets/indicators.css"),
    "\n",
    include_str!("../assets/shell.css"),
    "\n",
    include_str!("../assets/settings.css"),
    "\n",
    include_str!("../assets/panel.css"),
    "\n",
    include_str!("../assets/theme-studio.css"),
    "\n",
    include_str!("../assets/tasks.css"),
    "\n",
    include_str!("../assets/widgets.css"),
    "\n",
    include_str!("../assets/calculator.css"),
    "\n",
    include_str!("../assets/terminal.css"),
    "\n",
    include_str!("../assets/layouts.css"),
    "\n",
    include_str!("../assets/launcher.css"),
    "\n",
    include_str!("../assets/tray.css"),
    "\n",
    include_str!("../assets/assistant.css"),
    "\n",
    include_str!("../assets/workspaces.css"),
    "\n",
    include_str!("../assets/picker.css"),
    "\n",
    include_str!("../assets/agents.css"),
    "\n",
    include_str!("../assets/system.css"),
    "\n",
    include_str!("../assets/history.css"),
    "\n",
    include_str!("../assets/gaming.css"),
    "\n",
    include_str!("../assets/task-manager.css"),
    "\n",
    include_str!("../assets/notifications.css"),
    "\n",
    include_str!("../assets/overview.css"),
    "\n",
    include_str!("../assets/canvas.css"),
    "\n",
    include_str!("../assets/carousel.css"),
    "\n",
    include_str!("../assets/transfers.css"),
    "\n",
    include_str!("../assets/downloads.css"),
    "\n",
    include_str!("../assets/portals.css"),
    "\n",
    include_str!("../assets/capture.css"),
    include_str!("../assets/clip-editor.css"),
    include_str!("../assets/support.css"),
    "\n",
    include_str!("../assets/lumen-preview.css"),
    "\n",
    include_str!("../assets/palette.css"),
    "\n",
    include_str!("../assets/window.css")
);

fn install_styles() {
    accessibility::install(false);
}

/// Lumen and the shell are two entry points of this same Linux executable.
/// A running desktop can outlive an atomic package update. Reopening the
/// path returned by current_exe() can then fail or launch a different copy.
/// The kernel reference stays attached to this exact image until exec.
pub(crate) fn launch_view(
    mode: &'static str,
    folder: &std::path::Path,
) -> Result<gio::Subprocess, glib::Error> {
    gio::Subprocess::newv(
        &["/proc/self/exe".as_ref(), mode.as_ref(), folder.as_os_str()],
        gio::SubprocessFlags::NONE,
    )
}

fn create_shell(app: &gtk::Application) -> Rc<Shell> {
    lumen::keep_folder_cache(app);
    lumen::file_manager::install(app);
    install_styles();
    let window: gtk::Window = gtk::ApplicationWindow::new(app).upcast();
    window.set_title("Aster Desktop");
    ui::window::native_size(&window, (1280, 800), (760, 560));
    let nested = std::env::var_os("ASTER_NESTED").is_some();
    if !nested {
        ui::window::preview_titlebar(&window);
    }
    let shell = Shell::build(&window, nested);
    shell.watch_transfers(app);
    displays::watch_resume(&window);
    session::power::lock_hint::watch(&window, &shell);
    shell.check_idle_watcher();
    window.show_all();
    shell
}

#[derive(Debug)]
struct ProfileLock(std::fs::File);

impl std::os::fd::AsRawFd for ProfileLock {
    fn as_raw_fd(&self) -> std::os::fd::RawFd {
        self.0.as_raw_fd()
    }
}

impl Drop for ProfileLock {
    fn drop(&mut self) {
        // A child between fork and exec can briefly share the open file
        // description. End our lock now, even if that child is still alive.
        let _ = self.0.unlock();
    }
}

/// GTK forwards repeat invocations on the same session bus, but independent
/// COSMIC sessions each have a private bus. Two shells sharing a profile
/// could otherwise assign the same workspace ID to different projects or
/// restore permissions that the other shell has just revoked.
///
/// Lock the existing directory inode, never a JSON file replaced by rename.
/// A crash releases the lock automatically. Opening the directory with
/// close-on-exec also keeps launched applications from prolonging its life.
fn lock_profile(path: &std::path::Path) -> std::io::Result<ProfileLock> {
    let profile = config::open_directory(path, true)?;
    profile.try_lock()?;
    Ok(ProfileLock(profile))
}

#[test]
fn profile_lock_is_exclusive_per_directory_and_released_on_drop() {
    let tmp = tempfile::tempdir().unwrap();
    let profile = tmp.path().join("aster-desktop");
    let lock = lock_profile(&profile).unwrap();
    let _nested = lock_profile(&profile.join("nested/aster-desktop")).unwrap();
    assert_eq!(
        lock_profile(&profile).unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
    // Model a child between fork and exec without racing a real process.
    let inherited = lock.0.try_clone().unwrap();
    drop(lock);
    let next = lock_profile(&profile).unwrap();
    drop(inherited);
    assert_eq!(
        lock_profile(&profile).unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
    drop(next);
    lock_profile(&profile).unwrap();
}

fn main() -> glib::ExitCode {
    let arg = std::env::args().nth(1).unwrap_or_default();
    if arg == "--lumen-browser-host" {
        // Native messaging uses only stdio and the current session bus. Never
        // start a desktop or initialize GTK on behalf of a browser extension.
        return downloads::host();
    }
    if arg == "--idle-seconds" {
        println!("{}", session::idle_minutes() * 60);
        return glib::ExitCode::SUCCESS;
    }
    // The supervisor asks before loading GTK or opening a display. Only
    // these fixed tokens can influence its choice of session options.
    if arg == "--consume-startup" && std::env::args_os().len() == 2 {
        println!("{}", session::startup_mode());
        return glib::ExitCode::SUCCESS;
    }
    if arg == "--stale-display" && std::env::args_os().len() == 3 {
        let path = std::env::args_os().nth(2).unwrap();
        return if session::stale_display(std::path::Path::new(&path)) {
            glib::ExitCode::SUCCESS
        } else {
            glib::ExitCode::FAILURE
        };
    }
    if arg == "--check-xwayland" && std::env::args_os().len() == 2 {
        return if session::xwayland_live() {
            glib::ExitCode::SUCCESS
        } else {
            glib::ExitCode::FAILURE
        };
    }
    if arg == "--check-login" {
        return if session::standalone() {
            glib::ExitCode::SUCCESS
        } else {
            glib::ExitCode::FAILURE
        };
    }
    if arg == "--display-preview" && std::env::args_os().len() == 2 {
        // The short-lived helper validates its inherited socket before
        // connecting. It owns display rollback even if the GUI goes away.
        return crate::displays::preview_worker();
    }
    if matches!(arg.as_str(), "--files" | "--lumen-tool" | "--lumen-request") {
        return lumen::run(&arg);
    }
    if arg == "--mcp" {
        // Do not initialize GTK, connect to Wayland or start a desktop
        // simply because a local AI client is discovering the MCP tools.
        return match std::env::args().skip(2).collect::<Vec<_>>().as_slice() {
            [] => mcp::stdio(false),
            [flag] if flag == "--nested" => mcp::stdio(true),
            _ => {
                eprintln!("Usage: aster-mcp [--nested]");
                glib::ExitCode::FAILURE
            }
        };
    }
    let action = match arg.as_str() {
        "" => "desktop",
        "--terminal"
        | "--overview"
        | "--canvas"
        | "--transfers"
        | "--transfer-settings"
        | "--downloads"
        | "--palette"
        | "--launcher"
        | "--widgets"
        | "--assistant"
        | "--taskbar"
        | "--settings"
        | "--fullscreen"
        | "--agents"
        | "--workspaces"
        | "--project"
        | "--local-mcp"
        | "--guide"
        | "--setup"
        | "--troubleshoot"
        | "--model-monitor"
        | "--handoff" => &arg[2..],
        "--version" | "-V" => {
            println!("Aster Desktop {}", env!("CARGO_PKG_VERSION"));
            return glib::ExitCode::SUCCESS;
        }
        _ => {
            // scripts/package-session checks this stable literal without
            // executing a candidate binary. Comparing individual argument
            // strings is unreliable after rustc inlines short comparisons.
            const HELP: &str = concat!(
                "Aster Desktop ", env!("CARGO_PKG_VERSION"), " · Wayland session interface 1\n",
                "Usage: aster-desktop [--files [FOLDER] | --launcher | --overview | --canvas | --transfers | --transfer-settings | --downloads | --palette | --terminal | --widgets | --assistant | --settings | --taskbar | --fullscreen | --workspaces | --project PATH | --agents | --local-mcp | --guide | --setup | --troubleshoot | --model-monitor | --handoff | --version]"
            );
            eprintln!("{HELP}");
            return if arg == "--help" || arg == "-h" {
                glib::ExitCode::SUCCESS
            } else {
                glib::ExitCode::FAILURE
            };
        }
    };
    // GTK's Wayland app ID must match the installed desktop entry, both
    // for the preview window and for task-switcher icon resolution.
    let mut arguments = vec![SHELL_ID.to_owned(), action.to_string()];
    if action == "project" {
        let Some(folder) = std::env::args_os().nth(2).filter(|p| !p.is_empty()) else {
            eprintln!("Usage: ./run --project PATH");
            return glib::ExitCode::FAILURE;
        };
        // Resolve on the calling side, since a second invocation may run
        // from a different working directory than the existing instance.
        match crate::workspaces::folder(std::path::Path::new(&folder)) {
            Ok(folder) => arguments.push(folder.display().to_string()),
            Err(e) => {
                eprintln!("{e}");
                return glib::ExitCode::FAILURE;
            }
        }
    }
    // Capture optional credentials while still single-threaded. In
    // particular, a terminal or launcher created by this desktop should
    // never acquire an external provider key just by inheriting our env.
    clients::take_session_keys();
    glib::set_application_name("Aster Desktop");
    let app = gtk::Application::new(Some(SHELL_ID), gio::ApplicationFlags::HANDLES_COMMAND_LINE);
    let desktop: Rc<RefCell<Option<Rc<Shell>>>> = Rc::new(RefCell::new(None));
    // A private COSMIC session dispatches fixed actions on its private
    // bus. No executable path, text from a user or display name needs to be
    // interpolated into compositor shortcut commands.
    if std::env::var_os("ASTER_NESTED").is_some() {
        for name in [
            "launcher",
            "super-a",
            "palette",
            "gaming-mode",
            "performance-overlay",
            "overview",
            "canvas",
            "transfers",
            "window-next",
            "window-previous",
            "window-tools",
            "snap-zones",
            "window-pin",
            "tab-next",
            "tab-previous",
            "desktop-undo",
            "zone-next",
            "zone-1",
            "zone-2",
            "zone-3",
            "zone-4",
            "zone-5",
            "zone-6",
            "zone-7",
            "zone-8",
            "zone-9",
            "screenshot",
            "stop-capture",
            "session-menu",
            "files",
            "status",
            "terminal",
            "workspaces",
            "agents",
            "settings",
            "local-mcp",
            "audio-profiles",
            "display-profiles",
            "presentation-mode",
            "time-machine",
            "report-bug",
            "troubleshoot",
            "previous",
            "next",
        ] {
            let signal = gio::SimpleAction::new(name, None);
            let owner = desktop.clone();
            signal.connect_activate(move |_, _| {
                if let Some(shell) = owner.borrow().as_ref() {
                    match name {
                        "launcher" => shell.toggle(Page::Quick),
                        "super-a" => shell.toggle_super_a(),
                        "palette" => shell.toggle(Page::Palette),
                        "gaming-mode" => shell.toggle_gaming_mode(),
                        "performance-overlay" => shell.toggle_performance_overlay(),
                        "overview" => shell.toggle(Page::Overview),
                        "canvas" => shell.toggle(Page::Canvas),
                        "transfers" => shell.show_transfers(false),
                        "window-tools" | "snap-zones" => shell.show_setting(name),
                        "window-pin" | "desktop-undo" | "tab-next" | "tab-previous" => {
                            shell.window_action(name)
                        }
                        command if command.starts_with("zone-") => shell.window_action(command),
                        "window-next" | "window-previous" => {
                            shell.cycle_window(name == "window-previous")
                        }
                        "screenshot" => shell.capture_screen(),
                        "stop-capture" => shell.lock_private_tools(),
                        "session-menu" => {
                            if session::standalone() {
                                shell.toggle(Page::Power);
                            }
                        }
                        "files" => shell.files(),
                        "status" => shell.toggle_status(),
                        "terminal" => shell.terminal(),
                        "workspaces" => shell.toggle(Page::Workspaces),
                        "agents" => shell.toggle(Page::Agents),
                        "settings" => shell.toggle(Page::Settings),
                        "local-mcp" => shell.toggle(Page::LocalMcp),
                        "audio-profiles" | "display-profiles" | "time-machine" => {
                            shell.show_setting(name)
                        }
                        "presentation-mode" => shell.toggle_presentation_mode(),
                        "report-bug" => shell.report_bug(),
                        "troubleshoot" => shell.troubleshoot(""),
                        "previous" | "next" => shell.cycle(name == "next"),
                        _ => unreachable!("registered actions have a fixed name"),
                    }
                }
            });
            app.add_action(&signal);
        }
    }
    let instance = desktop.clone();
    // This handler runs in the owning process, including for forwarded
    // commands. Retain one lock until shutdown, before any profile reads.
    let profile = std::cell::OnceCell::new();
    app.connect_command_line(move |app, cmd| {
        if let Err(error) = profile.get_or_init(|| lock_profile(&config::directory())) {
            if error.kind() == std::io::ErrorKind::WouldBlock {
                eprintln!("This Aster profile is already open. Close its other desktop first.");
            } else {
                eprintln!("Could not lock the Aster profile. {error}");
            }
            return 1;
        }
        let action = cmd.arguments().get(1).cloned().unwrap_or_default();
        let first = instance.borrow().is_none();
        let mut welcome = false;
        let shell = instance
            .borrow_mut()
            .get_or_insert_with(|| {
                // Only the first invocation owns startup. Finish or undo
                // any approved restore before features read their settings.
                let notice = backups::startup();
                welcome = notice.is_none() && first_desktop_launch(&config::directory());
                locale::initialize();
                let shell = create_shell(app);
                if let Some(text) = notice {
                    shell.message(&text);
                }
                shell
            })
            .clone();
        shell.present(action.to_str().unwrap_or_default());
        if first
            && (action == "desktop" || action == "fullscreen")
            && std::env::var_os("ASTER_SAFE_MODE").is_none()
        {
            shell.startup_page(welcome);
            shell.start_login_apps();
        }
        if action == "project" {
            let args = cmd.arguments();
            let Some(path) = args.get(2) else { return 1 };
            if let Err(e) = shell.open_project(std::path::Path::new(path), "") {
                shell.message(&e);
                return 1;
            }
        }
        0
    });
    app.connect_shutdown(move |_| {
        // Cancelling a capture normally restores a hidden HUD. During
        // shutdown no new layer or sampling timer should be created.
        if let Some(shell) = desktop.borrow().as_ref() {
            shell.hide_performance_overlay();
        }
        crate::portals::stop();
        crate::displays::shutdown();
        desktop.take();
    });
    let exit = app.run_with_args(&arguments);
    landscape::workers::shutdown();
    exit
}

/// Called after recovery but before the shell creates profile defaults.
/// A lock file or a cache directory alone does not mark a user as onboarded.
/// Existing profiles have at least one feature's JSON settings. Never show
/// first-run prompts over an unreadable or partially restored profile.
fn first_desktop_launch(root: &std::path::Path) -> bool {
    match std::fs::read_dir(root) {
        Ok(mut files) => !files.any(|entry| {
            entry.is_err()
                || entry.is_ok_and(|e| {
                    e.path().extension().is_some_and(|ext| ext == "json")
                        || e.file_name() == "projects"
                })
        }),
        Err(e) => e.kind() == std::io::ErrorKind::NotFound,
    }
}

#[test]
fn quick_setup_only_starts_for_new_desktop_profiles() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("profile");
    assert!(first_desktop_launch(&root));
    let _lock = lock_profile(&root).unwrap();
    std::fs::create_dir(root.join("cache")).unwrap();
    assert!(first_desktop_launch(&root));

    for name in ["welcome.json", "taskbar.json", "lumen-views.json"] {
        let file = root.join(name);
        std::fs::write(&file, b"{}").unwrap();
        assert!(!first_desktop_launch(&root), "{name}");
        std::fs::remove_file(file).unwrap();
    }
    std::fs::create_dir(root.join("projects")).unwrap();
    assert!(!first_desktop_launch(&root));
    // Treat a broken profile location conservatively, even when running
    // the tests with permission to read ordinary users' files.
    let invalid = tmp.path().join("not-a-directory");
    std::fs::write(&invalid, b"").unwrap();
    assert!(!first_desktop_launch(&invalid));
}
