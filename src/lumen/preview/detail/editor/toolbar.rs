//! The image file viewer and screenshot reviewer share a single toolbar.
//! Switching between editing modes keeps the same height for the picture.
use super::*;

pub(super) fn action(id: &str, title: &str, icon: Option<&str>) -> gtk::Button {
    let button = match icon {
        Some(name) => ui::icon_button(name, tr(title)),
        None => ui::button(tr(title), "secondary"),
    };
    button.set_widget_name(&format!("lumen-image-{id}"));
    button.set_size_request(34, 34);
    button
}

fn drawing_tools(editor: &Rc<Editor>) -> gtk::Box {
    let row = ui::hbox(2);
    row.style_context().add_class("pref-segments");
    row.style_context().add_class("lumen-pen-tools");
    let first = gtk::RadioButton::new();
    for (tool, id, name) in [
        (Tool::Freehand, "freehand", "Freehand"),
        (Tool::Arrow, "arrow", "Arrow"),
        (Tool::Rectangle, "rectangle", "Rectangle"),
    ] {
        let button = if tool == Tool::Freehand {
            first.clone()
        } else {
            gtk::RadioButton::from_widget(&first)
        };
        button.set_mode(false);
        button.set_size_request(34, 34);
        button.set_widget_name(&format!("lumen-image-{id}"));
        button.set_tooltip_text(Some(tr(name)));
        ui::accessible_name(&button, tr(name));
        let icon = gtk::DrawingArea::new();
        icon.set_size_request(20, 20);
        icon.set_valign(gtk::Align::Center);
        icon.set_halign(gtk::Align::Center);
        icon.set_has_window(false);
        icon.connect_draw(move |icon, cr| {
            let color = icon.style_context().color(icon.state_flags());
            let points = match tool {
                Tool::Freehand => vec![
                    (2., 14.),
                    (5., 9.),
                    (8., 6.),
                    (9., 6.),
                    (9., 8.),
                    (7., 14.),
                    (8., 15.),
                    (11., 12.),
                    (13., 11.),
                    (14., 14.),
                    (16., 14.),
                    (18., 12.),
                ],
                Tool::Arrow => vec![(3., 17.), (17., 3.)],
                Tool::Rectangle => vec![(2., 4.), (18., 16.)],
            };
            let glyph = Stroke {
                tool,
                color: [color.red(), color.green(), color.blue()],
                width: 1.8,
                points,
            };
            let _ = glyph.draw(cr);
            glib::Propagation::Proceed
        });
        button.add(&icon);
        button.connect_toggled(glib::clone!(@weak editor => move |button| {
            if button.is_active() { editor.tool.set(tool); }
        }));
        row.add(&button);
    }
    first.set_active(true);
    row
}

impl Editor {
    pub fn new(
        window: &gtk::Window,
        canvas: &Rc<Canvas>,
        resolution: &gtk::Label,
        path: PathBuf,
        origin: Origin,
        source: Image,
        token: Cancel,
    ) -> Rc<Self> {
        let capture = !matches!(origin, Origin::File(_));
        let attachment = matches!(origin, Origin::Attachment(_));
        let (copy, save) = if capture {
            let save = if attachment {
                action("attach", "Use Image", None)
            } else {
                action("save-as", "Save As…", None)
            };
            save.style_context().remove_class("secondary");
            save.style_context().add_class("primary");
            (action("clipboard", "Copy", None), save)
        } else {
            (
                action("save-as", "Save As…", None),
                action("save", "Save", None),
            )
        };
        let studio = if capture {
            studio::Options::load()
        } else {
            studio::Options::default()
        };
        let hint = ui::paragraph("", "caption");
        hint.set_widget_name("studio-selection-hint");
        hint.set_margin_start(14);
        hint.set_margin_end(14);
        hint.set_margin_bottom(10);
        hint.set_no_show_all(true);
        let editor = Rc::new(Self {
            window: window.downgrade(),
            canvas: canvas.clone(),
            path,
            origin,
            plan: RefCell::new(Plan::new(&source)),
            source,
            mode: Cell::new(Mode::Pan),
            tool: Cell::new(Tool::Freehand),
            pointer: Cell::default(),
            pending: RefCell::default(),
            selection: Cell::default(),
            highlight: Cell::new(studio.highlight),
            language: Cell::new(studio.language),
            return_to: glib::WeakRef::new(),
            hint,
            controls: gtk::Stack::new(),
            resolution: resolution.clone(),
            color: Cell::new(color::Rgb::RED),
            width: gtk::SpinButton::with_range(1., 256., 1.),
            undo: action("undo", "Undo (Ctrl+Z)", Some("edit-undo-symbolic")),
            reset: action("reset", "Reset Edits", Some("document-revert-symbolic")),
            save,
            copy,
            busy: Cell::default(),
            token,
        });
        editor
            .controls
            .style_context()
            .add_class("lumen-image-tools");
        editor.controls.set_homogeneous(false);
        let row = ui::hbox(5);
        for (id, title, icon, apply) in [
            (
                "left",
                "Rotate Left",
                "object-rotate-left-symbolic",
                (false, false),
            ),
            (
                "right",
                "Rotate Right",
                "object-rotate-right-symbolic",
                (false, true),
            ),
            (
                "horizontal",
                "Flip Horizontally",
                "object-flip-horizontal-symbolic",
                (true, true),
            ),
            (
                "vertical",
                "Flip Vertically",
                "object-flip-vertical-symbolic",
                (true, false),
            ),
        ] {
            let button = action(id, title, Some(icon));
            button.connect_clicked(glib::clone!(@weak editor => move |_| {
                let mut plan = editor.plan.borrow_mut();
                let region = plan.region;
                plan.set(if apply.0 { region.flip(apply.1) } else { region.rotate(apply.1) });
                drop(plan);
                editor.update(true);
            }));
            row.add(&button);
        }
        let crop = action("crop", "Crop", None);
        let draw = action("draw", "Draw", None);
        crop.set_tooltip_text(Some(tr(
            "Drag to select a crop or use Set Bounds for exact pixels.",
        )));
        draw.set_tooltip_text(Some(tr(
            "Drag on the image to draw. Choose Done to pan again.",
        )));
        crop.connect_clicked(glib::clone!(@weak editor => move |_| editor.mode(Mode::Crop)));
        draw.connect_clicked(glib::clone!(@weak editor => move |_| editor.mode(Mode::Draw)));
        if !capture {
            row.add(&crop);
            row.add(&draw);
        }
        row.add(&editor.undo);
        row.add(&editor.reset);
        if capture {
            editor.studio_actions(&draw, &crop, &row);
        } else {
            editor.controls.add_named(&row, "pan");
        }
        let row = ui::hbox(6);
        editor.width.set_widget_name("lumen-image-width");
        editor.width.set_value(
            (editor.source.width.max(editor.source.height) as f64 / 200.)
                .clamp(2., 48.)
                .round(),
        );
        editor.width.set_width_chars(3);
        editor.width.set_numeric(true);
        editor.width.set_alignment(0.5);
        editor
            .width
            .set_tooltip_text(Some(tr("Brush Width in Pixels")));
        ui::accessible_name(&editor.width, tr("Brush Width in Pixels"));
        row.add(&drawing_tools(&editor));
        row.add(&color::button(&editor));
        let width = ui::label(tr("Width"), "caption");
        width.set_widget_name("lumen-image-width-caption");
        width.set_no_show_all(true);
        row.add(&width);
        // A native window can include different decoration margins after a
        // fullscreen transition. The canvas is always the true content width.
        canvas
            .area
            .connect_size_allocate(glib::clone!(@weak width => move |_, area| {
                width.set_visible(area.width() >= 580);
            }));
        row.add(&editor.width);
        row.add(&ui::label("px", "caption"));
        let done = action("done", "Done", None);
        done.connect_clicked(glib::clone!(@weak editor => move |_| editor.mode(Mode::Pan)));
        let undo = action("undo-stroke", "Undo (Ctrl+Z)", Some("edit-undo-symbolic"));
        undo.connect_clicked(glib::clone!(@weak editor => move |_| editor.undo()));
        editor
            .undo
            .bind_property("sensitive", &undo, "sensitive")
            .sync_create()
            .build();
        row.add(&undo);
        row.pack_end(&done, false, false, 0);
        editor.controls.add_named(&row, "draw");
        let row = ui::hbox(6);
        let bounds = action("bounds", "Set Bounds…", None);
        bounds.connect_clicked(glib::clone!(@weak editor => move |_| editor.bounds()));
        let apply = action("apply", "Apply Crop", None);
        apply.connect_clicked(glib::clone!(@weak editor => move |_| editor.apply()));
        let cancel = action("cancel", "Cancel", None);
        cancel.connect_clicked(glib::clone!(@weak editor => move |_| editor.mode(Mode::Pan)));
        row.add(&bounds);
        row.pack_end(&apply, false, false, 0);
        row.pack_end(&cancel, false, false, 0);
        editor.controls.add_named(&row, "crop");

        editor
            .undo
            .connect_clicked(glib::clone!(@weak editor => move |_| editor.undo()));
        editor
            .reset
            .connect_clicked(glib::clone!(@weak editor => move |_| {
                editor.plan.borrow_mut().reset(&editor.source);
                editor.update(true);
            }));
        let copy_hint = if attachment {
            editor
                .save
                .set_tooltip_text(Some(tr("Use the edited image in the local report")));
            ""
        } else if capture {
            editor.save.set_tooltip_text(Some(tr("Save As (Ctrl+S)")));
            "Copy Image (Ctrl+C)"
        } else if editor.still_copy() {
            editor.copy.style_context().remove_class("secondary");
            editor.copy.style_context().add_class("primary");
            "Save As (Ctrl+S)"
        } else {
            editor.save.set_tooltip_text(Some(tr("Save (Ctrl+S)")));
            "Save As (Ctrl+Shift+S)"
        };
        editor.copy.set_tooltip_text(Some(tr(copy_hint)));
        editor
            .save
            .connect_clicked(glib::clone!(@weak editor => move |_| {
                if attachment { editor.attach(); } else { editor.save(false); }
            }));
        editor
            .copy
            .connect_clicked(glib::clone!(@weak editor => move |_| {
                if capture { editor.copy_to_clipboard(); } else { editor.save(true); }
            }));
        canvas
            .area
            .add_events(gdk::EventMask::POINTER_MOTION_MASK | gdk::EventMask::LEAVE_NOTIFY_MASK);
        canvas.area.connect_motion_notify_event(
            glib::clone!(@weak editor => @default-return glib::Propagation::Proceed, move |_, event| {
                editor.hover(Some(event.position()));
                glib::Propagation::Proceed
            }),
        );
        canvas.area.connect_leave_notify_event(
            glib::clone!(@weak editor => @default-return glib::Propagation::Proceed, move |_, _| {
                editor.hover(None);
                glib::Propagation::Proceed
            }),
        );
        editor
    }
}
