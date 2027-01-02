//! Discoverable links use the same actions as the keyboard and Start menu.
//! Building this page never reads a file, sends model traffic or reads VTE.
use super::*;
use crate::{config, ui::preferences};

fn link(
    parent: &gtk::Box,
    shell: &Rc<Shell>,
    label: &'static str,
    id: &'static str,
    action: impl Fn(&Rc<Shell>) + 'static,
) {
    let button = ui::button(tr(label), "secondary");
    button.set_halign(gtk::Align::Start);
    button.set_widget_name(id);
    button.connect_clicked(glib::clone!(@weak shell => move |button| {
        if button.is_mapped() { action(&shell); }
    }));
    parent.add(&button);
}

pub(super) fn ai(shell: &Rc<Shell>) -> gtk::Widget {
    let page = ui::vbox(14);
    let debug = preferences::group(tr("Troubleshoot Terminal"));
    debug.add(&ui::paragraph(tr("Paste an error from any app with Ctrl+Alt+J. In the drawer, select text and press Ctrl+Shift+J. Edit the Debugger draft and review it before sending."), "pref-help"));
    let recent = gtk::CheckButton::new();
    recent.set_widget_name("settings-terminal-recent");
    recent.style_context().add_class("pref-check");
    recent.set_active(config::load::<bool>("terminal-recent-lines"));
    let label = tr("Include the last 24 terminal rows when nothing is selected");
    ui::accessible_name(&recent, label);
    recent.add(&ui::paragraph(label, "pref-caption"));
    recent.connect_toggled(glib::clone!(@weak shell => move |button| {
        if !button.is_mapped() {return;}
        let old = config::load::<bool>("terminal-recent-lines");
        if old != button.is_active() && config::save("terminal-recent-lines", &button.is_active()).is_err() {
            button.set_active(old);
            shell.message(tr("Could not save the terminal setting."));
        }
    }));
    debug.add(&recent);
    debug.add(&ui::paragraph(tr("Applies only when you choose Troubleshoot in the drawer. Output can include private information."), "pref-help"));
    link(
        &debug,
        shell,
        "Troubleshoot an Error",
        "open-troubleshoot",
        |s| s.troubleshoot(""),
    );
    page.add(&debug);
    let evidence = preferences::group(tr("Troubleshoot with Assistant"));
    evidence.add(&ui::paragraph(tr("Choose logs, hardware readings or a performance check. Review the text before asking a local model."), "pref-help"));
    link(&evidence, shell, "Review Evidence", "open-evidence", |s| {
        s.show(Page::Support(crate::support::Mode::Explain))
    });
    page.add(&evidence);
    let models = preferences::group(tr("Model Monitor"));
    models.add(&ui::paragraph(
        tr("Check loaded Ollama models, memory and recent response speed on this computer."),
        "pref-help",
    ));
    crate::assistant::monitor::preferences(&models);
    link(
        &models,
        shell,
        "Open Model Monitor",
        "open-model-monitor",
        |s| s.show(Page::ModelMonitor),
    );
    page.add(&models);
    shell.handoff_preferences(&page);
    let privacy = preferences::group(tr("Project Search"));
    privacy.add(&ui::paragraph(tr("Turn on File Previews and Search Project Files in Workspace & AI. Search on demand from Project Overview in Agent Center."), "pref-help"));
    link(
        &privacy,
        shell,
        "Workspace & AI",
        "open-workspace-policy",
        |s| s.show_setting("workspace"),
    );
    page.add(&privacy);
    page.upcast()
}

pub(super) fn help(shell: &Rc<Shell>) -> gtk::Widget {
    let root = ui::vbox(14);
    let guide = preferences::group(tr("Aster User Guide"));
    guide.add(&ui::paragraph(tr("Press F1 in Aster to search the built-in guide. It works offline, even with AI turned off."), "pref-help"));
    link(
        &guide,
        shell,
        "Open Aster User Guide",
        "open-user-guide",
        |s| s.show(Page::Guide(crate::shell::GuideOrigin::Desktop)),
    );
    root.add(&guide);
    let setup = preferences::group(tr("Quick Setup"));
    setup.add(&ui::paragraph(tr("Revisit the first-launch choices for the desktop, clock and motion. Your settings stay as they are until you choose Finish."),"pref-help"));
    link(&setup, shell, "Open Quick Setup", "open-quick-setup", |s| {
        s.show(Page::Welcome)
    });
    root.add(&setup);
    root.upcast()
}
