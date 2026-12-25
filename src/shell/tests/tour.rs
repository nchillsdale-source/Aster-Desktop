//! Optional local demo export. Feed frames from our own disposable GTK window
//! to the video encoder. This never records the host display or microphone.
use super::*;
use std::{
    io::Write,
    process::{Command, Stdio},
};

/// Use normal settings, saved only in the temporary test profile. Keep
/// enough room on the right to read the assistant alongside the terminal.
pub(super) fn prepare() {
    assert_eq!(
        env::var("XDG_CONFIG_HOME").as_deref(),
        Ok("/case/fixture/config")
    );
    env::set_var("PS1", "$ ");
    crate::config::save(
        "terminal",
        &serde_json::json!({
            "width": 61, "height": 47, "horizontal": 4, "vertical": 40
        }),
    )
    .unwrap();
    crate::config::save(
        "terminal-appearance",
        &serde_json::json!({
            "font_size": 12, "opacity": 91
        }),
    )
    .unwrap();
    crate::config::save("assistant-window", &serde_json::json!({ "width": 556 })).unwrap();
    // This file is a fixed, reviewed fixture. No chat response is ever
    // piped to a terminal or used as input to the compiler.
    std::fs::write(
        glib::home_dir().join("sum_even.rs"),
        include_str!("iterator.rs"),
    )
    .unwrap();
}

/// Both walkthroughs stream the shell's own Cairo frames to FFmpeg.
/// The sandbox exposes only the test results directory for video output.
pub(super) fn encoder(shell: &Shell, name: &str, fps: u32) -> std::process::Child {
    let (width, height) = (
        shell.window.allocated_width(),
        shell.window.allocated_height(),
    );
    let output = format!(
        "/case/results/{}-{name}.mp4",
        env::var("ASTER_TEST_COMPOSITOR").unwrap()
    );
    Command::new("ffmpeg")
        .args([
            "-loglevel",
            "error",
            "-nostdin",
            "-y",
            "-f",
            "rawvideo",
            "-pixel_format",
            "bgr0",
            "-video_size",
            &format!("{width}x{height}"),
            "-framerate",
            &fps.to_string(),
            "-i",
            "pipe:0",
            "-an",
            "-c:v",
            "libopenh264",
            "-b:v",
            "4500k",
            "-g",
            &fps.to_string(),
            "-pix_fmt",
            "yuv420p",
            "-threads",
            "3",
            "-movflags",
            "+faststart",
            &output,
        ])
        .stdin(Stdio::piped())
        .spawn()
        .unwrap()
}

pub(super) fn record(shell: &Rc<Shell>) {
    assert_eq!(env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    assert_eq!(
        env::var("ASTER_TEST_OUTPUT").as_deref(),
        Ok("/case/results")
    );
    let note = all_widgets(shell)
        .into_iter()
        .find_map(|w| w.downcast::<gtk::TextView>().ok())
        .unwrap();
    note.buffer()
        .unwrap()
        .set_text("Rust practice\nSum even numbers in a slice.\nCheck empty and odd inputs.");
    let mut encoder = encoder(shell, "tour", 60);
    let mut stream = encoder.stdin.take().unwrap();
    let mut capture = |seconds: f64| {
        let start = Instant::now();
        for index in 1..=(seconds * 60.).round() as u32 {
            let target = Duration::from_secs_f64(f64::from(index) / 60.);
            let wait = target.saturating_sub(start.elapsed());
            pump(wait.as_millis().max(1) as u64);
            let mut image = draw_shell(shell);
            stream.write_all(&image.data().unwrap()).unwrap();
        }
    };
    capture(1.35);
    shell.show(Page::Taskbar);
    capture(1.1);
    click(shell, "Dock");
    capture(1.3);
    click(shell, "Done");
    capture(0.45);
    screenshot(shell, "tour-dock");
    click(shell, "Calendar");
    capture(0.7);
    let clip = all_widgets(shell)
        .into_iter()
        .find(|w| w.tooltip_text().as_deref() == Some("Clipboard history · Ctrl+Shift+V"))
        .unwrap();
    for (kind, signal, hold) in [
        (gdk::EventType::EnterNotify, "enter-notify-event", 1.2),
        (gdk::EventType::LeaveNotify, "leave-notify-event", 0.25),
    ] {
        let event = gdk::Event::new(kind)
            .downcast::<gdk::EventCrossing>()
            .unwrap();
        let _ = clip.emit_by_name::<bool>(signal, &[&*event]);
        capture(hold);
    }
    shell.close();
    click(shell, "Widgets");
    capture(0.9);
    click(shell, "Change wallpaper");
    capture(0.7);
    click(shell, "Northlight");
    capture(1.6);
    click(shell, "Done");
    capture(1.6);
    screenshot(shell, "tour-canvas");
    press(shell, Mod::SUPER_MASK, key::a);
    capture(0.5);
    let entry = shell
        .controls()
        .focused_widget()
        .unwrap()
        .downcast::<gtk::Entry>()
        .unwrap();
    for query in ["k", "ko", "kon"] {
        entry.set_text(query);
        entry.set_position(-1);
        capture(0.25);
    }
    capture(0.85);
    screenshot(shell, "tour-search");
    shell.close();
    shell.assistant.sample(
        "How do I sum only the even numbers in a Rust slice?",
        r#"## Sum the even values

Use `filter` to keep the even numbers, then add them up with `sum`.

```rust
fn sum_even(numbers: &[i32]) -> i32 {
    numbers.iter().filter(|n| *n % 2 == 0).sum()
}
```

1. `iter()` borrows the values in the slice.
2. `filter` keeps numbers divisible by two.
3. `sum()` returns an **i32**. An empty iterator sums to zero.

### Three cases to check

| Input | Expected result |
| --- | --- |
| `[1, 2, 3, 4]` | 6 |
| `[1, 3, 5]` | 0 |
| `[]` | 0 |
"#,
    );
    shell.show(Page::Assistant);
    capture(2.7);
    screenshot(shell, "tour-assistant");
    click(shell, "Expand assistant");
    capture(1.4);
    click(shell, "Restore assistant size");
    capture(0.7);
    shell.close();

    // Show the developer checking the example in a second terminal tab.
    // These literal commands and the source fixture are test inputs.
    shell.terminal();
    capture(0.55);
    press(shell, Mod::CONTROL_MASK | Mod::SHIFT_MASK, key::t);
    capture(0.3);
    shell.terminal.tour_command("head -3 sum_even.rs\n");
    capture(0.6);
    shell
        .terminal
        .tour_command("rustc --test sum_even.rs -o checks && ./checks --color always\n");
    capture(2.);
    let output = shell.terminal.tour_output();
    assert!(
        output.contains("3 passed"),
        "Rust demo did not pass: {output}"
    );
    screenshot(shell, "tour-terminal");
    shell.show(Page::Assistant);
    capture(3.6);
    screenshot(shell, "tour-workspace");
    shell.close();
    shell.terminal();
    capture(1.3);
    drop(stream);
    assert!(encoder.wait().unwrap().success());
    shell.window.close();
    pump(90);
    if opened(shell) == Some(Page::Quit) {
        click(shell, "Close Aster");
    }
}
