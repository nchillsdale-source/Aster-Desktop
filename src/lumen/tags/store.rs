//! File operations, dialogs and monitors in different Lumen windows can
//! all access one tag file. Enqueue transactions in UI order, then do the
//! full read/modify/atomic write away from GTK. No worker when idle.
use super::*;
use std::{collections::VecDeque, io::Read, os::unix::fs::OpenOptionsExt};

pub(super) enum Request {
    Read,
    Set(Vec<(PathBuf, operations::Stamp)>, Option<Color>),
    Remove(PathBuf, Color),
    Relocate(Vec<Vec<(PathBuf, PathBuf)>>),
}

type Reply = io::Result<Tags>;
type Pending = (Request, Option<gio::GioFutureResult<Reply>>);
thread_local! {
    static QUEUE:RefCell<VecDeque<Pending>>=const{RefCell::new(VecDeque::new())};
    static BUSY:Cell<bool>=const{Cell::new(false)};
}

pub(super) async fn run(request: Request) -> Reply {
    gio::GioFuture::new(&(), move |_, _, send| {
        QUEUE.with_borrow_mut(|q| q.push_back((request, Some(send))));
        drain();
    })
    .await
}

/// Queue each move before GTK can process another window's action. Adjacent
/// moves can share one write, but keep each batch rename's swaps together.
pub(super) fn relocate(changes: Vec<(PathBuf, PathBuf)>) {
    QUEUE.with_borrow_mut(|queue| {
        if let Some((Request::Relocate(groups), None)) = queue.back_mut() {
            groups.push(changes);
        } else {
            queue.push_back((Request::Relocate(vec![changes]), None));
        }
    });
    drain();
}

fn drain() {
    if BUSY.with(|b| b.replace(true)) {
        return;
    }
    let hold = gio::Application::default().map(|app| app.hold());
    glib::spawn_future_local(async move {
        loop {
            if QUEUE.with_borrow(|q| matches!(q.front(), Some((Request::Relocate(_), _)))) {
                glib::timeout_future(Duration::from_millis(25)).await;
            }
            let Some((request, reply)) = QUEUE.with_borrow_mut(VecDeque::pop_front) else {
                break;
            };
            let result = gio::spawn_blocking(move || transaction(request))
                .await
                .unwrap_or_else(|_| Err(io::Error::other("Tag worker stopped.")));
            if let Some(reply) = reply {
                reply.resolve(result);
            } else if result.is_err() {
                eprintln!("Lumen could not update color tags after moving files.");
            }
        }
        BUSY.with(|b| b.set(false));
        drop(hold);
    });
}

fn transaction(request: Request) -> Reply {
    let mut tags = load(&config::directory().join(format!("{KEY}.json")))?;
    let changed = match request {
        Request::Read => false,
        Request::Set(items, color) => {
            let bins = operations::TrashPaths::load();
            for (path, stamp) in items {
                if bins.reserved(&path)
                    || network::transient(&path)
                    || !fs::symlink_metadata(&path)
                        .is_ok_and(|m| operations::Stamp::new(&m) == stamp)
                {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "Stale tag selection.",
                    ));
                }
                if let Some(c) = color {
                    tags.insert(path, c);
                } else {
                    tags.remove(&path);
                }
            }
            true
        }
        Request::Remove(path, color) => {
            // Don't undo a more recent change made from another window.
            if tags.get(&path) == Some(&color) {
                tags.remove(&path);
                true
            } else {
                false
            }
        }
        Request::Relocate(groups) => {
            let mut changed = false;
            for changes in groups {
                changed |= moved(&mut tags, &changes);
            }
            changed
        }
    };
    if changed {
        save(&tags)?;
    }
    Ok(tags)
}

fn load(path: &Path) -> io::Result<Tags> {
    let file = match fs::File::options()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
    {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Tags::new()),
        result => result?,
    };
    let meta = file.metadata()?;
    if !meta.is_file() || meta.len() > BYTES as u64 {
        return Err(io::Error::other("Invalid tag file."));
    }
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    file.take(BYTES as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > BYTES {
        return Err(io::Error::other("Tag storage limit."));
    }
    let rows: Rows = serde_json::from_slice(&bytes).map_err(io::Error::other)?;
    if rows.len() > LIMIT {
        return Err(io::Error::other("Too many tags."));
    }
    rows.into_iter()
        .map(|(uri, color)| {
            let path = model::local_uri(&uri)
                .filter(|p| p.file_name().is_some())
                .ok_or_else(|| io::Error::other("Invalid tag path."))?;
            Ok((path, color))
        })
        .collect()
}

fn save(tags: &Tags) -> io::Result<()> {
    if tags.len() > LIMIT {
        return Err(io::Error::other("Too many tags."));
    }
    // Encode arbitrary Unix filename bytes without ever displaying or
    // passing the encoded form to an external application.
    let rows = tags
        .iter()
        .map(|(path, color)| {
            let uri = glib::filename_to_uri(path, None).map_err(io::Error::other)?;
            Ok((uri.to_string(), *color))
        })
        .collect::<io::Result<Rows>>()?;
    let bytes = serde_json::to_vec(&rows).map_err(io::Error::other)?;
    if bytes.len() > BYTES {
        return Err(io::Error::other("Tag storage limit."));
    }
    config::write_bytes(&config::directory().join(format!("{KEY}.json")), &bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_redirects_overflow_and_malformed_tags() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("tags");
        assert!(load(&path).unwrap().is_empty());
        fs::write(&path, br#"[["file:///home/u/part%20one", "blue"]]"#).unwrap();
        assert_eq!(
            load(&path).unwrap()[Path::new("/home/u/part one")],
            Color::Blue
        );
        let link = temp.path().join("link");
        std::os::unix::fs::symlink(&path, &link).unwrap();
        assert!(load(&link).is_err());
        for record in [
            "invalid",
            r#"[["file:///home/u/../other","red"]]"#,
            r#"[["smb://server/share","blue"]]"#,
        ] {
            fs::write(&path, record).unwrap();
            assert!(load(&path).is_err());
        }
        fs::File::create(&path)
            .unwrap()
            .set_len(BYTES as u64 + 1)
            .unwrap();
        assert!(load(&path).is_err());
    }
}
