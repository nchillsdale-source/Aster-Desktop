//! GVolumeMonitor belongs to GTK's main context. Use its live objects and
//! capability flags throughout. Device names are only labels: an identical
//! name or mount path on another disk must never inherit a pending action.

use super::*;
use crate::launcher::actions as menus;
use icons::Icon;
mod space;
pub(super) use space::Space;

#[derive(Clone, PartialEq)]
enum Job {
    Mount(gio::Volume),
    Unmount(gio::Mount),
    EjectMount(gio::Mount),
    EjectVolume(gio::Volume),
    EjectDrive(gio::Drive),
}

impl Job {
    fn label(&self) -> &'static str {
        match self {
            Self::Mount(_) => "Mount and Open",
            Self::Unmount(_) => "Unmount",
            _ => "Eject",
        }
    }

    fn run(
        &self,
        window: &gtk::Window,
        token: &gio::Cancellable,
        done: impl FnOnce(Result<(), glib::Error>) + 'static,
    ) {
        // Let the normal GTK mount operation handle authentication. Never
        // force removal or offer to terminate a process holding files open.
        let flags = gio::MountUnmountFlags::NONE;
        let prompt = gio::MountOperation::NONE;
        match self {
            Self::Mount(volume) => {
                let auth = gtk::MountOperation::new(Some(window));
                volume.mount(gio::MountMountFlags::NONE, Some(&auth), Some(token), done);
            }
            Self::Unmount(m) => m.unmount_with_operation(flags, prompt, Some(token), done),
            Self::EjectMount(m) => m.eject_with_operation(flags, prompt, Some(token), done),
            Self::EjectVolume(v) => v.eject_with_operation(flags, prompt, Some(token), done),
            Self::EjectDrive(d) => d.eject_with_operation(flags, prompt, Some(token), done),
        }
    }
}

struct Device {
    title: String,
    root: Option<PathBuf>,
    location: Option<PathBuf>,
    jobs: Vec<Job>,
}

fn removable(root: &Path, home: &Path) -> bool {
    root.is_absolute() && root != Path::new("/") && !home.starts_with(root)
}

fn eject(mount: Option<&gio::Mount>, volume: Option<&gio::Volume>) -> Option<Job> {
    let drive = mount
        .and_then(|m| m.drive())
        .or_else(|| volume.and_then(|v| v.drive()));
    // Eject can affect the entire physical device. Ask users to unmount
    // other partitions first and leave the operating system disk alone.
    if drive.as_ref().is_some_and(|d| {
        d.volumes()
            .iter()
            .filter_map(|v| v.get_mount())
            .any(|m| Some(&m) != mount)
    }) {
        return None;
    }
    if let Some(m) = mount.filter(|m| m.can_eject()) {
        return Some(Job::EjectMount(m.clone()));
    }
    if let Some(v) = volume.filter(|v| v.can_eject()) {
        return Some(Job::EjectVolume(v.clone()));
    }
    drive.filter(|d| d.can_eject()).map(Job::EjectDrive)
}

fn devices(monitor: &gio::VolumeMonitor) -> Vec<Device> {
    let home = glib::home_dir();
    let mut all = Vec::new();
    for mount in monitor.mounts() {
        if mount.is_shadowed() {
            continue;
        }
        let Some(root) = mount.root().path().filter(|p| p != Path::new("/")) else {
            continue;
        };
        let Some(location) = mount
            .default_location()
            .path()
            .filter(|p| p.starts_with(&root))
        else {
            continue;
        };
        let mut jobs = Vec::new();
        if removable(&root, &home) {
            if mount.can_unmount() {
                jobs.push(Job::Unmount(mount.clone()));
            }
            jobs.extend(eject(Some(&mount), mount.volume().as_ref()));
        }
        all.push(Device {
            title: display(Path::new(mount.name().as_str())),
            root: Some(root),
            location: Some(location),
            jobs,
        });
    }
    for volume in monitor.volumes() {
        // Reject remote activation URIs and virtual network shares. A
        // physical device can have no local path until the mount succeeds.
        let root = volume.activation_root();
        if volume.get_mount().is_some()
            || root.as_ref().is_some_and(|file| !file.is_native())
            || (root.is_none()
                && volume.drive().is_none()
                && volume.identifier("unix-device").is_none())
        {
            continue;
        }
        let mut jobs = Vec::new();
        if volume.can_mount() {
            jobs.push(Job::Mount(volume.clone()));
        }
        jobs.extend(eject(None, Some(&volume)));
        if !jobs.is_empty() {
            all.push(Device {
                title: display(Path::new(volume.name().as_str())),
                root: None,
                location: None,
                jobs,
            });
        }
    }
    all
}

/// A disconnected mount point may now be an ordinary writable directory.
/// Remove stale history as well as active locations and selections. Keep
/// the other tabs and the user's persistent bookmarks unchanged.
fn detach(tab: &mut Tab, root: &Path, fallback: &Path) -> bool {
    for history in [&mut tab.back, &mut tab.forward] {
        history.retain_mut(|place| {
            place.selected.retain(|path| !path.starts_with(root));
            !place.within(root)
        });
    }
    if tab.place.within(root) {
        tab.place = Place::at(fallback.to_owned());
        true
    } else {
        tab.place.selected.retain(|path| !path.starts_with(root));
        false
    }
}

impl Browser {
    pub(super) fn connect_devices(self: &Rc<Self>) {
        self.connect_space();
        self.find_devices();
    }

    // The first GVolumeMonitor::get() synchronously activates the native
    // GVfs provider. Its cold start can take tens of seconds with sleeping
    // drives. Let the session bus do that asynchronously, then construct
    // the actual monitor on GTK's main thread as required by GIO.
    pub(super) fn find_devices(self: &Rc<Self>) {
        if self.volumes.get().is_some() || self.finding_devices.replace(true) {
            return;
        }
        let owner = Rc::downgrade(self);
        glib::MainContext::default().spawn_local(async move {
            let ready = if let Ok(bus) = gio::bus_get_future(gio::BusType::Session).await {
                bus.call_future(
                    Some("org.gtk.vfs.UDisks2VolumeMonitor"),
                    "/org/gtk/Private/RemoteVolumeMonitor",
                    "org.freedesktop.DBus.Peer",
                    "Ping",
                    None,
                    None,
                    gio::DBusCallFlags::NONE,
                    120_000,
                )
                .await
                .map_or_else(
                    |error| {
                        error
                            .message()
                            .contains("org.freedesktop.DBus.Error.ServiceUnknown")
                    },
                    |_| true,
                )
            } else {
                // GIO also has a native Unix backend without a session bus.
                true
            };
            glib::idle_add_local_once(move || {
                let Some(browser) = owner.upgrade().filter(|b| !b.closed.get()) else {
                    return;
                };
                browser.finding_devices.set(false);
                if ready {
                    browser.attach_devices();
                }
                browser.device_links();
            });
        });
    }

    fn attach_devices(self: &Rc<Self>) {
        let monitor = self.volumes.get_or_init(gio::VolumeMonitor::get);
        let refresh = glib::clone!(@weak self as browser => move ||browser.refresh_devices());
        for handler in [
            monitor.connect_mount_added(glib::clone!(@strong refresh => move |_,_|refresh())),
            monitor.connect_mount_changed(glib::clone!(@strong refresh => move |_,_|refresh())),
            monitor.connect_mount_removed(glib::clone!(@weak self as browser => move |_,mount|{
                if let Some(path)=mount.root().path(){browser.device_gone(&path);}
                browser.refresh_devices();
            })),
            monitor.connect_mount_pre_unmount(
                glib::clone!(@weak self as browser => move |_,mount|{
                    if mount.root().path().is_some_and(|root| browser.within(&root)) {
                        browser.preview.stop();
                    }
                }),
            ),
            monitor.connect_volume_added(glib::clone!(@strong refresh => move |_,_|refresh())),
            monitor.connect_volume_removed(glib::clone!(@strong refresh => move |_,_|refresh())),
            monitor.connect_volume_changed(glib::clone!(@strong refresh => move |_,_|refresh())),
            monitor.connect_drive_changed(move |_, _| refresh()),
        ] {
            self.connections
                .borrow_mut()
                .push((monitor.clone().upcast(), handler));
        }
    }

    /// One attachment may produce drive, volume and mount signals together.
    fn refresh_devices(self: &Rc<Self>) {
        if !self.device_refresh.replace(true) {
            self.drive_space.invalidate();
            glib::idle_add_local_once(glib::clone!(@weak self as browser =>move ||{
                browser.device_refresh.set(false);
                browser.device_links();
            }));
        }
    }

    // A drive arriving late must not tear down Places, its focused
    // bookmarks or the user's open Network menu.
    pub(super) fn device_links(self: &Rc<Self>) {
        if self.closed.get() {
            return;
        }
        let list = &self.view.drive_list;
        for child in list.children() {
            list.remove(&child);
        }
        self.drive_space.clear_rows();
        let root = PathBuf::from("/");
        let detail = space::label();
        let (row, button) = self.place_row(tr("File System"), Icon::Drive, false, Some(&detail));
        self.link_folder(&button, root.clone());
        self.drive_space.add(Some(root), &button, detail);
        list.add(&row);
        let Some(monitor) = self.volumes.get() else {
            let message = if self.finding_devices.get() {
                tr("Looking for drives…")
            } else {
                tr("Drives unavailable. Press F5 to retry.")
            };
            let status = ui::paragraph(message, "lumen-drive-space");
            status.set_widget_name("lumen-drive-status");
            status.set_width_chars(1);
            status.set_margin_start(10);
            status.set_margin_end(10);
            if let Some(info) = status.accessible() {
                info.set_role(gtk::atk::Role::Statusbar);
            }
            list.add(&status);
            list.show_all();
            self.refresh_space();
            return;
        };
        for device in devices(monitor) {
            let detail = space::label();
            let (row, button) = self.place_row(
                &device.title,
                Icon::Removable,
                !device.jobs.is_empty(),
                Some(&detail),
            );
            let root = device.root;
            let title = device.title;
            if let Some(path) = device.location {
                self.link_folder(&button, path.clone());
                // A display label can differ from the mount point. Keep
                // both available even when the sidebar truncates the label.
                button.set_tooltip_text(Some(&format!("{title}\n{}", display(&path))));
            } else if let Some(job) = device.jobs.iter().find(|j| matches!(j, Job::Mount(_))) {
                let hint = format!("Mount and Open {title}");
                button.set_tooltip_text(Some(&hint));
                if let Some(accessible) = button.accessible() {
                    accessible.set_name(&hint);
                }
                button.connect_clicked(glib::clone!(@weak self as browser,@strong job =>move |_|browser.start_device(job.clone(),None)));
            } else {
                button.set_tooltip_text(Some(&title));
                button.set_sensitive(false);
            }
            self.drive_space.add(root.clone(), &button, detail);
            if !device.jobs.is_empty() {
                let options = view::button(
                    "device",
                    "view-more-symbolic",
                    &format!("Device Actions for {title}"),
                );
                let jobs = device.jobs;
                options.connect_clicked(glib::clone!(@weak self as browser => move |anchor|{
                    let popup=menus::popup(&browser.view.places,anchor);
                    ui::accessible_name(&popup,&title);
                    let body=ui::vbox(2);
                    body.style_context().add_class("lumen-menu");
                    let name=ui::short(&title,"lumen-tools-heading",25);
                    name.set_margin_start(12);
                    body.add(&name);
                    for job in &jobs {
                        let icon=if matches!(job,Job::Mount(_)){"drive-removable-media-symbolic"}else{"media-eject-symbolic"};
                        body.add(&menus::action(&popup,icon,tr(job.label()),glib::clone!(@weak browser,@strong job,@strong root => move || {
                            browser.start_device(job.clone(),root.clone());
                        })));
                    }
                    browser.present_menu(&popup,&body,menu::Kind::Device);
                }));
                row.add(&options);
            }
            list.add(&row);
        }
        list.show_all();
        self.refresh_space();
    }

    fn start_device(self: &Rc<Self>, task: Job, root: Option<PathBuf>) {
        let Some(window) = self.window.upgrade().filter(|_| !self.closed.get()) else {
            return;
        };
        // Menus can outlive the sidebar row that opened them.
        let Some(monitor) = self.volumes.get() else {
            return;
        };
        let Some(device) = devices(monitor)
            .into_iter()
            .find(|d| d.root == root && d.jobs.contains(&task))
        else {
            self.notice("This device is no longer available for that action.");
            self.refresh_devices();
            return;
        };
        let verb = match task {
            Job::Mount(_) => "Mounting",
            Job::Unmount(_) => "Unmounting",
            _ => "Ejecting",
        };
        let Some(token) = self.operations.begin(&format!("{verb} {}…", device.title)) else {
            self.notice("Finish or cancel the current operation first.");
            return;
        };
        // GIO may report mount-removed before OR after completion. Keep
        // tracking the mount through both paths so a successful unmount
        // produces a single confirmation, not a second failure banner.
        self.releasing.replace(root.clone());
        let epoch = self.navigation.get();
        if root.as_ref().is_some_and(|r| self.within(r)) {
            self.cancel_scan();
            self.stop_monitor();
            self.preview.stop();
        }
        let owner = Rc::downgrade(self);
        task.clone().run(&window, &token, move |result| {
            let Some(browser) = owner.upgrade().filter(|b| !b.closed.get()) else {
                return;
            };
            browser.refresh_devices();
            match result {
                Ok(()) => {
                    let location = match &task {
                        Job::Mount(v) => v
                            .get_mount()
                            .filter(|m| {
                                browser
                                    .volumes
                                    .get()
                                    .is_some_and(|v| v.mounts().contains(m))
                            })
                            .and_then(|m| m.default_location().path()),
                        _ => None,
                    };
                    let action = match task {
                        Job::Mount(_) if location.is_some() => "Mounted",
                        Job::Mount(_) => "No local folder available for",
                        Job::Unmount(_) => "Unmounted",
                        _ => "Ejected",
                    };
                    browser
                        .operations
                        .finish(&format!("{action} {}", device.title), String::new());
                    // A late mount must not redirect a different tab.
                    if let Some(path) = location.filter(|_| browser.navigation.get() == epoch) {
                        browser.change(path);
                    } else if let Some(root) = root {
                        // A backend can complete before its removal signal.
                        browser.device_gone(&root);
                    }
                }
                Err(error) => {
                    let cancelled = error.matches(gio::IOErrorEnum::Cancelled)
                        || error.matches(gio::IOErrorEnum::FailedHandled);
                    let message = if cancelled {
                        "Device operation cancelled.".to_owned()
                    } else {
                        format!("Could not finish the operation on {}.", device.title)
                    };
                    browser.operations.finish(
                        &message,
                        if cancelled {
                            String::new()
                        } else {
                            error.to_string()
                        },
                    );
                    if root.is_some_and(|r| browser.within(&r)) {
                        browser.watch();
                        browser.refresh();
                    }
                }
            }
            browser.releasing.take();
        });
    }

    pub(super) fn device_gone(self: &Rc<Self>, root: &Path) {
        if self.closed.get() || !root.is_absolute() || root == Path::new("/") {
            return;
        }
        self.operations.device_gone(root);
        if self.current.borrow().is_some() {
            self.scan_departures.borrow_mut().push(root.to_owned());
        }
        self.detach_device(root);
    }

    pub(super) fn detach_device(self: &Rc<Self>, root: &Path) {
        let home = glib::home_dir();
        let fallback = if home.starts_with(root) {
            Path::new("/")
        } else {
            &home
        };
        let mut changed = false;
        let mut active = false;
        for (index, tab) in self.tabs.borrow_mut().iter_mut().enumerate() {
            if detach(tab, root, fallback) {
                changed = true;
                active |= index == self.active.get();
            }
        }
        // A collapsed pane keeps navigation state only. Its new place
        // will be loaded on the next F3, without waking a hidden monitor.
        if !self.view.root.get_visible() {
            return;
        }
        if active {
            self.restore();
            if self.releasing.borrow().as_deref() != Some(root) {
                self.notice("Device disconnected. The affected tabs moved to a safe location.");
            }
        } else if changed {
            self.tab_strip();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn protect_home_and_remove_only_locations_on_the_departed_mount() {
        let home = Path::new("/home/alex");
        for root in ["/", "/home", "/home/alex", "relative"] {
            assert!(!removable(Path::new(root), home));
        }
        let root = Path::new("/media/data");
        assert!(removable(root, home));
        let mut tab = Tab::new(PathBuf::from("/media/database"));
        tab.go(Place::at(root.join("folder")));
        tab.go(Place::at(root.join("nested")));
        tab.step(false);
        assert!(detach(&mut tab, root, home));
        assert_eq!(tab.place.folder, home);
        assert!(tab.forward.is_empty());
        assert!(tab.step(false));
        assert_eq!(tab.place.folder, Path::new("/media/database"));
        assert!(!detach(&mut tab, root, home));
    }
}
