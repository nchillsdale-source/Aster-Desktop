//! Appearance settings only. Lock timing and power operations remain in the
//! verified login controls. No reader discovery, enrollment or unlock action.
use super::*;
use crate::{
    config,
    session::lock_screen::{self as screen, Failure, Picture, Preferences},
};
use cairo::ImageSurface;

type Surface = Rc<RefCell<Option<ImageSurface>>>;
type Select = Rc<dyn Fn(Picture, &gtk::Button)>;

thread_local! {
    // A file picker, page switch or second visit must not start two writers.
    static SAVING: Cell<bool> = const { Cell::new(false) };
    static VIEWS: ui::preferences::Observers = ui::preferences::Observers::default();
}

fn illustration(data: Surface, caption: &str, monitor: bool) -> gtk::DrawingArea {
    let area = gtk::DrawingArea::new();
    area.set_height_request(if monitor { 156 } else { 68 });
    ui::accessible_name(&area, caption);
    area.connect_draw(move |area, cr| {
        let (w, h) = (
            f64::from(area.allocated_width()),
            f64::from(area.allocated_height()),
        );
        let _ = cr.save();
        // The current picture must show the crop the locker will use, even
        // when the Settings window has a very different aspect ratio.
        let (w, h) = if monitor {
            let (mw, mh) = monitor_size(area);
            let fit = (w / f64::from(mw)).min(h / f64::from(mh));
            let (mw, mh) = (fit * f64::from(mw), fit * f64::from(mh));
            cr.translate((w - mw) / 2., (h - mh) / 2.);
            (mw, mh)
        } else {
            (w, h)
        };
        ui::preferences::rounded(cr, 0., 0., w, h, 7.);
        cr.clip();
        cr.set_source_rgb(0.082, 0.094, 0.137);
        let _ = cr.paint();
        if let Some(source) = data.borrow().as_ref() {
            let (sw, sh) = (f64::from(source.width()), f64::from(source.height()));
            let scale = (w / sw).max(h / sh);
            cr.translate((w - scale * sw) / 2., (h - scale * sh) / 2.);
            cr.scale(scale, scale);
            let _ = cr.set_source_surface(source, 0., 0.);
            cr.source().set_extend(cairo::Extend::Pad);
            let _ = cr.paint();
        }
        let _ = cr.restore();
        glib::Propagation::Stop
    });
    area
}

fn flow(columns: u32) -> gtk::FlowBox {
    let row = gtk::FlowBox::new();
    row.set_selection_mode(gtk::SelectionMode::None);
    row.set_min_children_per_line(1);
    row.set_max_children_per_line(columns);
    row.set_homogeneous(true);
    row.set_column_spacing(8);
    row.set_row_spacing(8);
    row
}

fn cell(row: &gtk::FlowBox, widget: &impl IsA<gtk::Widget>) {
    let child = gtk::FlowBoxChild::new();
    child.set_can_focus(false);
    child.add(widget);
    row.add(&child);
}

fn presets(select: &Select) -> gtk::FlowBox {
    let gallery = flow(4);
    gallery.set_widget_name("lock-wallpapers");
    let scenes: [(&str, &str, &'static str, &[u8]); 4] = [
        (
            "prismflow",
            "Prismflow",
            include_str!("../../../assets/wallpapers/prismflow-still.svg"),
            include_bytes!("../../../assets/wallpapers/prismflow-preview.png"),
        ),
        (
            "jellylight",
            "Jellylight",
            include_str!("../../../assets/wallpapers/jellylight-still.svg"),
            include_bytes!("../../../assets/wallpapers/jellylight-preview.png"),
        ),
        (
            "overtone",
            "Overtone",
            crate::svg::OVERTONE,
            include_bytes!("../../../assets/wallpapers/overtone-preview.png"),
        ),
        (
            "umbra",
            "Umbra",
            crate::svg::UMBRA,
            include_bytes!("../../../assets/wallpapers/umbra-preview.png"),
        ),
    ];
    for (id, name, xml, mut data) in scenes {
        let button = gtk::Button::new();
        button.set_widget_name(&format!("lock-wallpaper-{id}"));
        ui::accessible_name(&button, name);
        button.style_context().add_class("wallpaper-tile");
        button.set_width_request(130);
        let contents = ui::vbox(5);
        let image = Rc::new(RefCell::new(ImageSurface::create_from_png(&mut data).ok()));
        contents.add(&illustration(image, name, false));
        contents.add(&gtk::Label::new(Some(name)));
        button.add(&contents);
        button.connect_clicked(
            glib::clone!(@strong select => move |b| select(Picture::Scene(xml), b)),
        );
        cell(&gallery, &button);
    }
    gallery
}

fn monitor_size(widget: &impl IsA<gtk::Widget>) -> (i32, i32) {
    let fallback = (3440, 1440);
    let Some(monitor) = widget
        .window()
        .and_then(|w| widget.display().monitor_at_window(&w))
    else {
        return fallback;
    };
    let scale = monitor.scale_factor();
    let rect = monitor.geometry();
    let (w, h) = (rect.width() * scale, rect.height() * scale);
    if w < 1 || h < 1 {
        return fallback;
    }
    let grow = (f64::from(fallback.0) / f64::from(w))
        .min(f64::from(fallback.1) / f64::from(h))
        .max(1.);
    (
        (f64::from(w) * grow).round() as i32,
        (f64::from(h) * grow).round() as i32,
    )
}

fn actions(stack: &gtk::Stack, select: &Select) -> gtk::FlowBox {
    let buttons = flow(3);
    for (id, label, picture) in [
        ("default", "Aster Default", Picture::Default),
        ("solid", "Solid Color", Picture::Solid),
    ] {
        let button = ui::button(tr(label), "secondary");
        button.set_widget_name(&format!("lock-wallpaper-{id}"));
        button.set_height_request(44);
        button.connect_clicked(glib::clone!(@strong select => move |b| select(picture.clone(), b)));
        cell(&buttons, &button);
    }
    let choose = ui::button(tr("Choose Picture…"), "primary");
    choose.set_widget_name("lock-wallpaper-choose");
    choose.set_height_request(44);
    choose.connect_clicked(glib::clone!(@weak stack, @strong select => move |button| {
        if !button.is_mapped() || !button.is_sensitive() { return; }
        let folder = glib::user_special_dir(glib::UserDirectory::Pictures).unwrap_or_else(glib::home_dir);
        let kind = ui::picker::Kind::LocalFile {
            title: tr("Choose a Lock Screen Picture"),
            patterns: &["*.[pP][nN][gG]", "*.[jJ][pP][gG]", "*.[jJ][pP][eE][gG]"],
        };
        let picker = ui::picker::browser(kind, folder,
            glib::clone!(@weak stack, @weak button, @strong select => move |path| {
                let Some(picker) = stack.child_by_name("pick") else { return; };
                stack.set_visible_child_name("form");
                stack.remove(&picker);
                button.grab_focus();
                if let Some(path) = path { select(Picture::Local(path), &button); }
            }));
        stack.add_named(&picker, "pick");
        picker.show_all();
        stack.set_visible_child_name("pick");
    }));
    cell(&buttons, &choose);
    buttons
}

fn wallpaper(stack: &gtk::Stack) -> gtk::Box {
    let panel = ui::preferences::group(tr("Lock Screen Wallpaper"));
    let image = Rc::new(RefCell::new(None));
    let overview = flow(2);
    overview.set_homogeneous(false);
    overview.set_can_focus(false);
    let preview = illustration(image.clone(), tr("Current lock screen wallpaper"), true);
    preview.set_widget_name("lock-wallpaper-preview");
    preview.set_width_request(248);
    cell(&overview, &preview);
    let description = ui::vbox(8);
    description.set_valign(gtk::Align::Center);
    let status = ui::paragraph(
        tr("Shown the next time you lock Aster. Your desktop wallpaper stays the same."),
        "pref-caption",
    );
    status.set_widget_name("lock-wallpaper-status");
    if let Some(info) = status.accessible() {
        info.set_role(gtk::atk::Role::Statusbar);
    }
    description.add(&status);
    description.add(&ui::paragraph(tr("Aster saves a private still copy of the PNG or JPEG. Anyone at this screen can see it."), "pref-help"));
    cell(&overview, &description);
    panel.add(&overview);

    let controls = ui::vbox(6);
    let version = Rc::new(Cell::new(0u64));
    VIEWS.with(|views| views.observe(&controls,
        glib::clone!(@weak controls, @weak preview, @strong version, @strong image => move || {
            controls.set_sensitive(!SAVING.get());
            let ticket = version.get().wrapping_add(1);
            version.set(ticket);
            if SAVING.get() { return; }
            glib::MainContext::default().spawn_local(glib::clone!(@weak preview, @strong image, @strong version => async move {
                let Ok(Some(data)) = gio::spawn_blocking(screen::current_preview).await else { return; };
                if version.get() == ticket {
                    image.replace(ImageSurface::create_from_png(&mut data.as_slice()).ok());
                    preview.queue_draw();
                }
            }));
        })));
    let select: Select = Rc::new(
        glib::clone!(@weak status => move |picture: Picture, button: &gtk::Button| {
            if !button.is_mapped() || !button.is_sensitive() || SAVING.replace(true) { return; }
            let size = monitor_size(button);
            let focus = button.is_focus().then(|| button.downgrade());
            let weak = status.downgrade();
            status.set_text(tr("Preparing wallpaper…"));
            VIEWS.with(|views| views.notify());
            glib::MainContext::default().spawn_local(async move {
                let result = gio::spawn_blocking(move || picture.save(size)).await;
                SAVING.set(false);
                VIEWS.with(|views| views.notify());
                let Some(status) = weak.upgrade() else { return; };
                let text = match result {
                    Ok(Ok(true)) => "Wallpaper saved for the next lock.",
                    Ok(Ok(false)) => "Saved for your next Aster login.",
                    Ok(Err(Failure::Picture)) => "Could not open this picture. Choose a PNG or JPEG up to 32 MB and 48 megapixels.",
                    _ => "Could not save the lock screen wallpaper.",
                };
                status.set_text(tr(text));
                if let Some(b) = focus.and_then(|w| w.upgrade()).filter(|b| b.is_mapped()) {
                    if b.toplevel().and_then(|w| w.downcast::<gtk::Window>().ok()).is_some_and(|w| w.focused_widget().is_none()) {
                        b.grab_focus();
                    }
                }
            });
        }),
    );
    controls.add(&presets(&select));
    controls.add(&actions(stack, &select));
    panel.add(&controls);
    panel
}

fn fingerprint() -> gtk::DrawingArea {
    let area = gtk::DrawingArea::new();
    area.set_size_request(54, 54);
    area.set_valign(gtk::Align::Center);
    ui::accessible_name(&area, tr("Fingerprint Reader"));
    area.connect_draw(|area, cr| {
        let _ = cr.save();
        cr.translate(
            f64::from(area.allocated_width()) / 2.,
            f64::from(area.allocated_height()) / 2.,
        );
        cr.scale(0.8, 0.8);
        cr.translate(0., 12.);
        let color = area.style_context().color(area.state_flags());
        cr.set_source_rgba(color.red(), color.green(), color.blue(), color.alpha());
        cr.set_line_cap(cairo::LineCap::Round);
        cr.set_line_width(3.4);
        cr.move_to(-17., -30.);
        cr.curve_to(-8., -38., 8., -38., 17., -30.);
        cr.move_to(-23., -11.);
        cr.curve_to(-21., -34., 17., -36., 22., -14.);
        cr.curve_to(23., -9., 21., -4., 25., 0.);
        cr.move_to(-23., -4.);
        cr.curve_to(-23., 0., -22., 4., -20., 7.);
        cr.move_to(-12., 10.);
        cr.curve_to(-16., 3., -18., -9., -14., -15.);
        cr.curve_to(-7., -26., 14., -23., 15., -10.);
        cr.curve_to(15., -4., 16., 2., 21., 5.);
        cr.move_to(-4., 11.);
        cr.curve_to(-9., 3., -11., -7., -7., -11.);
        cr.curve_to(-3., -16., 7., -15., 8., -8.);
        cr.curve_to(8., 0., 10., 5., 15., 8.);
        cr.move_to(0., -7.);
        cr.curve_to(0., 2., 3., 8., 7., 11.);
        let _ = cr.stroke();
        let _ = cr.restore();
        glib::Propagation::Stop
    });
    area
}

fn unlock(shell: &Rc<Shell>) -> gtk::Box {
    let group = ui::preferences::group(tr("Unlocking"));
    let info = ui::hbox(10);
    info.add(&fingerprint());
    let copy = ui::vbox(3);
    copy.add(&ui::label(tr("Fingerprint Reader"), "pref-caption"));
    copy.add(&ui::paragraph(tr("Press Enter to start verification. If a fingerprint icon appears, touch or swipe the reader as shown."), "pref-help"));
    info.pack_start(&copy, true, true, 0);
    group.add(&info);

    let toggle = gtk::CheckButton::new();
    toggle.set_widget_name("lock-show-layout");
    toggle.style_context().add_class("pref-check");
    toggle.set_height_request(44);
    let caption = tr("Show keyboard layout while typing");
    ui::accessible_name(&toggle, caption);
    toggle.add(&ui::paragraph(caption, "pref-caption"));
    let prefs: Preferences = config::load("lock-screen");
    toggle.set_active(prefs.show_layout);
    let error = ui::paragraph("", "pref-help");
    if let Some(info) = error.accessible() {
        info.set_role(gtk::atk::Role::Alert);
    }
    error.set_no_show_all(true);
    let restoring = Cell::new(false);
    toggle.connect_toggled(glib::clone!(@weak error => move |b| {
        if restoring.get() { return; }
        match screen::save_layout(b.is_active()) {
            Ok(true) => error.hide(),
            Ok(false) => {
                error.set_text(tr("Saved for your next Aster login."));
                error.show();
            }
            Err(_) => {
                restoring.set(true);
                b.set_active(!b.is_active());
                restoring.set(false);
                error.set_text(tr("Could not save the keyboard layout preference."));
                error.show();
            }
        }
    }));
    group.add(&toggle);
    group.add(&error);

    let link = ui::button(tr("Lock & Sleep Settings"), "secondary");
    link.set_widget_name("lock-screen-sleep");
    link.set_halign(gtk::Align::Start);
    link.set_height_request(44);
    link.connect_clicked(glib::clone!(@weak shell => move |b| {
        if b.is_mapped() { shell.show_setting("session"); }
    }));
    group.add(&link);
    group
}

impl Shell {
    pub(in crate::shell) fn lock_screen_preferences(self: &Rc<Self>) -> gtk::Widget {
        let stack = gtk::Stack::new();
        stack.set_widget_name("lock-screen-preferences");
        stack.set_homogeneous(false);
        let root = ui::vbox(12);
        root.add(&wallpaper(&stack));
        root.add(&unlock(self));
        stack.add_named(&root, "form");
        stack.upcast()
    }
}
