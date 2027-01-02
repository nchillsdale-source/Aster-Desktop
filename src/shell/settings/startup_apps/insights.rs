//! Local, opt-in comparisons of process memory after Aster sign-in.
//! Process inspection is a separate, manual action and never adds history.
mod comparisons;
#[cfg(test)]
mod fixture;
#[cfg(test)]
pub(in crate::shell) use fixture::install as install_fixture;
mod history;
mod inspect;
mod process;
mod record;
use super::*;

pub(super) fn launched(pid: i32, name: &str, project: bool) {
    process::remember(
        pid,
        name,
        if project {
            history::Group::Project
        } else {
            history::Group::Personal
        },
    );
}

pub(super) fn after_login() {
    record::start();
}

fn action(id: &str, text: &str, class: &str) -> gtk::Button {
    let button = ui::button(tr(text), class);
    button.set_widget_name(id);
    button.set_height_request(44);
    button
}

fn status(id: &str) -> gtk::Label {
    let message = ui::paragraph("", "pref-help");
    message.set_widget_name(id);
    message.set_no_show_all(true);
    if let Some(info) = message.accessible() {
        info.set_role(gtk::atk::Role::Statusbar);
    }
    message
}

fn announce(message: &gtk::Label, text: &str) {
    message.set_text(text);
    ui::accessible_name(message, text);
    message.set_visible(!text.is_empty());
}

fn scroll(id: &str, text: &str, content: &gtk::Box) -> gtk::ScrolledWindow {
    let scroll = startup_scroll(content);
    scroll.set_widget_name(id);
    ui::accessible_name(&scroll, tr(text));
    content.set_margin_end(5);
    scroll
}

fn mib(kib: u64) -> String {
    if (1..52).contains(&kib) {
        "<0.1".to_owned()
    } else {
        format!("{:.1}", kib as f64 / 1024.)
    }
}

fn process_word(n: usize) -> &'static str {
    tr(if n == 1 { "process" } else { "processes" })
}

fn unavailable(n: usize) -> String {
    format!("{} {n} {}", tr("PSS unavailable for"), process_word(n))
}

pub(in crate::shell::settings) fn page(shell: &Rc<Shell>) -> gtk::Widget {
    let root = ui::vbox(10);
    root.set_widget_name("startup-insights");
    root.set_margin_end(8);
    if session::recovery() {
        root.add(&ui::paragraph(
            tr("Startup Insights is paused. Sign in normally to review your history or inspect processes."),
            "pref-help",
        ));
        return root.upcast();
    }
    let stack = gtk::Stack::new();
    stack.set_homogeneous(false);
    stack.add_named(&comparisons::page(shell), "sign-ins");
    stack.add_named(&inspect::page(), "processes");
    let (tabs, controls) = ui::preferences::choice_buttons(
        "",
        &[tr("Sign-ins"), tr("Processes")],
        0,
        clone!(@weak stack => move |i| stack.set_visible_child_name(["sign-ins", "processes"][i])),
    );
    for (tab, name) in controls
        .iter()
        .zip(["insights-signins", "insights-processes"])
    {
        tab.set_widget_name(name);
        tab.set_height_request(44);
    }
    root.add(&tabs);
    root.pack_start(&stack, true, true, 0);
    // Jump to the requested tool without inspecting any processes.
    let signins = &controls[0];
    let processes = &controls[1];
    ui::preferences::on_search(
        &root,
        clone!(@weak signins, @weak processes, @weak stack => move |query| {
            let query = crate::launcher::fold(query);
            if ["why", "running", "proce", "origin", "origen", "ejecutando", "what started"].iter().any(|term| query.contains(term)) {
                processes.set_active(true);
                stack.set_visible_child_name("processes");
                processes.grab_focus();
            } else {
                signins.set_active(true);
                stack.set_visible_child_name("sign-ins");
                signins.grab_focus();
            }
        }),
    );
    root.upcast()
}
