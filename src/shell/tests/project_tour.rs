//! Optional project workflow recording for `scripts/test-wayland project-tour`.
//! GTK supplies every screen. Cairo adds chapter titles and a pointer because
//! the compositor cursor is not part of a widget's drawing surface. Its tip
//! follows the same mapped controls that receive the test's actions.
use super::{
    agent_center::{body, compose, fixture, EXAMPLE, PROMPT},
    local_mcp::Client,
    *,
};
use std::{fs, io::Write, process::ChildStdin};

const FPS: u32 = 30;
type Point = (f64, f64);

struct Recording<'a> {
    shell: &'a Shell,
    stream: ChildStdin,
    position: Point,
    caption: &'static str,
    frame: u32,
}

impl Recording<'_> {
    // Frames, rather than wall-clock timestamps, determine the edit. A busy
    // encoder may slow the test, but never cuts a reading interval short.
    fn frames(&mut self, count: u32, destination: Point, pulse: bool) {
        let start = Instant::now();
        let (x, y) = self.position;
        for i in 1..=count {
            let target = Duration::from_secs_f64(f64::from(i) / f64::from(FPS));
            pump(target.saturating_sub(start.elapsed()).as_millis().max(1) as u64);
            let t = f64::from(i) / f64::from(count);
            let ease = t * t * (3. - 2. * t);
            let mut image = draw_shell(self.shell);
            let cr = cairo::Context::new(&image).unwrap();
            if !self.caption.is_empty() {
                chapter(&cr, f64::from(image.width()) / 2., self.caption);
            }
            self.position = (
                x + (destination.0 - x) * ease,
                y + (destination.1 - y) * ease,
            );
            pointer(&cr, self.position, if pulse { t } else { 0. });
            drop(cr);
            self.stream.write_all(&image.data().unwrap()).unwrap();
        }
        self.frame += count;
    }

    fn hold(&mut self, count: u32) {
        self.frames(count, self.position, false);
    }

    fn title(&mut self, title: &'static str) {
        println!("{:.2}s  {title}", f64::from(self.frame) / f64::from(FPS));
        self.caption = title;
    }

    fn aim(&mut self, widget: &gtk::Widget) {
        assert!(widget.is_mapped() && widget.is_sensitive());
        let top = widget.toplevel().unwrap();
        let width = widget.allocated_width();
        let x = if widget.is::<gtk::CheckButton>() {
            10
        } else if width > 240 {
            140
        } else {
            width / 2
        };
        let (x, mut y) = widget
            .translate_coordinates(&top, x, widget.allocated_height() / 2)
            .unwrap();
        // COSMIC places the bottom panel on a separate layer surface.
        if let Some(layers) = &self.shell.layers {
            if top == layers.panel && !self.shell.taskbar().top() {
                y += self.shell.window.allocated_height() - layers.panel.allocated_height();
            }
        }
        self.frames(11, (f64::from(x), f64::from(y)), false);
        self.frames(4, self.position, true);
    }

    fn click(&mut self, name: &str) {
        let target = button(self.shell, name);
        self.aim(target.upcast_ref());
        target.clicked();
        pump(65);
    }

    fn enable(&mut self, name: &str) {
        let control = named(self.shell, name)
            .unwrap()
            .downcast::<gtk::Switch>()
            .unwrap();
        assert!(!control.is_active());
        self.aim(control.upcast_ref());
        control.set_active(true);
        pump(75);
    }
}

/// The caption occupies the gap above the tallest popup. The dark outline
/// keeps it readable against both the dusk and night wallpaper palettes.
fn chapter(cr: &cairo::Context, center: f64, text: &str) {
    cr.select_font_face("Inter", cairo::FontSlant::Normal, cairo::FontWeight::Bold);
    cr.set_font_size(17.);
    let width = cr.text_extents(text).unwrap().x_advance().ceil();
    let x = (center - width / 2.).round();
    cr.set_line_cap(cairo::LineCap::Round);
    cr.move_to(x, 34.);
    cr.line_to(x + width, 34.);
    cr.set_line_width(40.);
    cr.set_source_rgba(0.04, 0.05, 0.09, 0.9);
    cr.stroke().unwrap();
    cr.set_source_rgb(1., 0.78, 0.66);
    cr.move_to(x, 40.);
    cr.show_text(text).unwrap();
}

fn pointer(cr: &cairo::Context, (x, y): Point, pulse: f64) {
    cr.translate(x, y);
    if pulse > 0. {
        cr.arc(0., 0., 5. + 16. * pulse, 0., std::f64::consts::TAU);
        cr.set_source_rgba(1., 0.67, 0.50, 1. - pulse * 0.65);
        cr.set_line_width(3.);
        cr.stroke().unwrap();
    }
    cr.move_to(0., 0.);
    for (x, y) in [
        (1., 22.),
        (6., 17.),
        (10., 26.),
        (15., 24.),
        (11., 15.),
        (19., 15.),
    ] {
        cr.line_to(x, y);
    }
    cr.close_path();
    cr.set_line_join(cairo::LineJoin::Round);
    cr.set_source_rgb(1., 1., 1.);
    cr.fill_preserve().unwrap();
    cr.set_source_rgb(0.03, 0.04, 0.08);
    cr.set_line_width(1.8);
    cr.stroke().unwrap();
}

pub(super) fn record(shell: &Rc<Shell>, dir: &Path) {
    assert_eq!(env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    assert_eq!(
        env::var("ASTER_TEST_OUTPUT").as_deref(),
        Ok("/case/results")
    );
    let projects = dir.parent().unwrap();
    for name in ["Model Lab", "Benchmarks", "Dataset Tools"] {
        let folder = projects.join(name);
        fs::create_dir_all(&folder).unwrap();
        shell.open_project(&folder, name).unwrap();
    }
    // Give the opening workspace a distinct wallpaper and a saved note.
    // The final switch should restore both while retaining the global Dock.
    let previous = shell.project().id;
    click(shell, "Widgets");
    click(shell, "Change Wallpaper");
    click(shell, "Night");
    click(shell, "Done");
    let note = all_widgets(shell)
        .into_iter()
        .find_map(|w| w.downcast::<gtk::TextView>().ok())
        .unwrap();
    note.buffer()
        .unwrap()
        .set_text("Dataset Tools\nCheck the validation split.\nCompare training runs.");
    until("workspace notification", || {
        !shell.toast.upgrade().is_some_and(|w| w.is_mapped())
    });

    let mut encoder = tour::encoder(shell, "project-tour", FPS);
    let mut film = Recording {
        shell,
        stream: encoder.stdin.take().unwrap(),
        position: (586., 570.),
        caption: "",
        frame: 0,
    };

    film.title(concat!("Aster Desktop   ·   ", env!("CARGO_PKG_VERSION")));
    film.hold(32);
    film.click("Projects");
    film.title("Open a project folder");
    film.hold(24);
    film.click("workspace-open-folder");
    let path = named(shell, "workspace-path")
        .unwrap()
        .downcast::<gtk::Entry>()
        .unwrap();
    path.set_text("~/Projects");
    path.set_position(-1);
    film.hold(16);
    film.click("workspace-browse");
    let picker = all_widgets(shell)
        .into_iter()
        .find_map(|w| w.downcast::<gtk::FileChooserWidget>().ok())
        .unwrap();
    until("project folders", || {
        picker.current_folder().as_deref() == Some(projects)
    });
    film.hold(10);
    assert!(picker.set_filename(dir));
    until("selected project", || {
        picker.filename().as_deref() == Some(dir)
    });
    // GTK owns the file browser's tree. When its selected row is
    // exposed, use the actual cell position instead of a fixed row number.
    let row = tree(&picker).into_iter().find_map(|item| {
        let view = item.downcast::<gtk::TreeView>().ok()?;
        if !view.is_mapped() || view.model().is_none() {
            return None;
        }
        let (rows, _) = view.selection().selected_rows();
        let cell = view.cell_area(Some(rows.first()?), view.column(0).as_ref());
        let (x, y) = view.convert_bin_window_to_widget_coords(115, cell.y() + cell.height() / 2);
        view.translate_coordinates(&view.toplevel()?, x, y)
    });
    if let Some((x, y)) = row {
        film.frames(11, (f64::from(x), f64::from(y)), false);
    } else {
        film.hold(11);
    }
    film.hold(14);
    film.click("picker-accept");
    assert_eq!(path.text().as_str(), dir.to_str().unwrap());
    let name = named(shell, "workspace-name")
        .unwrap()
        .downcast::<gtk::Entry>()
        .unwrap();
    name.grab_focus();
    for part in ["Iterator", "Iterator Lab"] {
        name.set_text(part);
        name.set_position(-1);
        film.hold(10);
    }
    film.click("workspace-open");
    assert_eq!(shell.project().name, "Iterator Lab");
    let id = shell.project().id;
    film.hold(20);

    film.title("Choose what the agent can see");
    film.click("Agents");
    compose(shell, "");
    film.hold(16);
    film.click("Workspace Permissions");
    film.hold(27);
    film.click("workspace-files");
    film.hold(15);
    film.click("workspace-save");
    assert!(shell.project().access.files && !shell.project().access.keep_results);
    film.hold(10);
    film.click("Reviewer");
    let prompt = text_buffer(shell, "agent-prompt");
    for (i, c) in PROMPT.char_indices() {
        prompt.set_text(&PROMPT[..i + c.len_utf8()]);
        film.hold(1);
    }
    film.hold(10);

    film.title("Preview and attach one file");
    film.click("Project Overview");
    until("offline overview", || {
        named(shell, "agent-overview").is_some()
    });
    assert!(text_content(shell, "agent-overview").contains("src/lib.rs"));
    film.hold(48);
    film.click("Choose File");
    film.hold(16);
    film.click("agent-file-src/lib.rs");
    until("preview", || named(shell, "agent-preview").is_some());
    assert_eq!(text_content(shell, "agent-preview"), EXAMPLE);
    film.hold(40);
    film.click("Attach File");
    film.hold(20);
    film.click("Review Task");
    film.title("Review the prompt and code");
    let approved = text_content(shell, "agent-request");
    assert!(approved.contains(PROMPT) && approved.ends_with(EXAMPLE));
    assert!(!fixture("chat-1.json").exists());
    film.hold(66);

    // Hold the loopback response just long enough to see the real running
    // state. Compare the request at the HTTP boundary with the GTK preview.
    fs::write(fixture("pause-1"), "").unwrap();
    film.click("Run Task");
    assert_eq!(body(1)["messages"][1]["content"], approved);
    film.title("Code review   ·   Sample model reply");
    film.hold(20);
    fs::remove_file(fixture("pause-1")).unwrap();
    until("model result", || named(shell, "agent-answer").is_some());
    assert_eq!(shell.job_count(id), 0);
    film.hold(90);

    film.title("Connect a local MCP client");
    film.click("Local MCP");
    film.hold(18);
    film.enable("Enable Local MCP");
    film.hold(24);
    film.enable("Allow Desktop Requests");
    film.hold(20);
    let mut client = Client::new(shell.nested);
    client.call(1, "aster_set_panel", serde_json::json!({"setting":"dock"}));
    until("MCP request", || shell.bridge.waiting());
    assert_eq!(shell.panel_status()["layout"], "taskbar");
    film.title("Approve one change to the desktop");
    film.hold(62);
    film.click("Approve Once");
    assert!(client.result(1, true).contains("Dock"));
    assert_eq!(shell.panel_status()["layout"], "dock");
    film.hold(28);

    film.title("Switch back to your workspace");
    film.click("Projects");
    film.hold(30);
    film.click(&format!("workspace-switch-{previous}"));
    assert_eq!(shell.project().id, previous);
    film.hold(37);
    film.title("");
    film.hold(21);
    drop(film);
    assert!(encoder.wait().unwrap().success());
    shell.window.close();
    pump(100);
}
