//! The desktop portal and browsers use FileManager1 for "Show in folder".
//! A MIME association alone cannot carry the selection. Own the interface
//! for the lifetime of a real Aster session, even while Lumen is closed.
use super::*;
use std::{io::Read, os::unix::ffi::OsStrExt};

const NAME: &str = "org.freedesktop.FileManager1";
const PATH: &str = "/org/freedesktop/FileManager1";
const PREFIX: &str = "aster-lumen://file-manager/";
// Bound both decoding cost and the number of new windows per call.
// At worst each item belongs to a different page in the same folder.
const MAX_FILES: usize = navigation::MAX_TABS;
const MAX_BYTES: usize = 64 * 1024;
const MAX_WINDOWS: usize = 16;
const XML: &str = r#"<node><interface name="org.freedesktop.FileManager1">
    <method name="ShowFolders"><arg type="as" name="URIs" direction="in"/><arg type="s" name="StartupId" direction="in"/></method>
    <method name="ShowItems"><arg type="as" name="URIs" direction="in"/><arg type="s" name="StartupId" direction="in"/></method>
    <method name="ShowItemProperties"><arg type="as" name="URIs" direction="in"/><arg type="s" name="StartupId" direction="in"/></method>
</interface></node>"#;

pub(crate) fn install(app: &gtk::Application) {
    if !crate::session::standalone() {
        return;
    }
    let Some(bus) = app.dbus_connection() else {
        return;
    };
    let service = Rc::new(RefCell::new(None));
    let monitor = gio::AppInfoMonitor::get();
    let update = glib::clone!(@strong bus, @strong service => move |_: &gio::AppInfoMonitor| {
        let desktop = gio::AppInfo::default_for_type("inode/directory", false).and_then(|a| a.id());
        let mut current = service.borrow_mut();
        if desktop.as_deref() != Some("io.asterdesktop.Lumen.desktop") {
            release(&bus, current.take());
        } else if current.is_none() {
            match register(&bus) {
                Ok(registration) => *current = Some(registration),
                Err(error) => eprintln!("Aster could not register FileManager1: {error}"),
            }
        }
    });
    update(&monitor);
    let handler = RefCell::new(Some(monitor.connect_changed(update)));
    app.connect_shutdown(move |_| {
        if let Some(id) = handler.take() {
            monitor.disconnect(id);
        }
        release(&bus, service.take());
    });
}

type Registration = (gio::OwnerId, gio::RegistrationId);

fn release(bus: &gio::DBusConnection, registration: Option<Registration>) {
    if let Some((owner, object)) = registration {
        gio::bus_unown_name(owner);
        let _ = bus.unregister_object(object);
    }
}

fn register(bus: &gio::DBusConnection) -> Result<Registration, glib::Error> {
    let interface = gio::DBusNodeInfo::for_xml(XML)?
        .lookup_interface(NAME)
        .unwrap();
    let object = bus.register_object(
        PATH,
        &interface,
        |_, _, _, _, method, args, call| {
            if args.size() > MAX_BYTES || args.child_value(0).n_children() > MAX_FILES {
                call.return_dbus_error(
                    "org.freedesktop.DBus.Error.LimitsExceeded",
                    "Too many files",
                );
                return;
            }
            let Some((uris, startup)) = args.get::<(Vec<String>, String)>() else {
                call.return_dbus_error(
                    "org.freedesktop.DBus.Error.InvalidArgs",
                    "Expected URIs and a startup ID",
                );
                return;
            };
            if locations(method, &uris).is_none() {
                call.return_dbus_error(
                    "org.freedesktop.DBus.Error.InvalidArgs",
                    "Expected local file URIs for up to 16 locations",
                );
                return;
            }
            dispatch(call, method, uris, startup);
        },
        |_, _, _, _, _| false.to_variant(),
        |_, _, _, _, _, _| false,
    )?;
    // No global activation file and no replacement of another live owner.
    let owner = gio::bus_own_name_on_connection(
        bus,
        NAME,
        gio::BusNameOwnerFlags::NONE,
        |_, _| {},
        |_, _| {},
    );
    Ok((owner, object))
}

// Don't put downloaded filenames in the long-lived process command line.
// Pass a bounded request to this exact executable and let GApplication
// forward it to an existing Lumen instance when there is one.
fn dispatch(call: gio::DBusMethodInvocation, method: &str, uris: Vec<String>, startup: String) {
    let method = method.to_owned();
    glib::spawn_future_local(async move {
        if send(&method, uris, startup).await {
            call.return_value(Some(&().to_variant()));
        } else {
            call.return_dbus_error(
                "org.freedesktop.DBus.Error.Failed",
                "Could not contact Lumen",
            );
        }
    });
}

pub(crate) async fn show_path(path: &Path, open_folder: bool) -> bool {
    let method = if open_folder {
        "ShowFolders"
    } else {
        "ShowItems"
    };
    let uri = gio::File::for_path(path).uri().to_string();
    send(method, vec![uri], String::new()).await
}

async fn send(method: &str, uris: Vec<String>, startup: String) -> bool {
    let launcher = gio::SubprocessLauncher::new(gio::SubprocessFlags::STDIN_PIPE);
    if !startup.is_empty() && startup.len() <= 1024 && !startup.contains(char::is_control) {
        launcher.setenv("DESKTOP_STARTUP_ID", startup, true);
    }
    let Ok(child) = launcher.spawn(&["/proc/self/exe".as_ref(), "--lumen-request".as_ref()]) else {
        return false;
    };
    let stream = child.stdin_pipe().unwrap();
    let data = serde_json::to_vec(&(method, uris)).unwrap();
    let written = stream.write_all_future(data, glib::Priority::DEFAULT).await;
    let closed = stream.close_future(glib::Priority::DEFAULT).await;
    matches!(written, Ok((_, _, None))) && closed.is_ok()
}

pub(super) fn read_request() -> Option<Vec<String>> {
    // The JSON escaping of a 64 KiB D-Bus request uses at most six bytes
    // per input byte. Only the marker and local files reach GTK's parser.
    let (method, mut uris): (String, Vec<String>) =
        serde_json::from_reader(std::io::stdin().take((6 * MAX_BYTES + 1024) as u64)).ok()?;
    locations(&method, &uris)?;
    uris.insert(0, format!("{PREFIX}{method}"));
    Some(uris)
}

fn within_budget(count: usize, grouped: bool, mut sizes: impl Iterator<Item = usize>) -> bool {
    let limit = if grouped { MAX_FILES } else { MAX_WINDOWS };
    count <= limit && sizes.try_fold(MAX_BYTES, usize::checked_sub).is_some()
}

pub(super) fn open(app: &gtk::Application, files: &[gio::File]) -> bool {
    let Some((first, rest)) = files.split_first() else {
        return false;
    };
    // GApplication can also receive requests directly. Keep its ordinary
    // one-window-per-file route and grouped FileManager1 route within the
    // same limits, before collecting names or opening the first window.
    if rest.len() > MAX_FILES {
        return true;
    }
    let marker = first.uri();
    let Some(method) = marker.strip_prefix(PREFIX) else {
        return !within_budget(files.len(), false, files.iter().map(|f| f.uri().len()));
    };
    if !within_budget(rest.len(), true, rest.iter().map(|f| f.uri().len())) {
        return true;
    }
    let uris = rest.iter().map(|f| f.uri().to_string()).collect::<Vec<_>>();
    if let Some(places) = locations(method, &uris) {
        for place in places {
            let properties = (method == "ShowItemProperties")
                .then(|| place.selected.first().unwrap_or(&place.folder).clone());
            let browser = Browser::open_at(Some(app), place);
            if let Some(path) = properties {
                browser.properties(&path);
            }
        }
    }
    true
}

pub(super) fn locations(method: &str, uris: &[String]) -> Option<Vec<Place>> {
    if uris.is_empty()
        || !within_budget(uris.len(), true, uris.iter().map(String::len))
        || !matches!(method, "ShowItems" | "ShowFolders" | "ShowItemProperties")
    {
        return None;
    }
    let mut places: Vec<Place> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for uri in uris {
        let path = model::local_uri(uri)?;
        if !seen.insert(path.clone()) {
            continue;
        }
        let folder = if method == "ShowFolders" {
            &path
        } else {
            path.parent().unwrap_or(&path)
        };
        let same = places
            .iter_mut()
            .find(|p| method == "ShowItems" && p.folder == folder);
        let place = if let Some(place) = same {
            place
        } else {
            if places.len() >= MAX_WINDOWS {
                return None;
            }
            places.push(Place::at(folder.to_owned()));
            places.last_mut().unwrap()
        };
        if path != folder {
            if path.file_name()?.as_bytes().starts_with(b".") {
                place.revealed.push(path.clone());
            }
            place.pending_reveal = !place.selected.is_empty();
            place.selected.push(path);
        }
    }
    Some(places)
}

#[test]
fn application_open_bounds_grouped_and_single_window_requests() {
    assert!(within_budget(
        MAX_WINDOWS,
        false,
        std::iter::repeat_n(12, MAX_WINDOWS)
    ));
    assert!(!within_budget(
        MAX_WINDOWS + 1,
        false,
        std::iter::repeat_n(12, MAX_WINDOWS + 1)
    ));
    assert!(within_budget(
        MAX_FILES,
        true,
        std::iter::repeat_n(12, MAX_FILES)
    ));
    assert!(!within_budget(2, true, [MAX_BYTES, 1].into_iter()));
    assert!(!within_budget(2, false, [1, usize::MAX].into_iter()));
    let long = format!("file:///{}", "a".repeat(MAX_BYTES / 2));
    assert!(locations("ShowItems", &[long.clone(), long]).is_none());
}

/// A Lumen selection belongs to one page. Keep the first requested item in
/// front, and give each other affected page a background tab. No extra scan
/// happens until the user visits that tab. Never repeat this on a refresh.
pub(super) fn other_pages(place: &mut Place, listing: &Listing) -> Vec<Tab> {
    if !std::mem::take(&mut place.pending_reveal) {
        return Vec::new();
    }
    let mut requested: std::collections::HashMap<_, _> =
        place.selected.iter().map(|path| (path, None)).collect();
    for (index, entry) in listing.entries.iter().enumerate() {
        if let Some(page) = requested.get_mut(&entry.path) {
            *page = Some(index / listing::PAGE);
        }
    }
    let mut front = None;
    let mut pages = std::collections::BTreeMap::<usize, Vec<PathBuf>>::new();
    for path in &place.selected {
        if let Some(page) = requested[path] {
            front.get_or_insert(page);
            pages.entry(page).or_default().push(path.clone());
        }
    }
    let Some(first) = front else {
        return Vec::new();
    };
    place.selected = pages.remove(&first).unwrap();
    pages
        .into_iter()
        .map(|(page, selected)| {
            Tab::from_place(Place {
                page,
                selected,
                revealed: place.revealed.clone(),
                ..Place::at(place.folder.clone())
            })
        })
        .collect()
}
