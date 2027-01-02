// SPDX-License-Identifier: MIT
//! Coupling of a connector's HDR signal to its first converted framebuffer.
//! Included in the pinned Smithay atomic surface module. A test allocates and
//! frees its own blob without changing either the live or the pending state.
use super::*;

type Hdr = ([u8; 32], u64);

#[derive(Debug)]
pub(super) struct Signal {
    fd: Arc<DrmDeviceInternal>,
    conn: connector::Handle,
    hdr: Option<Hdr>,
    blob: property::Value<'static>,
}

impl PartialEq for Signal {
    fn eq(&self, other: &Self) -> bool {
        self.conn == other.conn && self.hdr == other.hdr
    }
}

impl Drop for Signal {
    fn drop(&mut self) {
        if self.hdr.is_some() {
            let _ = self.fd.destroy_property_blob(self.blob.into());
        }
    }
}

impl State {
    pub(super) fn with_signal(
        &self,
        mut req: AtomicModeReq,
        mapping: &PropMapping,
        clear: bool,
    ) -> Result<AtomicModeReq, Error> {
        if let Some(signal) = self.signal.as_ref() {
            let conn = signal.conn;
            let clear = clear || !self.connectors.contains(&conn);
            let colorspace = if clear {
                0
            } else {
                signal.hdr.map_or(0, |(_, cs)| cs)
            };
            req.add_raw_property(
                conn.into(),
                mapping.conn_prop_handle(conn, "Colorspace")?,
                colorspace,
            );
            req.add_property(
                conn,
                mapping.conn_prop_handle(conn, "HDR_OUTPUT_METADATA")?,
                if clear {
                    property::Value::Blob(0)
                } else {
                    signal.blob
                },
            );
        }
        Ok(req)
    }
}

impl AtomicDrmSurface {
    pub(crate) fn picture_signal(
        &self,
        conn: connector::Handle,
        hdr: Option<Hdr>,
        test: bool,
    ) -> Result<(), Error> {
        if !self.active.load(Ordering::SeqCst) {
            return Err(Error::DeviceInactive);
        }
        let current = self.state.read().unwrap();
        let mut pending = self.pending.write().unwrap();
        if !pending.connectors.contains(&conn) {
            return Err(Error::UnknownConnector(conn));
        }
        if pending
            .signal
            .as_ref()
            .is_some_and(|s| s.conn == conn && s.hdr == hdr)
        {
            return Ok(());
        }
        if hdr.is_none() && current.signal.is_none() && pending.signal.is_none() {
            // Leave a stock SDR connector untouched. A driver may expose
            // both property names but refuse to set them on this display.
            // Clear a nonzero blob inherited from another session, though.
            let props = self.prop_mapping.read().unwrap();
            if let Ok(key) = props.conn_prop_handle(conn, "HDR_OUTPUT_METADATA")
                && self.fd.get_properties(conn).is_ok_and(|values| {
                    let (keys, data) = values.as_props_and_values();
                    keys.iter()
                        .zip(data)
                        .any(|(&k, &value)| k == key && value == 0)
                })
            {
                return Ok(());
            }
        }
        let blob = match &hdr {
            Some((bytes, _)) => self.fd.create_property_blob(bytes).map_err(|source| {
                Error::Access(AccessError {
                    errmsg: "Failed to create the HDR metadata blob",
                    dev: self.fd.dev_path(),
                    source,
                })
            })?,
            None => property::Value::Blob(0),
        };
        let signal = Arc::new(Signal {
            fd: self.fd.clone(),
            conn,
            hdr,
            blob,
        });
        if !test {
            // The render thread stages this immediately before drawing the
            // transformed frame. The actual commit is tested again by DRM.
            pending.signal = Some(signal);
            return Ok(());
        }
        let mut trial = pending.clone();
        trial.signal = Some(signal);
        let size = trial.mode.size();
        let fb = self.create_test_buffer(size, self.plane)?;
        let plane = PlaneState {
            handle: self.plane,
            config: Some(PlaneConfig {
                src: Rectangle::from_size(size.into()).to_f64(),
                dst: Rectangle::from_size((size.0 as i32, size.1 as i32).into()),
                transform: Transform::Normal,
                alpha: 1.0,
                damage_clips: None,
                fb: fb.fb,
                fence: None,
            }),
        };
        self.test_state_internal([plane], true, &current, &trial)
    }

    pub(crate) fn request_async_flip(&self, allow: bool) {
        self.async_flip.store(allow, Ordering::Relaxed);
    }

    // Async is a hint for a single page flip. Changes to modes, VRR,
    // colorimetry or plane configuration still take the ordinary path.
    pub(super) fn flip(&self, event: bool, req: AtomicModeReq) -> std::io::Result<()> {
        let mut flags = AtomicCommitFlags::NONBLOCK;
        if event {
            flags |= AtomicCommitFlags::PAGE_FLIP_EVENT;
        }
        if self.async_flip.swap(false, Ordering::Relaxed) && event {
            match self
                .fd
                .atomic_commit(flags | AtomicCommitFlags::PAGE_FLIP_ASYNC, req.clone())
            {
                Ok(()) => return Ok(()),
                Err(e) if matches!(e.raw_os_error(), Some(libc::EINVAL | libc::EOPNOTSUPP)) => {}
                Err(e) => return Err(e),
            }
        }
        self.fd.atomic_commit(flags, req)
    }
}
