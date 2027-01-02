//! While the Browser page is mapped, ask live native hosts for a
//! snapshot. Always address the verified, unique connection for actions.
use super::{
    protocol::{Request, Snapshot, MAX_FRAME},
    registration::{self, Browser},
    IFACE, PATH, PREFIX,
};
use crate::session::peers::peer;
use gio::{DBusCallFlags, DBusConnection};
use glib::{variant::ToVariant, Variant};

pub(super) struct Source {
    pub owner: String,
    pub browser: Browser,
    pub snapshot: Snapshot,
}

async fn session() -> Option<DBusConnection> {
    gio::bus_get_future(gio::BusType::Session).await.ok()
}

async fn names(bus: &DBusConnection) -> Option<Vec<String>> {
    let reply = bus
        .call_future(
            Some("org.freedesktop.DBus"),
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus",
            "ListNames",
            None,
            None,
            DBusCallFlags::NO_AUTO_START,
            800,
        )
        .await
        .ok()?;
    let (all,) = reply.get::<(Vec<String>,)>()?;
    let mut hosts = all
        .into_iter()
        .filter(|n| {
            n.strip_prefix(PREFIX).is_some_and(|suffix| {
                suffix.len() == 32 && suffix.bytes().all(|b| b.is_ascii_hexdigit())
            })
        })
        .collect::<Vec<_>>();
    hosts.sort();
    Some(hosts)
}

async fn query(
    bus: &DBusConnection,
    owner: &str,
    method: &str,
    args: Option<&Variant>,
    timeout: i32,
) -> Option<Variant> {
    bus.call_future(
        Some(owner),
        PATH,
        IFACE,
        method,
        args,
        None,
        DBusCallFlags::NO_AUTO_START,
        timeout,
    )
    .await
    .ok()
}

async fn source(bus: &DBusConnection, name: &str) -> Option<Source> {
    let owner = peer(bus, name).await?;
    let reply = query(bus, &owner, "Snapshot", None, 600).await?;
    if reply.size() > MAX_FRAME + 128 {
        return None;
    }
    let (text,) = reply.get::<(String,)>()?;
    let (browser, snapshot): (Browser, Snapshot) = serde_json::from_str(&text).ok()?;
    (snapshot.valid() && browser.granted()).then_some(Source {
        owner,
        browser,
        snapshot,
    })
}

pub(super) async fn list() -> Option<(Vec<Source>, bool)> {
    if !registration::enabled() {
        return None;
    }
    let bus = session().await?;
    let names = names(&bus).await?;
    let mut sources = Vec::new();
    let mut partial = names.len() > 8;
    for name in names.iter().take(8) {
        match source(&bus, name).await {
            Some(item) => sources.push(item),
            None => partial = true,
        }
    }
    registration::enabled().then_some((sources, partial))
}

pub(super) async fn control(owner: &str, browser: Browser, request: &Request) -> bool {
    let Some(bus) = session().await else {
        return false;
    };
    if !owner.starts_with(':')
        || peer(&bus, owner).await.as_deref() != Some(owner)
        || !browser.granted()
    {
        return false;
    }
    let Ok(text) = serde_json::to_string(request) else {
        return false;
    };
    query(&bus, owner, "Control", Some(&(text,).to_variant()), 4700)
        .await
        .and_then(|reply| reply.get::<(bool,)>())
        == Some((true,))
}
