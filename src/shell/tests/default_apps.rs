//! Run scripts/test-wayland [--cosmic] default_apps_ in a disposable
//! namespace. Set all XDG paths before the first GTK or GIO initialization
//! because GLib caches them. No host application is eligible for selection.
use super::*;
use std::{collections::BTreeMap, fs, os::unix::fs::symlink, path::PathBuf};

const GROUPS: &[(&str, &str)] = &[
    ("Compass", "x-scheme-handler/http;x-scheme-handler/https"),
    ("Atlas", "x-scheme-handler/http;x-scheme-handler/https"),
    ("Post", "x-scheme-handler/mailto"),
    ("Courier", "x-scheme-handler/mailto"),
    ("Cabinet", "inode/directory"),
    ("io.asterdesktop.Lumen", "inode/directory"),
    ("Leaf", "text/plain"),
    ("Page", "application/pdf"),
    ("Ink", "text/plain;application/pdf"),
    ("Studio", "image/jpeg;image/png;image/webp"),
    ("Pixels", "image/jpeg;image/png"),
    ("Echo", "audio/mpeg;audio/flac;audio/x-wav"),
    ("Screen", "video/mp4;video/webm;video/x-matroska"),
    ("Player", "audio/mpeg;audio/flac;video/mp4;video/webm"),
    ("Hidden", "x-scheme-handler/https"),
    ("FilesOnly", "x-scheme-handler/https"),
];

struct Fixture {
    shell: Rc<Shell>,
    profile: PathBuf,
    apps: PathBuf,
    file: PathBuf,
    initial: String,
}

impl Fixture {
    fn new(name: &str, compact: bool, empty: bool) -> Self {
        Self::with_language(name, compact, empty, false)
    }

    fn with_language(name: &str, compact: bool, empty: bool, spanish: bool) -> Self {
        assert_eq!(env::var("HOME").as_deref(), Ok("/case/fixture/home"));
        assert_eq!(
            env::var("ASTER_TEST_OUTPUT").as_deref(),
            Ok("/case/results")
        );
        let profile = Path::new("/case/fixture").join(name);
        let data = profile.join("data");
        let system = profile.join("system");
        let apps = data.join("applications");
        fs::create_dir_all(&apps).unwrap();
        fs::create_dir_all(&system).unwrap();
        for asset in [
            "icons",
            "fonts",
            "mime",
            "themes",
            "glib-2.0",
            "glycin-loaders",
        ] {
            let source = Path::new("/usr/share").join(asset);
            if source.is_dir() {
                symlink(source, system.join(asset)).unwrap();
            }
        }
        env::set_var("XDG_CURRENT_DESKTOP", "Aster");
        env::set_var("XDG_CONFIG_DIRS", &system);
        env::set_var("XDG_DATA_HOME", &data);
        env::set_var("XDG_DATA_DIRS", &system);
        let mut index: BTreeMap<&str, Vec<String>> = BTreeMap::new();
        if !empty {
            for &(id, types) in GROUPS {
                let file = format!("{id}.desktop");
                let display = id.rsplit('.').next().unwrap();
                let hidden = id == "Hidden";
                let field = if types.contains("x-scheme-handler") && id != "FilesOnly" {
                    "%U"
                } else {
                    "%F"
                };
                let desktop = format!(
                    "[Desktop Entry]\nName={display}\nType=Application\nNoDisplay={hidden}\nExec=/usr/bin/touch {}/launched {field}\nMimeType={types};\n",
                    profile.display()
                );
                fs::write(apps.join(&file), desktop).unwrap();
                // Exercise a just-installed Lumen before a distro rebuilds
                // the shared MIME cache. The desktop entry still exists.
                if display != "Lumen" {
                    for mime in types.split(';') {
                        index.entry(mime).or_default().push(file.clone());
                    }
                }
            }
        }
        let mut cache = String::from("[MIME Cache]\n");
        let mut initial =
            String::from("[Default Applications]\napplication/x-fixture=Keep.desktop;\n");
        for (mime, names) in index {
            cache.push_str(&format!("{mime}={};\n", names.join(";")));
            initial.push_str(&format!("{mime}={};\n", names[0]));
        }
        fs::write(apps.join("mimeinfo.cache"), cache).unwrap();
        let file = profile.join("mimeapps.list");
        fs::write(&file, &initial).unwrap();
        let shell = private_shell(name);
        assert_eq!(glib::user_config_dir(), profile);
        assert_eq!(glib::user_data_dir(), data);
        let (width, height) = if compact { (700, 450) } else { (1060, 690) };
        crate::config::save(
            "settings-window",
            &serde_json::json!({"width":width,"height":height}),
        )
        .unwrap();
        if spanish {
            crate::config::save("language", &serde_json::json!({"language":"spanish"})).unwrap();
            crate::locale::initialize();
            shell.show_setting("accessibility");
            pump(140);
            click(&shell, "access-size-125");
            click(&shell, "access-contrast");
        }
        shell.show_setting("default-apps");
        let scene = Self {
            shell,
            profile,
            apps,
            file,
            initial,
        };
        scene.ready();
        scene
    }

    fn ready(&self) {
        until("GIO default apps", || {
            named(&self.shell, "default-choose-browser").is_some()
        });
        pump(55);
        self.fits();
    }

    fn fits(&self) {
        let root = named(&self.shell, "settings-page-default-apps").unwrap();
        let view = tree(&root)
            .into_iter()
            .find_map(|w| w.downcast::<gtk::ScrolledWindow>().ok())
            .unwrap();
        let x = view.hadjustment();
        assert!(
            x.upper() <= x.page_size() + 1.,
            "Defaults width {} > {}",
            x.upper(),
            x.page_size()
        );
    }

    fn choose(&self, role: &str) {
        click(&self.shell, &format!("default-choose-{role}"));
        until("registered apps", || {
            named(&self.shell, "default-apps-back").is_some()
        });
        self.fits();
    }

    fn review(&self, app: &str) {
        let id = format!("default-review-{app}.desktop");
        assert!(button(&self.shell, &id).is_sensitive());
        click(&self.shell, &id);
        self.fits();
    }

    fn check(&self, i: usize) -> gtk::CheckButton {
        named(&self.shell, &format!("default-check-{i}"))
            .unwrap()
            .downcast()
            .unwrap()
    }

    fn apply(&self) {
        assert!(button(&self.shell, "default-apps-confirm").is_sensitive());
        click(&self.shell, "default-apps-confirm");
        self.ready();
    }

    fn current(&self, role: &str) -> String {
        named(&self.shell, &format!("default-current-{role}"))
            .unwrap()
            .downcast::<gtk::Label>()
            .unwrap()
            .text()
            .to_string()
    }

    fn result(&self) -> String {
        named(&self.shell, "default-apps-status")
            .unwrap()
            .downcast::<gtk::Label>()
            .unwrap()
            .text()
            .to_string()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        if std::thread::panicking() {
            return;
        }
        self.shell.close();
        assert!(!self.profile.join("launched").exists());
        assert!(fs::read_to_string(&self.file)
            .unwrap()
            .contains("application/x-fixture=Keep.desktop;"));
    }
}

fn handler(mime: &str) -> String {
    let info = if let Some(scheme) = mime.strip_prefix("x-scheme-handler/") {
        gio::AppInfo::default_for_uri_scheme(scheme)
    } else {
        gio::AppInfo::default_for_type(mime, false)
    };
    info.unwrap().id().unwrap().to_string()
}

#[test]
#[ignore = "private D-Bus and XDG fixture only"]
fn default_apps_scope() {
    let f = Fixture::new("apps-scope", false, false);
    assert_eq!(f.current("browser"), "Compass");
    assert_eq!(f.current("files"), "Cabinet");
    screenshot(&f.shell, "default-apps");
    f.choose("browser");
    assert!(named(&f.shell, "default-review-Hidden.desktop").is_none());
    assert!(named(&f.shell, "default-review-FilesOnly.desktop").is_none());
    assert!(!button(&f.shell, "default-review-Compass.desktop").is_sensitive());
    screenshot(&f.shell, "default-apps-choose");
    f.review("Atlas");
    assert!(f.check(0).is_focus());
    let old = button(&f.shell, "default-apps-confirm");
    click(&f.shell, "default-apps-cancel");
    assert!(button(&f.shell, "default-review-Atlas.desktop").is_focus());
    old.clicked();
    assert_eq!(fs::read_to_string(&f.file).unwrap(), f.initial);
    f.review("Atlas");
    assert!(f.check(0).is_active() && f.check(1).is_active());
    screenshot(&f.shell, "default-apps-review");
    f.check(0).set_active(false);
    f.apply();
    assert_eq!(handler("x-scheme-handler/http"), "Compass.desktop");
    assert_eq!(handler("x-scheme-handler/https"), "Atlas.desktop");
    assert_eq!(f.current("browser"), "Varies by format");
    f.choose("browser");
    f.review("Atlas");
    assert!(named(&f.shell, "default-check-1").is_none());
    f.apply();
    assert_eq!(f.current("browser"), "Atlas");
    // Change both schemes in one confirmation. The first write replaces
    // mimeapps.list, but the other reviewed scheme must still be applied.
    f.choose("browser");
    f.review("Compass");
    f.apply();
    assert_eq!(handler("x-scheme-handler/http"), "Compass.desktop");
    assert_eq!(handler("x-scheme-handler/https"), "Compass.desktop");
    assert!(f.result().contains("HTTP, HTTPS"));
    f.choose("files");
    f.review("io.asterdesktop.Lumen");
    f.apply();
    assert_eq!(handler("inode/directory"), "io.asterdesktop.Lumen.desktop");
    assert_eq!(f.current("files"), "Lumen");
    assert_eq!(handler("text/plain"), "Leaf.desktop");
}

#[test]
#[ignore = "private D-Bus and XDG fixture only"]
fn default_apps_formats_compact() {
    let f = Fixture::new("apps-formats", true, false);
    for (role, app, mime) in [
        ("email", "Courier", "x-scheme-handler/mailto"),
        ("text", "Ink", "text/plain"),
        ("pdf", "Ink", "application/pdf"),
    ] {
        f.choose(role);
        f.review(app);
        f.apply();
        assert_eq!(handler(mime), format!("{app}.desktop"));
        if role == "text" {
            assert_eq!(handler("application/pdf"), "Page.desktop");
        }
    }
    for (role, app, mime, keep, original) in [
        ("images", "Pixels", "image/png", "image/jpeg", "Studio"),
        ("audio", "Player", "audio/flac", "audio/mpeg", "Echo"),
        ("video", "Player", "video/webm", "video/mp4", "Screen"),
    ] {
        f.choose(role);
        f.review(app);
        assert!(named(&f.shell, "default-check-2").is_none());
        assert!(!button(&f.shell, "default-apps-confirm").is_sensitive());
        f.check(1).set_active(true);
        if role == "images" {
            screenshot(&f.shell, "default-apps-compact");
        }
        f.apply();
        assert_eq!(handler(mime), format!("{app}.desktop"));
        assert_eq!(handler(keep), format!("{original}.desktop"));
    }
}

#[test]
#[ignore = "private D-Bus and XDG fixture only"]
fn default_apps_stale() {
    let f = Fixture::new("apps-stale", false, false);
    f.choose("browser");
    f.review("Atlas");
    let edited = format!("{}\n# External edit\n", f.initial);
    fs::write(&f.file, &edited).unwrap();
    f.apply();
    assert!(f.result().contains("changed"));
    assert_eq!(fs::read_to_string(&f.file).unwrap(), edited);
    f.choose("browser");
    f.review("Atlas");
    fs::remove_file(f.apps.join("Atlas.desktop")).unwrap();
    f.apply();
    assert!(f.result().contains("changed"));
    assert_eq!(fs::read_to_string(&f.file).unwrap(), edited);
    f.choose("files");
    f.review("io.asterdesktop.Lumen");
    let apply = button(&f.shell, "default-apps-confirm");
    f.shell.close();
    assert!(!apply.is_mapped());
    apply.clicked();
    assert_eq!(fs::read_to_string(&f.file).unwrap(), edited);
}

#[test]
#[ignore = "private D-Bus and XDG fixture only"]
fn default_apps_missing() {
    let f = Fixture::new("apps-empty", true, true);
    assert_eq!(f.current("email"), "No default");
    f.choose("email");
    assert!(named(&f.shell, "default-apps-empty").is_some());
    assert!(named(&f.shell, "default-apps-confirm").is_none());
    click(&f.shell, "default-apps-refresh");
    f.ready();
    assert_eq!(fs::read_to_string(&f.file).unwrap(), f.initial);

    // GIO can recreate a file that has no recognized MIME groups. Avoid
    // silently discarding another program's settings in such a file.
    let other = "[Other]\napplication/x-fixture=Keep.desktop;\n";
    fs::write(&f.file, other).unwrap();
    click(&f.shell, "default-choose-email");
    until("guard unrecognized preferences", || {
        f.result().contains("mimeapps.list")
    });
    assert!(named(&f.shell, "default-apps-confirm").is_none());
    assert_eq!(fs::read_to_string(&f.file).unwrap(), other);
}

#[test]
#[ignore = "private D-Bus and XDG fixture only"]
fn default_apps_spanish() {
    let f = Fixture::with_language("apps-spanish", true, false, true);
    assert_eq!(f.current("browser"), "Compass");
    assert_eq!(
        button(&f.shell, "default-choose-browser")
            .label()
            .as_deref(),
        Some("Elegir")
    );
    screenshot(&f.shell, "default-apps-es");
    f.choose("email");
    f.review("Courier");
    assert_eq!(f.check(0).label().as_deref(), Some("Enlaces de correo"));
    assert!(f.check(0).is_focus());
    screenshot(&f.shell, "default-apps-review-es");
    click(&f.shell, "default-apps-cancel");
    assert!(button(&f.shell, "default-review-Courier.desktop").is_focus());
    assert_eq!(fs::read_to_string(&f.file).unwrap(), f.initial);
}
