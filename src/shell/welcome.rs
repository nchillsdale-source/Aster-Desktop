//! Quick Setup is a local draft. Only Finish invokes the same settings
//! owners as the full editors. A minimize, workspace switch or Skip never
//! applies a partially completed form or sends a request to an AI service.
use super::*;
use crate::{
    accessibility, config,
    landscape::{self, Wallpaper},
    locale::tr,
    ui::preferences as pref,
};

const WALLPAPERS: [(Wallpaper, &str); 3] = [
    (Wallpaper::Dusk, "Dusk"),
    (Wallpaper::Night, "Night"),
    (Wallpaper::Plain, "Plain"),
];

/// Untouched fields follow their live editors. An explicit selection stays
/// pinned even if another editor changes the same option, and wins only
/// when Finish succeeds. A programmatic refresh must never pin a choice.
#[derive(Default)]
struct Choices {
    dock: Cell<Option<bool>>,
    top: Cell<Option<bool>>,
    hours24: Cell<Option<bool>>,
    reduce_motion: Cell<Option<bool>>,
    wallpaper: Cell<Option<Wallpaper>>,
    reflecting: Cell<bool>,
}

impl Choices {
    fn select(&self, field: &Cell<Option<bool>>, choice: bool) {
        if !self.reflecting.get() {
            field.set(Some(choice));
        }
    }

    fn apply(&self, shell: &Shell, project: u64) -> Result<(), &'static str> {
        if self.wallpaper.get().is_some() && shell.project().id != project {
            return Err("The workspace changed. Reopen Quick Setup to choose its wallpaper.");
        }
        let error = "Setup is incomplete. Check your Aster settings folder and try again.";
        let mut setup = config::setup::Setup::default();
        shell
            .taskbar()
            .stage_setup_panel(
                &mut setup,
                self.dock.get(),
                self.top.get(),
                self.hours24.get(),
            )
            .map_err(|_| error)?;
        if let Some(reduce) = self.reduce_motion.get() {
            accessibility::stage_reduce_motion(&mut setup, reduce, &shell.board, shell.taskbar())
                .map_err(|_| error)?;
        }
        if let Some(style) = self
            .wallpaper
            .get()
            .filter(|&style| shell.board.current_still() != Some(style))
        {
            shell.board.stage_still(&mut setup, style).map_err(|err| {
                if err.kind() == std::io::ErrorKind::WouldBlock {
                    "Wait for the wallpaper to finish loading, then try again."
                } else {
                    error
                }
            })?;
        }
        if !config::load::<bool>("welcome") {
            setup.stage(0, "welcome", &true).map_err(|_| error)?;
        }
        setup.commit().map_err(|failure| match failure {
            config::setup::Failure::Unchanged => error,
            config::setup::Failure::Partial => "Some settings could not be restored. Check your Aster settings folder, then choose Finish again.",
        })
    }
}

fn remember() -> std::io::Result<()> {
    if !config::load::<bool>("welcome") {
        config::save("welcome", &true)?;
    }
    Ok(())
}

/// Render a single small, shared poster only when the choice changes.
/// Never decode a custom wallpaper, start a player or capture the screen.
fn poster(wallpaper: Option<Wallpaper>) -> Option<cairo::ImageSurface> {
    wallpaper.and_then(|style| landscape::render(480, 240, style).ok())
}

fn layout_choices(
    shell: &Rc<Shell>,
    draft: &Rc<Choices>,
    picture: &Rc<RefCell<Option<cairo::ImageSurface>>>,
) -> (gtk::Box, [gtk::RadioButton; 2]) {
    let panel = shell.taskbar();
    let cards = ui::hbox(12);
    cards.set_homogeneous(true);
    let bar = gtk::RadioButton::new();
    let dock = gtk::RadioButton::from_widget(&bar);
    let initial = if panel.is_dock() { &dock } else { &bar };
    initial.set_active(true);
    for (button, is_dock, id, label) in [
        (&bar, false, "welcome-taskbar", tr("Taskbar")),
        (&dock, true, "welcome-dock", tr("Dock")),
    ] {
        button.set_mode(false);
        button.set_widget_name(id);
        button.style_context().add_class("setup-layout");
        ui::accessible_name(button, label);
        let content = ui::vbox(7);
        let preview = pref::preview(
            if is_dock {
                "setup-dock-preview"
            } else {
                "setup-bar-preview"
            },
            label,
            glib::clone!(@weak panel, @strong picture, @strong draft => move |cr, w, h| {
                pref::rounded(cr, 0., 0., w, h, 7.);
                cr.clip();
                if let Some(image) = picture.borrow().as_ref() {
                    let (iw, ih) = (f64::from(image.width()), f64::from(image.height()));
                    let scale = (w / iw).max(h / ih);
                    let _ = cr.save();
                    cr.translate((w - iw * scale) / 2., (h - ih * scale) / 2.);
                    cr.scale(scale, scale);
                    let _ = cr.set_source_surface(image, 0., 0.);
                    let _ = cr.paint();
                    let _ = cr.restore();
                } else {
                    pref::backdrop(cr, w, h);
                }
                panel.draw_setup_panel(cr, w, h, is_dock, draft.top.get().unwrap_or_else(|| panel.top()));
            }),
        );
        content.add(&preview);
        let caption = ui::hbox(6);
        caption.set_halign(gtk::Align::Center);
        let check = ui::icon("object-select-symbolic", 16);
        check.set_opacity(if button.is_active() { 1. } else { 0. });
        caption.add(&check);
        caption.add(&ui::label(label, "pref-title"));
        content.add(&caption);
        button.add(&content);
        button.connect_toggled(glib::clone!(@weak check, @strong draft => move |button| {
            check.set_opacity(if button.is_active() { 1. } else { 0. });
            if button.is_active() {
                draft.select(&draft.dock, is_dock);
            }
        }));
        cards.add(button);
    }
    // Wait for the frame's generic focus setup before focusing the active
    // radio. Later remaps retain normal restoration of keyboard focus.
    let first = Cell::new(true);
    initial.connect_map(glib::clone!(@weak shell => move |button| {
        if first.replace(false) {
            glib::idle_add_local_once(glib::clone!(@weak shell, @weak button => move || {
                if shell.in_front(&button) { button.grab_focus(); }
            }));
        }
    }));
    (cards, [bar, dock])
}

fn pair(
    grid: &gtk::Grid,
    row: i32,
    label: &str,
    values: [(&str, &str); 2],
    second: bool,
    choose: impl Fn(bool) + 'static,
) -> [gtk::RadioButton; 2] {
    let controls = ui::hbox(2);
    controls.set_homogeneous(true);
    controls.set_hexpand(true);
    controls.style_context().add_class("pref-segments");
    let first = gtk::RadioButton::with_label(values[0].1);
    let last = gtk::RadioButton::with_label_from_widget(&first, values[1].1);
    for (button, (id, name)) in [&first, &last].into_iter().zip(values) {
        button.set_widget_name(id);
        ui::accessible_name(button, &format!("{label}, {name}"));
        button.set_mode(false);
        controls.add(button);
    }
    last.set_active(second);
    last.connect_toggled(move |button| choose(button.is_active()));
    grid.attach(&ui::paragraph(label, "pref-caption"), 0, row, 1, 1);
    grid.attach(&controls, 1, row, 1, 1);
    [first, last]
}

fn check(id: &str, name: &str, selected: bool) -> gtk::CheckButton {
    let button = gtk::CheckButton::new();
    button.set_widget_name(id);
    button.style_context().add_class("pref-check");
    button.add(&ui::paragraph(name, "pref-caption"));
    button.set_active(selected);
    ui::accessible_name(&button, name);
    button
}

impl Shell {
    /// Called by the explicit Skip, Escape and close actions. Never mark a
    /// profile as seen on unmap (minimize, locking or a temporary overlay).
    pub(super) fn skip_welcome(&self) {
        self.close_page(Page::Welcome);
        if remember().is_err() {
            self.message(tr("Aster could not remember that you skipped setup."));
        }
    }

    pub(super) fn welcome_panel(self: &Rc<Self>) -> gtk::Widget {
        let initial = self.board.current_still();
        let project = self.project().id;
        let draft = Rc::new(Choices::default());
        let picture = Rc::new(RefCell::new(poster(initial)));
        let header = ui::window::header(tr("Quick Setup"), "aster-logo", tr("Close Quick Setup"));
        let body = ui::vbox(12);
        body.style_context().add_class("quick-setup");
        let content = ui::vbox(12);
        let intro = ui::vbox(4);
        intro.add(&ui::label(tr("Welcome to Aster"), "setup-title"));
        intro.add(&ui::paragraph(
            tr("Choose your layout. Changes apply only when you finish."),
            "pref-help",
        ));
        content.add(&intro);
        let (cards, layout) = layout_choices(self, &draft, &picture);
        content.add(&cards);

        let options = pref::group("");
        let grid = gtk::Grid::new();
        grid.set_column_spacing(16);
        grid.set_row_spacing(7);
        let edge = pair(
            &grid,
            0,
            tr("Screen Edge"),
            [("welcome-bottom", tr("Bottom")), ("welcome-top", tr("Top"))],
            self.taskbar().top(),
            glib::clone!(@strong draft, @weak cards => move |top| {
                draft.select(&draft.top, top);
                cards.queue_draw();
            }),
        );
        let clock = pair(
            &grid,
            1,
            tr("Clock"),
            [("welcome-12", tr("12-Hour")), ("welcome-24", tr("24-Hour"))],
            self.taskbar().hours24(),
            glib::clone!(@strong draft => move |hours24| {
                draft.select(&draft.hours24, hours24);
            }),
        );
        let wallpaper = gtk::ComboBoxText::new();
        wallpaper.set_widget_name("welcome-wallpaper");
        ui::accessible_name(&wallpaper, tr("Wallpaper"));
        for (_, title) in WALLPAPERS {
            wallpaper.append_text(tr(title));
        }
        wallpaper.append_text(tr("Keep Current"));
        let index_for = |choice| {
            WALLPAPERS
                .iter()
                .position(|(style, _)| Some(*style) == choice)
                .unwrap_or(WALLPAPERS.len()) as u32
        };
        wallpaper.set_active(Some(index_for(initial)));
        wallpaper.connect_changed(
            glib::clone!(@weak self as shell, @strong draft, @strong picture, @weak cards => move |combo| {
                if draft.reflecting.get() { return; }
                let Some(index) = combo.active() else { return };
                let wallpaper = WALLPAPERS.get(index as usize).map(|choice| choice.0);
                draft.wallpaper.set(wallpaper);
                picture.replace(poster(wallpaper.or_else(|| shell.board.current_still())));
                cards.queue_draw();
            }),
        );
        self.board.observe_still(
            &body,
            glib::clone!(@strong draft, @weak wallpaper, @weak cards => move |current| {
                if draft.wallpaper.get().is_none() {
                    draft.reflecting.set(true);
                    wallpaper.set_active(Some(index_for(current)));
                    picture.replace(poster(current));
                    cards.queue_draw();
                    draft.reflecting.set(false);
                }
            }),
        );
        let label = ui::paragraph(tr("Wallpaper"), "pref-caption");
        label.set_mnemonic_widget(Some(&wallpaper));
        grid.attach(&label, 0, 2, 1, 1);
        grid.attach(&wallpaper, 1, 2, 1, 1);
        options.add(&grid);
        let motion = check(
            "welcome-motion",
            tr("Reduce Motion"),
            accessibility::reduce_motion(),
        );
        motion.connect_toggled(glib::clone!(@strong draft => move |button| {
            draft.select(&draft.reduce_motion, button.is_active());
        }));
        self.taskbar().observe_preferences(
            &body,
            glib::clone!(@weak self as shell, @strong draft, @weak cards, @weak motion => move || {
                let panel = shell.taskbar();
                draft.reflecting.set(true);
                for (buttons, choice, current) in [
                    (&layout, draft.dock.get(), panel.is_dock()),
                    (&edge, draft.top.get(), panel.top()),
                    (&clock, draft.hours24.get(), panel.hours24()),
                ] {
                    if choice.is_none() {
                        buttons[usize::from(current)].set_active(true);
                    }
                }
                if draft.reduce_motion.get().is_none() {
                    motion.set_active(accessibility::reduce_motion());
                }
                draft.reflecting.set(false);
                cards.queue_draw();
            }),
        );
        let explanation = tr("Pause animated wallpapers, disable Dock magnification and reduce transitions. Your workspace preferences are preserved.");
        if let Some(info) = motion.accessible() {
            info.set_description(explanation);
        }
        let help = ui::paragraph(explanation, "pref-help");
        help.set_margin_start(32);
        let motion_row = ui::vbox(1);
        motion_row.add(&motion);
        motion_row.add(&help);
        options.add(&motion_row);
        content.add(&options);
        let scroll = ui::scroll(&content);
        body.pack_start(&scroll, true, true, 0);

        let status = ui::paragraph("", "warning");
        status.set_widget_name("welcome-error");
        status.set_no_show_all(true);
        if let Some(info) = status.accessible() {
            info.set_role(gtk::atk::Role::Alert);
        }
        body.add(&status);
        let footer = ui::hbox(8);
        let guide = check(
            "welcome-guide",
            tr("Open Aster User Guide after setup"),
            false,
        );
        footer.pack_start(&guide, true, true, 0);
        let skip = ui::button(tr("Skip"), "secondary");
        skip.set_widget_name("welcome-skip");
        skip.connect_clicked(glib::clone!(@weak self as shell => move |button| {
            if shell.in_front(button) { shell.skip_welcome(); }
        }));
        footer.add(&skip);
        let finish = ui::button(tr("Finish"), "primary");
        finish.set_widget_name("welcome-finish");
        finish.connect_clicked(
            glib::clone!(@weak self as shell, @weak status, @weak guide => move |button| {
                if !shell.in_front(button) { return; }
                if let Err(message) = draft.apply(&shell, project) {
                    status.set_text(tr(message));
                    status.show();
                    return;
                }
                let open_guide = guide.is_active();
                shell.close_page(Page::Welcome);
                if open_guide {
                    shell.show(Page::Guide(crate::shell::GuideOrigin::Desktop));
                }
            }),
        );
        footer.add(&finish);
        body.add(&footer);
        ui::window::wrap(&header, &body).upcast()
    }
}
