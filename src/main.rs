//! One GTK application serves both the Plasma preview and the nested shell.
//! Commands sent to an existing instance reuse its widgets and terminal tabs.
mod assistant;
mod config;
mod landscape;
mod launcher;
mod nested;
mod panel;
mod shell;
mod shortcuts;
mod svg;
mod tasks;
mod terminal;
mod tray;
mod ui;
mod widgets;
mod windows;

use gtk::prelude::*;
use shell::{Page, Shell};
use std::{cell::RefCell, rc::Rc};

const STYLE: &str = concat!(
    include_str!("../assets/base.css"),
    "\n",
    include_str!("../assets/shell.css"),
    "\n",
    include_str!("../assets/panel.css"),
    "\n",
    include_str!("../assets/tasks.css"),
    "\n",
    include_str!("../assets/widgets.css"),
    "\n",
    include_str!("../assets/terminal.css"),
    "\n",
    include_str!("../assets/launcher.css"),
    "\n",
    include_str!("../assets/tray.css"),
    "\n",
    include_str!("../assets/assistant.css")
);

fn install_styles() {
    let provider = gtk::CssProvider::new();
    provider
        .load_from_data(STYLE.as_bytes())
        .expect("bundled shell CSS must parse");
    gtk::StyleContext::add_provider_for_screen(
        &gdk::Screen::default().expect("GTK display"),
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
}

fn create_shell(app: &gtk::Application) -> Rc<Shell> {
    install_styles();
    let window: gtk::Window = gtk::ApplicationWindow::new(app).upcast();
    window.set_title("Aster Desktop");
    window.set_default_size(1280, 800);
    window.set_size_request(760, 560);
    let shell = Shell::build(&window, std::env::var_os("ASTER_NESTED").is_some());
    window.show_all();
    shell
}

fn main() -> glib::ExitCode {
    let arg = std::env::args().nth(1).unwrap_or_default();
    let action = match arg.as_str() {
        "" => "desktop",
        "--terminal" | "--launcher" | "--widgets" | "--assistant" | "--taskbar"
        | "--fullscreen" => &arg[2..],
        "--version" | "-V" => {
            println!("Aster Desktop {}", env!("CARGO_PKG_VERSION"));
            return glib::ExitCode::SUCCESS;
        }
        _ => {
            eprintln!("Usage: aster-desktop [--launcher | --terminal | --widgets | --assistant | --taskbar | --fullscreen | --version]");
            return if arg == "--help" || arg == "-h" {
                glib::ExitCode::SUCCESS
            } else {
                glib::ExitCode::FAILURE
            };
        }
    };
    glib::set_application_name("Aster Desktop");
    let app = gtk::Application::new(
        Some("io.asterdesktop.Shell"),
        gio::ApplicationFlags::HANDLES_COMMAND_LINE,
    );
    let desktop: Rc<RefCell<Option<Rc<Shell>>>> = Rc::new(RefCell::new(None));
    // A private COSMIC session dispatches these two actions on its private
    // bus. No executable path, text from a user or display name needs to be
    // interpolated into compositor shortcut commands.
    if std::env::var_os("ASTER_NESTED").is_some() {
        for name in ["launcher", "terminal"] {
            let signal = gio::SimpleAction::new(name, None);
            let owner = desktop.clone();
            signal.connect_activate(move |_, _| {
                if let Some(shell) = owner.borrow().as_ref() {
                    if name == "terminal" {
                        shell.terminal();
                    } else {
                        shell.toggle(Page::Quick);
                    }
                }
            });
            app.add_action(&signal);
        }
    }
    let instance = desktop.clone();
    app.connect_command_line(move |app, cmd| {
        let action = cmd.arguments().get(1).cloned().unwrap_or_default();
        let shell = instance
            .borrow_mut()
            .get_or_insert_with(|| create_shell(app))
            .clone();
        shell.present(action.to_str().unwrap_or_default());
        0
    });
    app.connect_shutdown(move |_| {
        desktop.take();
    });
    app.run_with_args(&["aster-desktop", action])
}
