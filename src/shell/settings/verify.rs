//! Settings only asks the trusted local helper to verify. The terminal
//! preview is explicit and unprivileged. No package changes happen here.
use crate::{
    locale::tr,
    ui::{self, preferences::form},
};
use glib::clone;
use gtk::prelude::*;
use std::{
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

// Pin the primary key independently of the RPM, its directory and its
// certificate. Subkeys may rotate. The verification helper enforces the pin.
const BETA_PIN: &str = "BE68 205C 2C3D 8CCC DD91 F3C7 FFDA 4609 9652 0F13";
const BAD_PATH: &str = "Choose two local files or enter their full paths.";
const BAD_PIN: &str = "Enter the full primary fingerprint, 40 or 64 hexadecimal characters.";
const UNAVAILABLE: &str = "The Aster verification tool is unavailable. Check the installation.";
const FAILED: &str =
    "Verification failed. Check the package, public key and fingerprint. Do not install this file.";
const PREVIEWS: [(&str, &str); 3] = [
    ("upgrade", "Upgrade"),
    ("rollback", "Roll Back"),
    ("install", "First Install"),
];

/// Installed and source builds share the dist/ layout. Cargo places the
/// executable one level deeper. Never look in the working directory or PATH.
fn app_root(exe: &Path) -> Option<&Path> {
    if !exe.is_absolute() || exe.file_name()? != "aster-desktop" {
        return None;
    }
    let bin = exe.parent()?;
    let base = match bin.file_name()?.to_str()? {
        "dist" => bin.parent()?,
        "debug" | "release" if bin.parent()?.file_name()? == "target" => bin.parent()?.parent()?,
        _ => return None,
    };
    Some(base)
}

fn helper(exe: &Path) -> Option<PathBuf> {
    Some(app_root(exe)?.join("scripts/update-session"))
}

fn beta_key(exe: &Path) -> Option<String> {
    path(
        app_root(exe)?
            .join("assets/aster-prerelease.asc")
            .to_str()?,
    )
}

fn path(text: &str) -> Option<String> {
    let file = match text.strip_prefix("~/") {
        Some(name) => glib::home_dir().join(name.trim_start_matches('/')),
        None => PathBuf::from(text),
    };
    // Keep the copied command on one line in the same reading direction
    // the user reviewed. Quoting protects syntax, not rendering.
    let value = file.to_str()?;
    (file.is_absolute() && !value.chars().any(crate::text::invisible)).then(|| value.to_owned())
}

struct Request {
    tool: String,
    pin: String,
    key: String,
    package: String,
}

impl Request {
    fn new(exe: &Path, package: &str, key: &str, pin: &str) -> Result<Self, &'static str> {
        let package = path(package).ok_or(BAD_PATH)?;
        let key = path(key).filter(|p| *p != package).ok_or(BAD_PATH)?;
        let pin = pin.replace(' ', "").to_ascii_lowercase();
        if !matches!(pin.len(), 40 | 64) || !pin.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(BAD_PIN);
        }
        let tool = helper(exe)
            .and_then(|p| path(p.to_str()?))
            .ok_or(UNAVAILABLE)?;
        Ok(Self {
            tool,
            pin,
            key,
            package,
        })
    }

    fn verify(&self) -> Result<String, &'static str> {
        // Selection can be on a slow drive. Bound the whole child process
        // group and capture only the helper's short success message. RPM
        // diagnostics may contain arbitrary file contents and stay private.
        let mut child = Command::new("/usr/bin/timeout")
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("LC_ALL", "C")
            .current_dir("/")
            .args([
                "--kill-after=2s",
                "30s",
                &self.tool,
                "verify",
                &self.pin,
                &self.key,
                &self.package,
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| UNAVAILABLE)?;
        let mut bytes = Vec::new();
        let read = child
            .stdout
            .take()
            .unwrap()
            .take(512)
            .read_to_end(&mut bytes);
        let result = child.wait().map_err(|_| FAILED)?;
        match result.code() {
            Some(0) if read.is_ok() => validated_version(&bytes, &self.pin).ok_or(FAILED),
            Some(124 | 137) => {
                Err("Verification timed out. Copy both files to a local folder and try again.")
            }
            Some(125..=127) => Err(UNAVAILABLE),
            _ => Err(FAILED),
        }
    }

    fn preview(&self, index: u32) -> String {
        let action = PREVIEWS[index as usize].0;
        let quote = |word: &str| glib::shell_quote(word).into_string().unwrap();
        format!(
            "{} {} {} {} {}",
            quote(&self.tool),
            action,
            self.pin,
            quote(&self.key),
            quote(&self.package)
        )
    }
}

/// Require the exact success record and independently match the pin before
/// displaying the version. Reject extra lines, escapes and markup.
fn validated_version(output: &[u8], pin: &str) -> Option<String> {
    let version = std::str::from_utf8(output)
        .ok()?
        .strip_prefix("Verified aster-desktop.x86_64  ")?
        .strip_suffix(&format!("\nPinned key  {pin}\n"))?;
    let (epoch, rest) = version.split_once(':')?;
    let (number, release) = rest.strip_suffix(".fc45")?.split_once('-')?;
    let valid = |s: &str| {
        !s.is_empty()
            && s.bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"._+~^".contains(&c))
    };
    (version.len() <= 160
        && !epoch.is_empty()
        && epoch.bytes().all(|c| c.is_ascii_digit())
        && valid(number)
        && valid(release))
    .then(|| version.to_owned())
}

fn field(form: &gtk::Box, name: &str, label: &str, hint: &str) -> (gtk::Entry, gtk::Box) {
    let entry = gtk::Entry::new();
    entry.set_widget_name(name);
    entry.set_width_chars(12);
    entry.set_placeholder_text(Some(hint));
    if let Some(info) = entry.accessible() {
        info.set_name(tr(label));
    }
    let caption = ui::paragraph(tr(label), "pref-caption");
    caption.set_mnemonic_widget(Some(&entry));
    form.add(&caption);
    let row = form::row();
    row.pack_start(&entry, true, true, 0);
    form.add(&row);
    (entry, row)
}

fn file(
    stack: &gtk::Stack,
    form: &gtk::Box,
    status: &gtk::Label,
    name: &str,
    label: &str,
    hint: &str,
    patterns: &'static [&'static str],
) -> gtk::Entry {
    let (entry, row) = field(form, name, label, hint);
    let browse = form::action(&format!("{name}-browse"), "Browse…", false);
    if let Some(info) = browse.accessible() {
        info.set_name(&format!("{} · {}", tr("Browse…"), tr(label)));
    }
    row.add(&browse);
    let title = if name == "update-package" {
        tr("Choose an Aster RPM")
    } else {
        tr("Choose a Public Key")
    };
    browse.connect_clicked(clone!(@weak stack, @weak entry, @weak status => move |button| {
        if !button.is_mapped() || !button.is_sensitive() { return; }
        let initial = path(&entry.text())
            .and_then(|name| Path::new(&name).parent().map(Path::to_owned))
            .or_else(|| glib::user_special_dir(glib::UserDirectory::Downloads))
            .unwrap_or_else(glib::home_dir);
        let picker = ui::picker::browser(ui::picker::Kind::LocalFile { title, patterns }, initial,
            clone!(@weak stack, @weak entry, @weak status => move |choice| {
                let Some(picker) = stack.child_by_name("pick") else { return; };
                stack.set_visible_child_name("form");
                stack.remove(&picker);
                if let Some(value) = choice {
                    if let Some(text) = value.to_str().and_then(path) {
                        entry.set_text(&text);
                    } else {
                        entry.set_text("");
                        status.set_text(tr(BAD_PATH));
                    }
                }
                entry.grab_focus();
            }));
        stack.add_named(&picker, "pick");
        picker.show_all();
        stack.set_visible_child_name("pick");
    }));
    entry
}

fn preview(request: Request) -> gtk::Box {
    let details = ui::vbox(8);
    // Keep both actions reachable with large text and long translations.
    let row = form::row();
    let action = gtk::ComboBoxText::new();
    action.set_widget_name("update-action");
    for (_, caption) in PREVIEWS {
        action.append_text(tr(caption));
    }
    action.set_active(Some(0));
    if let Some(info) = action.accessible() {
        info.set_name(tr("Preview Action"));
    }
    let copy = form::action("update-copy", "Copy Preview", false);
    row.pack_start(&action, true, true, 0);
    row.add(&copy);
    let command = gtk::Entry::new();
    command.set_widget_name("update-command");
    command.set_width_chars(12);
    command.set_editable(false);
    command.set_text(&request.preview(0));
    if let Some(info) = command.accessible() {
        info.set_name(tr("Preview Command"));
    }
    action.connect_changed(clone!(@weak command, @weak copy => move |combo| {
        if let Some(index) = combo.active() {
            command.set_text(&request.preview(index));
            copy.set_label(tr("Copy Preview"));
        }
    }));
    copy.connect_clicked(clone!(@weak command => move |button| {
        if !button.is_mapped() || !button.is_sensitive() { return; }
        button.clipboard(&gdk::SELECTION_CLIPBOARD).set_text(&command.text());
        button.set_label(tr("Copied"));
    }));
    details.add(&ui::paragraph(tr("Run this command in a terminal to recheck the files and preview dependencies. It installs nothing."), "pref-help"));
    details.add(&row);
    details.add(&command);
    details
}

pub(super) fn panel() -> gtk::Widget {
    panel_for(std::env::current_exe().ok())
}

fn panel_for(exe: Option<PathBuf>) -> gtk::Widget {
    let stack = gtk::Stack::new();
    stack.set_homogeneous(false);
    let card = ui::preferences::group(tr("Verify a Local Package"));
    card.add(&ui::paragraph(tr("Choose a signed RPM. For Aster betas, use the key included with this copy of Aster. For another key, confirm its fingerprint separately with the signer."), "pref-help"));
    let form = ui::vbox(6);
    card.add(&form);
    let status = ui::paragraph("", "pref-value");
    status.set_widget_name("update-result");
    if let Some(info) = status.accessible() {
        info.set_role(gtk::atk::Role::Statusbar);
    }
    let package = file(
        &stack,
        &form,
        &status,
        "update-package",
        "Aster Package",
        "~/Downloads/aster-desktop.rpm",
        &["*.[rR][pP][mM]"],
    );
    let beta = form::action("update-beta-key", "Use Aster Beta Key", false);
    form.add(&beta);
    let key = file(
        &stack,
        &form,
        &status,
        "update-key",
        "Public Key",
        "~/Downloads/aster.asc",
        &["*.asc", "*.pgp", "*.gpg", "*.pub"],
    );
    let (pin, _) = field(
        &form,
        "update-pin",
        "Signer Fingerprint",
        tr("40 or 64 hexadecimal characters"),
    );
    if let Some(cert) = exe.as_deref().and_then(beta_key) {
        beta.connect_clicked(clone!(@weak key, @weak pin => move |button| {
            if !button.is_mapped() || !button.is_sensitive() { return; }
            key.set_text(&cert);
            pin.set_text(BETA_PIN);
            pin.grab_focus();
        }));
    } else {
        beta.set_sensitive(false);
    }
    let actions = form::row();
    let verify = form::action("update-verify", "Verify Package", true);
    actions.add(&verify);
    actions.pack_start(&status, true, true, 0);
    // An error can wrap after GTK has scrolled just the button into view.
    // Wait for the enclosing viewport to update its scroll range, then
    // reveal the whole row only if the user is still on Verify.
    actions.connect_size_allocate(clone!(@weak verify, @weak status => move |row, _| {
        if !verify.has_focus() || status.text().is_empty() { return; }
        glib::idle_add_local_once(clone!(@weak row, @weak verify => move || {
            if !row.is_mapped() || !verify.has_focus() { return; }
            let Some(scroll) = row.ancestor(gtk::ScrolledWindow::static_type())
                .and_downcast::<gtk::ScrolledWindow>() else { return; };
            let Some((_, y)) = row.translate_coordinates(&scroll, 0, 0) else { return; };
            let adj = scroll.vadjustment();
            let top = adj.value() + f64::from(y);
            adj.clamp_page(top, top + f64::from(row.allocated_height()).min(adj.page_size()));
        }));
    }));
    card.add(&actions);
    let result = ui::vbox(0);
    card.add(&result);
    stack.add_named(&card, "form");

    // Editing any input clears both the copy action and the busy message.
    // A delayed paste can still arrive after setting a form insensitive.
    for entry in [&package, &key, &pin] {
        entry.connect_changed(clone!(@weak result, @weak status => move |_| {
            super::clear(&result);
            status.set_text("");
        }));
    }
    verify.connect_clicked(clone!(@weak form, @weak status, @weak result, @weak package, @weak key, @weak pin => move |button| {
        if !button.is_mapped() || !button.is_sensitive() { return; }
        super::clear(&result);
        let request = exe.as_deref().ok_or(UNAVAILABLE)
            .and_then(|exe| Request::new(exe, &package.text(), &key.text(), &pin.text()));
        let request = match request {
            Ok(request) => request,
            Err(reason) => { status.set_text(tr(reason)); return; }
        };
        let focused = button.has_focus();
        form.set_sensitive(false);
        button.set_sensitive(false);
        status.set_text(tr("Checking signature…"));
        // Keep only weak references across the wait. Closing Settings
        // discards the result and never keeps a hidden page alive.
        let view = (form.downgrade(), button.downgrade(), status.downgrade(), result.downgrade());
        glib::MainContext::default().spawn_local(async move {
            let outcome = gio::spawn_blocking(move || {
                request.verify().map(|version| (version, request))
            }).await.unwrap_or(Err(FAILED));
            let (Some(form), Some(button), Some(status), Some(result)) =
                (view.0.upgrade(), view.1.upgrade(), view.2.upgrade(), view.3.upgrade()) else { return; };
            form.set_sensitive(true);
            button.set_sensitive(true);
            // Disabling a focused button clears GTK's window focus.
            // Restore it only if nothing else has received focus meanwhile.
            if focused && button.is_mapped() && button.toplevel().and_downcast::<gtk::Window>()
                .is_some_and(|w| w.is_active() && w.focused_widget().is_none())
            {
                button.grab_focus();
            }
            if status.text().is_empty() { return; }
            match outcome {
                Ok((version, request)) => {
                    status.set_text(&format!("{} · {version}", tr("Signature verified")));
                    result.add(&preview(request));
                    result.show_all();
                }
                Err(reason) => status.set_text(tr(reason)),
            }
        });
    }));
    stack.upcast()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        os::unix::fs::PermissionsExt,
        time::{Duration, Instant},
    };

    const PIN: &str = "00112233445566778899aabbccddeeff00112233";
    const EXE: &str = "/usr/libexec/aster-desktop/dist/aster-desktop";

    #[test]
    fn helper_comes_from_installed_or_project_layout() {
        for (name, base) in [
            (EXE, "/usr/libexec/aster-desktop"),
            ("/src/target/debug/aster-desktop", "/src"),
            ("/src/target/release/aster-desktop", "/src"),
            ("/src/dist/aster-desktop", "/src"),
        ] {
            assert_eq!(
                beta_key(Path::new(name)),
                Some(format!("{base}/assets/aster-prerelease.asc"))
            );
            assert_eq!(
                helper(Path::new(name)),
                Some(Path::new(base).join("scripts/update-session"))
            );
        }
        for name in [
            "./dist/aster-desktop",
            "/tmp/aster-desktop",
            "/tmp/debug/aster-desktop",
            "/src/dist/other",
        ] {
            assert!(helper(Path::new(name)).is_none());
            assert!(beta_key(Path::new(name)).is_none());
        }
    }

    #[test]
    fn beta_identity_is_independent_of_the_download() {
        let exe = Path::new(EXE);
        let key = beta_key(exe).unwrap();
        let request = Request::new(exe, "/tmp/aster.rpm", &key, BETA_PIN).unwrap();
        assert_eq!(request.pin, "be68205c2c3d8cccdd91f3c7ffda460996520f13");
        assert!(!request.key.starts_with("/tmp/"));
        assert!(!request.preview(0).contains("--apply"));
        assert!(beta_key(Path::new("/path/with\nnewline/dist/aster-desktop")).is_none());
    }

    #[test]
    fn preview_preserves_spaces_and_quotes_in_literal_local_paths() {
        let rpm = "/tmp/test's $(example) $x.rpm";
        let key = "/tmp/one; two.asc";
        let pin = format!("{} {}", &PIN[..20], &PIN[20..]).to_uppercase();
        let request = Request::new(Path::new(EXE), rpm, key, &pin).unwrap();
        for (index, action) in ["upgrade", "rollback", "install"].iter().enumerate() {
            assert_eq!(
                glib::shell_parse_argv(request.preview(index as u32)).unwrap(),
                [
                    "/usr/libexec/aster-desktop/scripts/update-session",
                    action,
                    PIN,
                    key,
                    rpm
                ]
            );
        }
        for bad in [
            "relative",
            "https://invalid.test",
            "/a\nb",
            "/\u{202e}key",
            "/key",
        ] {
            assert!(Request::new(Path::new(EXE), bad, "/key", PIN).is_err());
        }
        assert!(Request::new(Path::new(EXE), rpm, key, "00112233").is_err());
        assert!(Request::new(Path::new(EXE), rpm, key, &"g".repeat(40)).is_err());
        assert!(Request::new(Path::new(EXE), rpm, key, &"F".repeat(64)).is_ok());
    }

    #[test]
    fn display_requires_one_literal_version_and_the_exact_pin() {
        for version in [
            "<b>0:1</b>-1.fc45",
            "0:1-1.fc44",
            "0:1-1.fc45\nfake",
            "v:1-2.fc45",
            "0:1-.fc45",
            "0:1-2-3.fc45",
        ] {
            let record = format!("Verified aster-desktop.x86_64  {version}\nPinned key  {PIN}\n");
            assert!(validated_version(record.as_bytes(), PIN).is_none());
        }
        let record =
            format!("Verified aster-desktop.x86_64  0:0.10.0~alpha.1-1.fc45\nPinned key  {PIN}\n");
        assert_eq!(
            validated_version(record.as_bytes(), PIN).as_deref(),
            Some("0:0.10.0~alpha.1-1.fc45")
        );
        assert!(validated_version(record.as_bytes(), &"f".repeat(40)).is_none());
        assert!(validated_version(format!("{record}extra").as_bytes(), PIN).is_none());
    }

    // Simulate the tiny helper protocol without touching a package database,
    // invoking GnuPG, loading the user's keyring or using their environment.
    fn fixture(root: &Path) -> PathBuf {
        fs::create_dir(root.join("scripts")).unwrap();
        let tool = root.join("scripts/update-session");
        fs::write(
            &tool,
            r#"#!/usr/bin/bash
set -eu
[[ $# == 4 && $1 == verify && ! -v HOME && ! -v DBUS_SESSION_BUS_ADDRESS && ! -v WAYLAND_DISPLAY ]]
printf 'Verified aster-desktop.x86_64  0:0.10.0~alpha.1-1.fc45\nPinned key  %s\n' "$2"
[[ $3 == '/tmp/test key.asc' && $4 == '/tmp/check.rpm' ]]
"#,
        )
        .unwrap();
        fs::set_permissions(tool, fs::Permissions::from_mode(0o700)).unwrap();
        root.join("dist/aster-desktop")
    }

    #[test]
    fn nonzero_exit_discards_even_a_correct_record() {
        let tmp = tempfile::tempdir().unwrap();
        let exe = fixture(tmp.path());
        let mut request = Request::new(&exe, "/tmp/check.rpm", "/tmp/test key.asc", PIN).unwrap();
        assert!(request.verify().is_ok());
        request.package = "/tmp/other.rpm".into();
        assert_eq!(request.verify(), Err(FAILED));
    }

    fn widget<T: IsA<gtk::Widget>>(root: &gtk::Widget, name: &str) -> Option<T> {
        if name.is_empty() || root.widget_name() == name {
            if let Ok(found) = root.clone().downcast::<T>() {
                return Some(found);
            }
        }
        root.downcast_ref::<gtk::Container>()?
            .children()
            .iter()
            .find_map(|w| widget(w, name))
    }

    fn until(ready: impl Fn() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(4);
        while !ready() {
            assert!(
                Instant::now() < deadline,
                "private Wayland UI did not settle"
            );
            gtk::main_iteration_do(false);
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    #[ignore = "requires scripts/test-wayland with private clipboard and session"]
    fn local_package_compact_spanish() {
        assert_eq!(
            std::env::var("XDG_RUNTIME_DIR").unwrap(),
            "/case/fixture/runtime"
        );
        let tmp = tempfile::tempdir().unwrap();
        std::env::set_var("XDG_CONFIG_HOME", tmp.path());
        gtk::init().unwrap();
        crate::config::save("language", &serde_json::json!({"language":"spanish"})).unwrap();
        crate::locale::initialize();
        crate::install_styles();
        let page = panel_for(Some(fixture(tmp.path())));
        page.set_widget_name("compact-package");
        let css = gtk::CssProvider::new();
        css.load_from_data(b"#compact-package label, #compact-package entry {font-size:28px;}")
            .unwrap();
        let screen = gdk::Screen::default().unwrap();
        gtk::StyleContext::add_provider_for_screen(
            &screen,
            &css,
            gtk::STYLE_PROVIDER_PRIORITY_USER + 1,
        );
        let window = gtk::Window::new(gtk::WindowType::Toplevel);
        let content = ui::vbox(12);
        content.add(&page);
        // Model the next focusable control below verification in Settings.
        let next = gtk::Button::with_label("Safe Mode");
        content.add(&next);
        let view = ui::scroll(&content);
        window.set_default_size(384, 500);
        window.add(&view);
        window.show_all();
        let button = |id| widget::<gtk::Button>(&page, id).unwrap();
        let beta = button("update-beta-key");
        until(|| beta.is_mapped() && beta.allocated_width() > 1);
        assert_eq!(
            beta.accessible().unwrap().name().as_deref(),
            Some("Usar clave beta de Aster")
        );
        for id in [
            "update-package-browse",
            "update-beta-key",
            "update-key-browse",
            "update-verify",
        ] {
            let b = button(id);
            b.grab_focus();
            let end = Instant::now() + Duration::from_millis(300);
            until(|| Instant::now() >= end);
            window.check_resize();
            assert!(b.is_focus());
            let (x, y) = b.translate_coordinates(&view, 0, 0).unwrap();
            assert!(
                (44..=120).contains(&b.allocated_height()),
                "{id} height {}",
                b.allocated_height()
            );
            assert!(
                x >= 0
                    && x + b.allocated_width() <= view.allocated_width()
                    && view.allocated_width() <= 384,
                "{id} width {}",
                view.allocated_width()
            );
            assert!(
                y >= -1 && y + b.allocated_height() <= view.allocated_height() + 1,
                "{id} top {y}"
            );
            if id == "update-beta-key" {
                ui::capture_widget(&window, "updates-beta-key-spanish-200");
                b.clicked();
                assert_eq!(
                    widget::<gtk::Entry>(&page, "update-pin").unwrap().text(),
                    BETA_PIN
                );
            }
        }
        // The fixture rejects the bundled key. In this layout the long
        // translated error stacks below Verify at the viewport edge.
        let verify = button("update-verify");
        let status = widget::<gtk::Label>(&page, "update-result").unwrap();
        widget::<gtk::Entry>(&page, "update-package")
            .unwrap()
            .set_text("/tmp/check.rpm");
        assert!(verify.has_focus());
        verify.clicked();
        until(|| verify.is_sensitive());
        assert_eq!(status.text(), tr(FAILED));
        let settled = Instant::now() + Duration::from_millis(300);
        until(|| Instant::now() >= settled);
        let row = verify.parent().unwrap();
        let (_, y) = row.translate_coordinates(&view, 0, 0).unwrap();
        assert!(verify.has_focus());
        assert!(
            y >= -1 && y + row.allocated_height() <= view.allocated_height() + 1,
            "verification row {y} + {} exceeds {}",
            row.allocated_height(),
            view.allocated_height()
        );
        ui::capture_widget(&window, "updates-failure-spanish-200");

        // Move focus before the main loop delivers the worker's response.
        verify.clicked();
        assert!(!verify.is_sensitive());
        next.grab_focus();
        until(|| verify.is_sensitive());
        assert!(next.has_focus());
        gtk::StyleContext::remove_provider_for_screen(&screen, &css);
        window.close();
    }

    #[test]
    #[ignore = "requires scripts/test-wayland with private clipboard and session"]
    fn local_package_verification() {
        assert_eq!(
            std::env::var("XDG_RUNTIME_DIR").unwrap(),
            "/case/fixture/runtime"
        );
        gtk::init().unwrap();
        crate::install_styles();
        let tmp = tempfile::tempdir().unwrap();
        let page = panel_for(Some(fixture(tmp.path())));
        let window = gtk::Window::new(gtk::WindowType::Toplevel);
        const FORM_WIDTH: i32 = 460;
        window.set_default_size(FORM_WIDTH, 600);
        window.add(&ui::scroll(&page));
        window.show_all();
        let entry = |id| widget::<gtk::Entry>(&page, id).unwrap();
        let button = |id| widget::<gtk::Button>(&page, id).unwrap();
        let verify = button("update-verify");
        until(|| verify.is_mapped());
        // Capture the starting form before a native file chooser can cause
        // a late resize or leave a selected filename in the screenshot.
        let initial = button("update-beta-key");
        until(|| initial.allocated_width() > 1 && initial.is_mapped());
        initial.grab_focus();
        let highlight = Instant::now() + Duration::from_millis(250);
        until(|| Instant::now() >= highlight);
        window.check_resize();
        assert!(initial.is_focus());
        for id in [
            "update-package-browse",
            "update-key-browse",
            "update-beta-key",
            "update-verify",
        ] {
            let b = button(id);
            assert!(
                (44..=80).contains(&b.allocated_height()),
                "{id} height {}",
                b.allocated_height()
            );
        }
        ui::capture_widget(&window, "updates-beta-key");
        let rpm = entry("update-package");
        rpm.grab_focus();
        assert!(page.child_focus(gtk::DirectionType::TabForward));
        assert!(button("update-package-browse").is_focus());
        let status = widget::<gtk::Label>(&page, "update-result").unwrap();
        assert_eq!(
            status.accessible().unwrap().role(),
            gtk::atk::Role::Statusbar
        );
        verify.clicked();
        assert_eq!(status.text(), BAD_PATH);
        entry("update-package").set_text("/tmp/check.rpm");
        entry("update-key").set_text("/tmp/test key.asc");
        let pin = entry("update-pin");
        assert_eq!(
            pin.accessible().unwrap().name().as_deref(),
            Some("Signer Fingerprint")
        );
        verify.clicked();
        assert_eq!(status.text(), BAD_PIN);
        pin.set_text(PIN);
        button("update-key-browse").clicked();
        until(|| window.action_group("aster-picker").is_some());
        window
            .action_group("aster-picker")
            .unwrap()
            .activate_action("cancel", None);
        until(|| verify.is_mapped());
        assert_eq!(entry("update-key").text(), "/tmp/test key.asc");
        assert!(entry("update-key").is_focus());
        let chosen = tmp.path().join("public key.asc");
        fs::write(&chosen, "fixture only").unwrap();
        button("update-key-browse").clicked();
        let chooser = widget::<gtk::FileChooserWidget>(&page, "").unwrap();
        assert!(chooser.is_local_only());
        chooser.set_filename(&chosen);
        until(|| {
            chooser.filename().as_deref() == Some(&chosen) && button("picker-accept").is_sensitive()
        });
        button("picker-accept").clicked();
        until(|| verify.is_mapped());
        assert_eq!(
            entry("update-key").text().as_str(),
            chosen.to_str().unwrap()
        );
        entry("update-key").set_text("/tmp/test key.asc");
        verify.clicked();
        until(|| verify.is_sensitive());
        assert!(status.text().starts_with("Signature verified"));
        let combo = widget::<gtk::ComboBoxText>(&page, "update-action").unwrap();
        combo.set_active(Some(1));
        let copy = button("update-copy");
        let command = entry("update-command").text();
        // The picker can widen the window. Its last Wayland configure may
        // arrive after the button is mapped. Measure on the compact page.
        until(|| copy.allocated_height() > 1 && (2..=FORM_WIDTH).contains(&page.allocated_width()));
        assert!(copy.allocated_width() >= 44);
        assert!(command.contains(" rollback "));
        assert!(!command.contains("--apply"));
        copy.clicked();
        assert_eq!(
            copy.clipboard(&gdk::SELECTION_CLIPBOARD).wait_for_text(),
            Some(command)
        );
        let beta = button("update-beta-key");
        beta.grab_focus();
        assert!(beta.is_sensitive() && beta.is_focus());
        beta.clicked();
        assert!(pin.is_focus());
        assert_eq!(pin.text(), BETA_PIN);
        assert_eq!(entry("update-package").text(), "/tmp/check.rpm");
        assert_eq!(
            entry("update-key").text().as_str(),
            tmp.path()
                .join("assets/aster-prerelease.asc")
                .to_str()
                .unwrap()
        );
        assert!(widget::<gtk::Button>(&page, "update-copy").is_none());
        assert!(status.text().is_empty());
        verify.clicked();
        until(|| verify.is_sensitive());
        assert_eq!(status.text(), FAILED);
        entry("update-key").set_text("/tmp/test key.asc");
        pin.set_text("");
        assert!(widget::<gtk::Button>(&page, "update-copy").is_none());
        assert!(status.text().is_empty());
        pin.set_text(PIN);
        verify.clicked();
        pin.set_text("bad");
        until(|| verify.is_sensitive());
        assert!(widget::<gtk::Button>(&page, "update-copy").is_none());
        window.close();
    }
}
