//! Private app-to-app communication. Always pin the peer to its unique bus name.
use gio::DBusConnection;
use glib::{variant::ToVariant, Variant};
use std::{fs, os::unix::fs::MetadataExt};

const WAIT: i32 = 250;

async fn daemon(bus: &DBusConnection, method: &str, name: &str) -> Option<Variant> {
    bus.call_future(
        Some("org.freedesktop.DBus"),
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
        method,
        Some(&(name,).to_variant()),
        None,
        gio::DBusCallFlags::NO_AUTO_START,
        WAIT,
    )
    .await
    .ok()
    .map(|reply| reply.child_value(0))
}

// A well-known name alone isn't proof of identity. Check its unique
// owner with the bus, require this user and this exact installed executable,
// and address only that unique owner so a replacement cannot take delivery.
pub(crate) async fn peer(bus: &DBusConnection, name: &str) -> Option<String> {
    let unique = daemon(bus, "GetNameOwner", name).await?.get::<String>()?;
    let credentials = daemon(bus, "GetConnectionCredentials", &unique).await?;
    let dict = glib::VariantDict::new(Some(&credentials));
    let uid = dict.lookup::<u32>("UnixUserID").ok()??;
    let pid = dict.lookup::<u32>("ProcessID").ok()??;
    if uid != fs::metadata("/proc/self").ok()?.uid() {
        return None;
    }
    let identity = |m: fs::Metadata| (m.dev(), m.ino());
    let this = identity(fs::metadata("/proc/self/exe").ok()?);
    let other = identity(fs::metadata(format!("/proc/{pid}/exe")).ok()?);
    (this == other).then_some(unique)
}
