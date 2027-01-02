//! A single read-only snapshot for a user-selected report. GTK can round a
//! fractional scale to the next integer, so pair its logical sizes with the
//! actual output modes. No monitor names or calibration data enter a draft.
use super::{guard, layout::Layout};
use gio::prelude::*;
use std::{
    net::Shutdown,
    os::{
        fd::{AsRawFd, BorrowedFd},
        unix::net::UnixStream,
    },
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

fn describe(layout: &Layout, connectors: &[Option<String>]) -> Vec<String> {
    let mut lines = Vec::new();
    for (i, key) in connectors.iter().take(16).enumerate() {
        let Some(key) = key.as_deref().filter(|name| !name.is_empty()) else {
            continue;
        };
        let mut matching = layout
            .outputs
            .iter()
            .filter(|o| o.name == key && o.current.on);
        let Some(out) = matching.next() else {
            continue;
        };
        let c = out.current;
        if matching.next().is_some() || !c.mode.valid() || c.scale <= 0 {
            continue;
        }
        let mut detail = format!(
            "Aster #{} · {} · {:.1}%",
            i + 1,
            c.mode.resolution(),
            f64::from(c.scale) / 10.
        );
        if c.mode.mhz > 0 {
            detail.push_str(&format!(" · {}", c.mode.rate()));
        }
        if let Some(p) = c.picture.filter(|p| p.valid(out.picture_caps)) {
            if p.hdr {
                detail.push_str(&format!(
                    " · HDR10 {} nits · SDR {} nits",
                    p.peak, p.paper_white
                ));
            } else {
                detail.push_str(match p.profile {
                    1 => " · SDR · sRGB",
                    2 => " · SDR · ICC",
                    _ => " · SDR",
                });
            }
        }
        lines.push(detail);
    }
    lines
}

/// Always called off the GTK thread. Use the same endpoint and process
/// checks as Displays. A full socket backlog or a stalled compositor should
/// leave us with just the GTK information, never block report preparation.
pub(crate) fn readings(connectors: &[Option<String>], stop: &AtomicBool) -> Vec<String> {
    if connectors.iter().all(Option::is_none) || stop.load(Ordering::Acquire) {
        return Vec::new();
    }
    snapshot(connectors, stop).unwrap_or_default()
}
fn snapshot(connectors: &[Option<String>], stop: &AtomicBool) -> Option<Vec<String>> {
    let (scope, path) = guard::endpoint(true)?;
    let socket = gio::Socket::new(
        gio::SocketFamily::Unix,
        gio::SocketType::Stream,
        gio::SocketProtocol::Default,
    )
    .ok()?;
    socket.set_blocking(false);
    SocketExt::connect(
        &socket,
        &gio::UnixSocketAddress::new(&path),
        gio::Cancellable::NONE,
    )
    .ok()?;
    // SAFETY: socket remains live for the borrow. The protocol reader owns
    // only our duplicate. A separate handle can interrupt its round trips.
    let fd = unsafe { BorrowedFd::borrow_raw(socket.as_raw_fd()) }
        .try_clone_to_owned()
        .ok()?;
    let stream = UnixStream::from(fd);
    let abort = stream.try_clone().ok()?;
    let (done, completion) = mpsc::channel();
    let deadline = Instant::now() + Duration::from_millis(1350);
    std::thread::scope(|scope_threads| {
        let watchdog = std::thread::Builder::new()
            .spawn_scoped(scope_threads, move || {
                while !stop.load(Ordering::Acquire) && Instant::now() < deadline {
                    if !matches!(
                        completion.recv_timeout(Duration::from_millis(40)),
                        Err(mpsc::RecvTimeoutError::Timeout)
                    ) {
                        return;
                    }
                }
                let _ = abort.shutdown(Shutdown::Both);
            })
            .ok()?;
        let result = guard::attach(scope, stream).ok().and_then(|w| w.snapshot());
        let _ = done.send(());
        watchdog.join().ok()?;
        result.map(|layout| describe(&layout, connectors))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::displays::{picture, tests::sample};

    #[test]
    fn display_rows_match_connectors_and_do_not_include_names() {
        let mut layout = sample(3);
        let out = &mut layout.outputs[1];
        out.name = "Private output".into();
        out.current.scale = 1275;
        out.picture_caps = picture::HDR;
        out.current.picture = Some(picture::Picture {
            hdr: true,
            peak: 1050,
            paper_white: 210,
            ..Default::default()
        });
        layout.outputs[0].current.on = false;
        let names = [
            Some("Private output".into()),
            None,
            Some("DP-1".into()),
            Some("DP-3".into()),
        ];
        let result = describe(&layout, &names);
        assert_eq!(result.len(), 2);
        assert_eq!(
            result[0],
            "Aster #1 · 1920 × 1080 · 127.5% · 59.94 Hz · HDR10 1050 nits · SDR 210 nits"
        );
        assert_eq!(result[1], "Aster #4 · 1920 × 1080 · 100.0% · 59.94 Hz");
        let out = &mut layout.outputs[1];
        out.current.picture = Some(picture::Picture {
            profile: 1,
            ..Default::default()
        });
        assert!(!describe(&layout, &names)[0].contains("sRGB"));
        layout.outputs[1].picture_caps = picture::SRGB;
        assert!(describe(&layout, &names)[0].ends_with("SDR · sRGB"));
        assert!(readings(&names, &AtomicBool::new(true)).is_empty());
    }
}
