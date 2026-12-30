//! A remote folder becomes a normal Lumen location only after the user's
//! desktop mount service has exposed a directory to local applications.
//! No discovery, password storage or session startup work.
use super::*;
use gtk::ResponseType;
use std::{fs, os::unix::fs::MetadataExt, path::Component, rc::Weak};

#[derive(Debug, PartialEq)]
struct Server {
    kio: String,
    gvfs: String,
    scheme: &'static str,
}

fn safe_part(text: &str) -> bool {
    !text.chars().any(|c|c.is_control() || matches!(c, '\\'|'\u{061c}'|'\u{200e}'..='\u{200f}'|'\u{2028}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
}

fn server(text: &str) -> Option<Server> {
    if text.len() > 2048 || !safe_part(text) || text.contains(['?', '#']) {
        return None;
    }
    let (scheme, rest) = text.split_once("://")?;
    let (kio, gvfs) = match scheme.to_ascii_lowercase().as_str() {
        "smb" => ("smb", "smb"),
        "sftp" => ("sftp", "sftp"),
        "webdavs" | "davs" => ("webdavs", "davs"),
        _ => return None,
    };
    // Reject ambiguous input before GLib can normalize dot segments. Never
    // pass a user-supplied password, option list or query to either backend.
    let (authority, raw) = rest.split_once('/').unwrap_or((rest, ""));
    if authority.is_empty()
        || authority.contains(['%', ';'])
        || authority.ends_with(':')
        || authority.matches('@').count() > 1
        || authority.chars().any(char::is_whitespace)
    {
        return None;
    }
    let bytes = glib::Uri::unescape_bytes(raw, None).ok()?;
    let decoded = std::str::from_utf8(bytes.as_ref()).ok()?;
    if !safe_part(decoded)
        || decoded.split('/').any(|s| matches!(s, "." | ".."))
        || raw.to_ascii_lowercase().contains("%2f")
        || (kio == "smb" && decoded.trim_matches('/').is_empty())
    {
        return None;
    }
    let uri = glib::Uri::parse(
        text,
        glib::UriFlags::HAS_PASSWORD | glib::UriFlags::HAS_AUTH_PARAMS,
    )
    .ok()?;
    let host = uri.host()?;
    let user = uri.user();
    let ordinary = |s: &str| {
        !s.is_empty()
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
    };
    if (!ordinary(&host) && host.parse::<std::net::Ipv6Addr>().is_err())
        || host.starts_with(['.', '-'])
        || uri.password().is_some()
        || uri.auth_params().is_some()
        || user.as_ref().is_some_and(|s| !ordinary(s))
        || uri.port() == 0
    {
        return None;
    }
    let path = if raw.is_empty() {
        "/".to_string()
    } else {
        format!("/{decoded}")
    };
    let path = glib::Uri::escape_string(&path, Some("/"), false);
    let address = |name: &str| {
        glib::Uri::build(
            glib::UriFlags::ENCODED_PATH,
            name,
            user.as_deref(),
            Some(&host),
            uri.port(),
            &path,
            None,
            None,
        )
        .to_string()
    };
    Some(Server {
        kio: address(kio),
        gvfs: address(gvfs),
        scheme: gvfs,
    })
}

#[derive(Clone, Copy)]
enum Provider {
    Kio,
    Gvfs,
}

fn mount_root(runtime: &Path, returned: &Path, provider: Provider) -> Option<PathBuf> {
    if !runtime.is_absolute()
        || returned
            .components()
            .any(|part| part == Component::ParentDir)
    {
        return None;
    }
    let mut parts = returned.strip_prefix(runtime).ok()?.iter();
    let dir = parts.next()?.to_str()?;
    match provider {
        Provider::Kio if !dir.starts_with("kio-fuse-") => return None,
        Provider::Gvfs if dir != "gvfs" => return None,
        _ => {}
    }
    parts.next()?;
    Some(runtime.join(dir))
}

/// A mount name belongs to this login and can be different next time.
/// Never turn it into a permanent bookmark or a color-tag key.
pub(super) fn transient(path: &Path) -> bool {
    path.strip_prefix(glib::user_runtime_dir())
        .ok()
        .and_then(|p| p.iter().next())
        .and_then(|p| p.to_str())
        .is_some_and(|s| s == "gvfs" || s.starts_with("kio-fuse-"))
}

/// Hide per-login runtime components in the path bar only. Each breadcrumb
/// still navigates to its actual directory, also available through Ctrl+L.
pub(super) fn breadcrumb(path: &Path) -> Option<(PathBuf, &'static str)> {
    let runtime = glib::user_runtime_dir();
    let mut parts = path.strip_prefix(&runtime).ok()?.iter();
    let dir = parts.next()?.to_str()?;
    let root = runtime.join(dir);
    if dir == "gvfs" {
        return Some((root, tr("Network")));
    }
    if !dir.starts_with("kio-fuse-") {
        return None;
    }
    let protocol = parts.next().and_then(|part| part.to_str()).unwrap_or("");
    let label = match protocol {
        "sftp" => "SFTP",
        "smb" => "SMB",
        "webdavs" | "davs" => "WebDAV",
        _ => return Some((root, tr("Network"))),
    };
    Some((root.join(protocol), label))
}

fn separate_mount(runtime: &Path, root: &Path) -> bool {
    let (Ok(parent), Ok(meta)) = (fs::metadata(runtime), fs::symlink_metadata(root)) else {
        return false;
    };
    meta.is_dir() && parent.dev() != meta.dev()
}

fn mounted(path: PathBuf, provider: Provider) -> Option<PathBuf> {
    let runtime = glib::user_runtime_dir();
    let root = mount_root(&runtime, &path, provider)?;
    if !separate_mount(&runtime, &root) {
        return None;
    }
    let resolved = fs::canonicalize(path).ok()?;
    (resolved.starts_with(&root) && resolved != root && resolved.is_dir()).then_some(resolved)
}

const FAILED: &str =
    "Could not open the network folder. Check the address, your access and the connection.";
const PROVIDER:&str="No network folder is available. Install KIO Fuse and KIO Extras, or GVfs with FUSE and the required protocol.";

struct Connect {
    dialog: glib::WeakRef<gtk::Dialog>,
    input: gtk::Entry,
    status: gtk::Label,
    spinner: gtk::Spinner,
    owner: Weak<Browser>,
    epoch: u64,
    token: gio::Cancellable,
}

impl Connect {
    fn live(&self) -> Option<gtk::Dialog> {
        self.dialog.upgrade().filter(|_| !self.token.is_cancelled())
    }
    fn problem(&self, why: &str) {
        let Some(dialog) = self.live() else { return };
        self.spinner.stop();
        self.spinner.hide();
        self.status.set_text(tr(why));
        self.input.set_sensitive(true);
        dialog.set_response_sensitive(ResponseType::Accept, true);
        self.input.grab_focus();
    }

    fn begin(self: &Rc<Self>) {
        let Some(dialog) = self.live().filter(|_| self.input.is_sensitive()) else {
            return;
        };
        let Some(address) = server(&self.input.text()) else {
            self.problem("Use smb://host/share, sftp://user@host or davs://host/folder. Leave out passwords and queries.");
            return;
        };
        dialog.set_response_sensitive(ResponseType::Accept, false);
        self.input.set_sensitive(false);
        self.spinner.show();
        self.spinner.start();
        self.status.set_text(tr("Connecting…"));
        let this = self.clone();
        glib::spawn_future_local(async move {
            let gvfs = gio::Vfs::default()
                .supported_uri_schemes()
                .iter()
                .any(|s| s == address.scheme)
                && gio::spawn_blocking(|| {
                    let runtime = glib::user_runtime_dir();
                    separate_mount(&runtime, &runtime.join("gvfs"))
                })
                .await
                .unwrap_or_default();
            let Some(dialog) = this.live() else { return };
            if gvfs {
                let file = gio::File::for_uri(&address.gvfs);
                let prompt = gtk::MountOperation::new(Some(&dialog));
                file.mount_enclosing_volume(gio::MountMountFlags::NONE,Some(&prompt),Some(&this.token),
                    glib::clone!(@strong this,@strong file=>move|result|{
                        if result.is_ok() || result.is_err_and(|e|e.matches(gio::IOErrorEnum::AlreadyMounted)) {
                            this.finish(Provider::Gvfs,move||file.path());
                        } else {this.problem(FAILED);}
                    }));
                return;
            }
            let Ok(bus) = gio::bus_get_future(gio::BusType::Session).await else {
                this.problem(PROVIDER);
                return;
            };
            if this.live().is_none() {
                return;
            }
            bus.call(Some("org.kde.KIOFuse"),"/org/kde/KIOFuse","org.kde.KIOFuse.VFS","mountUrl",
                Some(&(address.kio,).to_variant()),Some(&<(String,)>::static_variant_type()),
                gio::DBusCallFlags::NONE,120_000,Some(&this.token),
                glib::clone!(@strong this=>move|result|{
                    // Do not put the provider's error string (which may quote
                    // server or login details) into notifications or logs.
                    match result {
                        Ok(v)=>this.finish(Provider::Kio,move||v.get::<(String,)>().map(|(s,)|PathBuf::from(s))),
                        Err(e) if e.message().contains("org.freedesktop.DBus.Error.ServiceUnknown")=>this.problem(PROVIDER),
                        Err(_)=>this.problem(FAILED),
                    }
                }));
        });
    }

    fn finish(
        self: &Rc<Self>,
        provider: Provider,
        get_path: impl FnOnce() -> Option<PathBuf> + Send + 'static,
    ) {
        if self.live().is_none() {
            return;
        }
        let this = self.clone();
        glib::spawn_future_local(async move {
            // Even stat on a recently connected FUSE directory may block.
            let result = gio::spawn_blocking(move || mounted(get_path()?, provider)).await;
            let Some(dialog) = this.live() else { return };
            let Ok(Some(path)) = result else {
                this.problem(FAILED);
                return;
            };
            dialog.close();
            if let Some(browser) = this
                .owner
                .upgrade()
                .filter(|b| !b.closed.get() && b.navigation.get() == this.epoch)
            {
                browser.change(path);
            }
        });
    }
}

pub(super) fn show(browser: &Rc<Browser>, address: &str) {
    let Some(parent) = browser.window.upgrade() else {
        return;
    };
    let dialog = view::dialog(
        &parent,
        tr("Connect to Server"),
        "network-server-symbolic",
        (486, -1),
        &[
            (tr("Cancel"), ResponseType::Cancel),
            (tr("Connect"), ResponseType::Accept),
        ],
    );
    dialog.set_widget_name("lumen-connect");
    dialog.set_default_response(ResponseType::Accept);
    let content = dialog.content_area();
    content.set_spacing(10);
    let input = gtk::Entry::new();
    input.set_widget_name("lumen-server-address");
    input.set_max_length(2049);
    input.set_activates_default(true);
    input.set_placeholder_text(Some("sftp://user@host/folder"));
    ui::accessible_name(&input, tr("Server address"));
    let title = ui::label(tr("Server address"), "lumen-tools-heading");
    title.set_mnemonic_widget(Some(&input));
    content.add(&title);
    content.add(&input);
    content.add(&ui::paragraph(tr("SMB, SFTP or secure WebDAV. Enter your password only when the connection service asks."),"muted"));
    let row = ui::hbox(6);
    let spinner = gtk::Spinner::new();
    spinner.set_no_show_all(true);
    row.add(&spinner);
    let status = ui::paragraph("", "muted");
    if let Some(info) = status.accessible() {
        info.set_role(gtk::atk::Role::Statusbar);
    }
    row.pack_start(&status, true, true, 0);
    content.add(&row);
    let this = Rc::new(Connect {
        dialog: dialog.downgrade(),
        input,
        status,
        spinner,
        owner: Rc::downgrade(browser),
        epoch: browser.navigation.get(),
        token: gio::Cancellable::new(),
    });
    if !address.is_empty() {
        if server(address).is_some() {
            this.input.set_text(address);
        } else {
            this.problem("Use smb://host/share, sftp://user@host or davs://host/folder. Leave out passwords and queries.");
        }
    }
    dialog.connect_response(glib::clone!(@strong this=>move |dialog,response|{
        if response==ResponseType::Accept{this.begin();}
        else{
            this.token.cancel();
            if response!=ResponseType::DeleteEvent {dialog.close();}
        }
    }));
    dialog.connect_destroy(glib::clone!(@strong this=>move |_|this.token.cancel()));
    dialog.show_all();
    this.input.grab_focus();
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn addresses_are_normalized_without_credentials() {
        for address in [
            "sftp://alex@files.example:2222/Source%20Files",
            "smb://nas/Shared%20Media",
            "sftp://nas/caf%C3%A9",
            "sftp://[2001:db8::2]/home",
        ] {
            assert_eq!(server(address).unwrap().kio, address);
        }
        let next = server("davs://server/my files").unwrap();
        assert_eq!(next.kio, "webdavs://server/my%20files");
        assert_eq!(next.gvfs, "davs://server/my%20files");
        assert_eq!(server("sftp://nas").unwrap().kio, "sftp://nas/");
    }
    #[test]
    fn refuse_ambiguous_network_input() {
        for bad in [
            "file:///etc",
            "smb://",
            "smb://server/",
            "sftp://a:b@host",
            "sftp://x%3ay@host",
            "sftp://host/path?secret",
            "sftp://x@y@host",
            "sftp://host/#frag",
            "https://example",
            "smb://host/a/..",
            "sftp://host/%2e%2e/x",
            "sftp://host/%2fetc",
            "sftp://host/%00",
            "sftp://host/%FF",
            "sftp://host/%C3",
            "sftp://host/%0d",
            "sftp://host:0",
            "sftp://host:70000",
            "sftp://bad host/home",
            "smb://example/\0",
            "sftp://@host",
            "smb://host/share\\folder",
            "sftp://host/\u{202f}\u{202e}x",
        ] {
            assert!(server(bad).is_none(), "{bad:?}");
        }
    }
    #[test]
    fn do_not_use_stale_gvfs_directory() {
        let t = tempfile::tempdir().unwrap();
        let root = t.path().join("gvfs");
        assert!(!separate_mount(t.path(), &root));
        fs::create_dir(&root).unwrap();
        assert!(!separate_mount(t.path(), &root));
        fs::remove_dir(&root).unwrap();
        std::os::unix::fs::symlink("/proc", &root).unwrap();
        assert!(!separate_mount(t.path(), &root));
    }
    #[test]
    fn remote_breadcrumbs_keep_real_paths_and_hide_temporary_names() {
        let runtime = glib::user_runtime_dir();
        for (protocol, label) in [("sftp", "SFTP"), ("smb", "SMB"), ("webdavs", "WebDAV")] {
            let root = runtime.join("kio-fuse-Q47x").join(protocol);
            let path = root.join("user@host/Project Files");
            assert_eq!(breadcrumb(&path), Some((root, label)));
        }
        let gvfs = runtime.join("gvfs");
        assert_eq!(
            breadcrumb(&gvfs.join("sftp:host=server/home")).unwrap().0,
            gvfs
        );
        assert!(breadcrumb(&runtime.join("projects/kio-fuse-dir/smb")).is_none());
    }

    #[test]
    fn keep_provider_results_in_the_mount() {
        let dir = Path::new("/run/user/42");
        let mapped = |s: &str| mount_root(dir, Path::new(s), Provider::Kio);
        assert!(mapped("/run/user/42/kio-fuse-AbC123/sftp/host").is_some());
        for bad in [
            "relative",
            "/etc",
            "/run/user/42/other",
            "/run/user/42/kio-fuse-abc",
            "/run/user/42/kio-fuse-abc/../notes",
            "/run/user/421/kio-fuse-abc/folder",
        ] {
            assert!(mapped(bad).is_none());
        }
    }
}
