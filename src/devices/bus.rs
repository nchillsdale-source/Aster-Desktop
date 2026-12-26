//! Private, short-lived *system* bus connections. Never follow a session bus
//! address supplied by a project, use the host user's shell, or become an
//! authentication agent. A fresh sender also scopes a BlueZ discovery lease.
use super::model::{Job, Result, DENIED, STALE, TIMEOUT};
use gio::{DBusCallFlags, DBusConnection, DBusConnectionFlags};
use glib::{variant::FromVariant, ToVariant, Variant, VariantTy};
use std::{cell::Cell, collections::BTreeMap};

pub(super) use glib::variant::ObjectPath as Path;
pub(super) type Props = BTreeMap<String, Variant>;
pub(super) type Endpoint<'a> = (&'static str, &'a str, &'static str);
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
pub(super) const MISSING: &str = "The system service is unavailable.";
const TOO_LARGE: &str = "The service returned too much information. Try Refresh.";

pub(super) fn value<T: FromVariant>(props: &Props, name: &str) -> Option<T> {
    props.get(name)?.get()
}

pub(super) struct Bus<'a> {
    job: &'a Job,
    connection: Option<DBusConnection>,
    bytes: Cell<usize>,
}

impl<'a> Bus<'a> {
    pub fn open(job: &'a Job) -> Result<Self> {
        job.remaining()?;
        let connection = if cfg!(test) {
            None
        } else {
            if std::env::var_os("ASTER_TEST_MODE").is_some() {
                return Err(MISSING);
            }
            let flags = DBusConnectionFlags::AUTHENTICATION_CLIENT
                | DBusConnectionFlags::MESSAGE_BUS_CONNECTION;
            Some(
                DBusConnection::for_address_sync(
                    "unix:path=/run/dbus/system_bus_socket",
                    flags,
                    None,
                    Some(&job.cancel),
                )
                .map_err(|_| MISSING)?,
            )
        };
        Ok(Self {
            job,
            connection,
            bytes: Cell::new(0),
        })
    }

    pub fn call<T: FromVariant>(
        &self,
        endpoint: Endpoint<'_>,
        method: &'static str,
        args: impl ToVariant,
    ) -> Result<T> {
        let (service, path, interface) = endpoint;
        // A fresh login can have UPower installed but dormant. Opening
        // Power & battery is an explicit request to read that service.
        // Never bring up radios or restart a service to replay a write.
        let mut flags = if super::power::on_demand(service, method) {
            DBusCallFlags::NONE
        } else {
            DBusCallFlags::NO_AUTO_START
        };
        let interactive = matches!(
            method,
            "Pair"
                | "Connect"
                | "Disconnect"
                | "Set"
                | "SetBrightness"
                | "ActivateConnection"
                | "AddAndActivateConnection2"
        );
        if interactive {
            flags |= DBusCallFlags::ALLOW_INTERACTIVE_AUTHORIZATION;
        }
        let timeout = self
            .job
            .remaining()?
            .as_millis()
            .clamp(1, if interactive { 35_000 } else { 1_600 }) as i32;
        let signature = T::static_variant_type();
        let args = args.to_variant();
        let reply = if let Some(bus) = &self.connection {
            bus.call_sync(
                Some(service),
                path,
                interface,
                method,
                Some(&args),
                Some(&signature),
                flags,
                timeout,
                Some(&self.job.cancel),
            )
            .map_err(|error| failure(error.message()))?
        } else {
            #[cfg(test)]
            {
                self.job
                    .session
                    .fixture
                    .lock()
                    .unwrap()
                    .call(endpoint, method, &args)?
            }
            #[cfg(not(test))]
            {
                return Err(MISSING);
            }
        };
        self.decode(reply, &signature)
    }

    // Check byte bounds before converting arrays/dictionaries into allocated
    // Rust containers. The protocol itself also bounds incoming D-Bus frames.
    fn decode<T: FromVariant>(&self, raw: Variant, ty: &VariantTy) -> Result<T> {
        let total = self.bytes.get().saturating_add(raw.size());
        if raw.size() > 2 * 1024 * 1024 || total > 4 * 1024 * 1024 {
            return Err(TOO_LARGE);
        }
        self.bytes.set(total);
        if raw.type_() != ty {
            return Err(STALE);
        }
        raw.get().ok_or(STALE)
    }

    pub fn props(&self, (service, path, iface): Endpoint<'_>) -> Result<Props> {
        let (props,) = self.call((service, path, PROPERTIES), "GetAll", (iface,))?;
        Ok(props)
    }

    pub fn get<T: FromVariant>(
        &self,
        (service, path, iface): Endpoint<'_>,
        key: &str,
    ) -> Result<T> {
        let (value,): (Variant,) = self.call((service, path, PROPERTIES), "Get", (iface, key))?;
        value.get().ok_or(STALE)
    }

    pub fn set(
        &self,
        (service, path, iface): Endpoint<'_>,
        key: &str,
        value: impl ToVariant,
    ) -> Result<()> {
        self.call(
            (service, path, PROPERTIES),
            "Set",
            (iface, key, value.to_variant()),
        )
    }
}

// Never echo a remote error string. A service can include a device name,
// peer address or authorization data in the text of a failure.
fn failure(text: &str) -> &'static str {
    if [
        "AccessDenied",
        "NotAuthorized",
        "PermissionDenied",
        "NotPermitted",
        "AuthFailed",
    ]
    .iter()
    .any(|s| text.contains(s))
    {
        DENIED
    } else if text.contains("UnknownObject") || text.contains("DoesNotExist") {
        STALE
    } else if text.contains("ServiceUnknown") || text.contains("NameHasNoOwner") {
        MISSING
    } else if text.contains("UnknownConnection") || text.contains("NoSuitableConnection") {
        "No compatible profile. Try Join once or configure the connection with your desktop."
    } else if text.contains("Authentication") || text.contains("NoAgents") {
        "Authentication did not finish. Check the desktop’s connection or pairing prompt."
    } else if text.contains("Timeout") || text.contains("timed out") {
        TIMEOUT
    } else {
        "The service declined the request. Check the device and your desktop’s authorization prompts."
    }
}
