//! Optional text handoffs from Agent Center. Both entry points block and
//! belong on a worker. Discovery can never submit a turn or use credentials.
//! Each reviewed request gets a fresh process, profile, and working directory.
mod claude;
mod codex;
mod gemini;
mod process;
#[cfg(test)]
mod tests;

pub(crate) use process::Cancellation;
use process::{Identity, Runner};
use serde::{Deserialize, Serialize};
use std::{
    env, fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    sync::OnceLock,
};

// Keep secrets out of cloned Installations, persisted jobs, GTK strings
// and the default environment inherited by apps and terminal shells.
static SESSION_KEYS: OnceLock<Vec<(Client, String)>> = OnceLock::new();

/// Call once at the very start of main, before GTK or worker threads.
/// Remove malformed values as well. A key exported later cannot change a
/// queued job or authorize a provider that was unavailable at startup.
pub(crate) fn take_session_keys() {
    SESSION_KEYS.get_or_init(|| {
        [Client::Codex, Client::Claude, Client::Gemini]
            .into_iter()
            .filter_map(|client| {
                let name = client.key_env();
                let value = env::var(name);
                // SAFETY: only the single-threaded startup path can enter
                // this initializer. No other code is reading the environment.
                unsafe { env::remove_var(name) };
                let key = value.ok()?;
                (!key.is_empty() && key.bytes().all(|b| b.is_ascii_graphic()))
                    .then_some((client, key))
            })
            .collect()
    });
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Client {
    Codex,
    Claude,
    Gemini,
    Antigravity,
}

impl Client {
    pub(crate) const ALL: [Self; 4] = [Self::Codex, Self::Claude, Self::Gemini, Self::Antigravity];

    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Codex => "codex",
            Self::Claude => "claude",
            Self::Gemini => "gemini",
            Self::Antigravity => "antigravity",
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Codex => "Codex CLI",
            Self::Claude => "Claude Code",
            Self::Gemini => "Gemini CLI",
            Self::Antigravity => "Antigravity",
        }
    }

    pub(crate) fn key_env(self) -> &'static str {
        match self {
            Self::Codex => "CODEX_API_KEY",
            Self::Claude => "ANTHROPIC_API_KEY",
            Self::Gemini => "GEMINI_API_KEY",
            Self::Antigravity => "",
        }
    }

    fn session_key(self) -> Option<&'static str> {
        SESSION_KEYS
            .get()?
            .iter()
            .find_map(|(client, key)| (*client == self).then_some(key.as_str()))
    }

    fn executable(self) -> &'static str {
        match self {
            Self::Antigravity => "agy",
            _ => self.key(),
        }
    }
}

/// The same snapshot is carried from the review UI into the queue. Preserve
/// a file identity alongside the displayed path so a replacement, even with
/// the same version string, requires a fresh review.
#[derive(Clone, Debug)]
pub(crate) struct Installation {
    pub client: Client,
    pub path: PathBuf,
    pub version: String,
    pub model: String,
    identity: Identity,
}

impl Installation {
    pub(crate) fn key_present(&self) -> bool {
        self.client.session_key().is_some()
    }
}

fn locate(client: Client) -> Result<PathBuf, String> {
    if client == Client::Gemini {
        // Always select the reviewable release archive. A PATH-installed
        // Node launcher can import hundreds of mutable sibling files.
        let data = env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|dir| dir.is_absolute())
            .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
            .filter(|dir| dir.is_absolute())
            .ok_or("Set an absolute HOME or XDG_DATA_HOME for the Gemini bundle.")?;
        let file = data.join("aster-desktop/clients/gemini-cli-bundle.zip");
        if !file.is_file() {
            return Err(format!(
                "Save the official Gemini CLI 0.74.0 release ZIP at {} and refresh.",
                file.display()
            ));
        }
        return Ok(file);
    }
    // Never resolve a relative PATH entry against a project or the directory
    // from which the user happened to start Aster.
    let path = env::var_os("PATH").unwrap_or_default();
    let dirs = env::split_paths(&path)
        .chain(env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/bin")))
        .chain((client == Client::Codex).then(|| PathBuf::from("/usr/lib/chatgpt/resources")));
    native_path(client, dirs)
}

fn native_path(client: Client, dirs: impl Iterator<Item = PathBuf>) -> Result<PathBuf, String> {
    let mut wrapper = false;
    for dir in dirs.filter(|p| p.is_absolute()) {
        let path = dir.join(client.executable());
        if !fs::metadata(&path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0) {
            continue;
        }
        let path = path
            .canonicalize()
            .map_err(|_| "Cannot resolve this client’s executable.")?;
        // An npm wrapper is not a self-contained client. Keep looking
        // during discovery only. The user reviews the selected path, and
        // execution never chooses a substitute if that binary changes.
        if client == Client::Antigravity || process::supported_executable(&path)? {
            return Ok(path);
        }
        wrapper = true;
    }
    if wrapper {
        return Err(format!(
            "Install the standalone {} binary. Launcher scripts are unsupported.",
            client.label()
        ));
    }
    Err(format!(
        "{} was not found. Install the {} executable and refresh.",
        client.label(),
        client.executable()
    ))
}

pub(crate) fn probe(client: Client, cancel: &Cancellation) -> Result<Installation, String> {
    if cancel.is_cancelled() {
        return Err("Client check stopped.".into());
    }
    probe_at(client, &locate(client)?, cancel)
}

fn probe_at(client: Client, path: &Path, cancel: &Cancellation) -> Result<Installation, String> {
    if cancel.is_cancelled() {
        return Err("Client check stopped.".into());
    }
    // Detect unsupported products without starting them, even for --version.
    // An installed CLI alone is insufficient evidence of a text-only mode.
    if client == Client::Antigravity {
        return Err("Antigravity is installed. Its strict mode can still run task tools. Aster requires a tool-free session.".into());
    }
    let path = path
        .canonicalize()
        .map_err(|_| "Cannot resolve this client’s executable.")?;
    if path
        .to_str()
        .is_none_or(|s| s.contains(char::is_control) || !s.chars().all(crate::support::visible))
    {
        return Err("This client’s path cannot be displayed safely.".into());
    }
    let runner = Runner::open(client, &path, None, cancel)?;
    let (version, model) = if client == Client::Gemini {
        gemini::probe(&runner)?
    } else {
        native_probe(client, &runner)?
    };
    Ok(Installation {
        client,
        path,
        version,
        model,
        identity: runner.identity,
    })
}

fn native_probe(client: Client, runner: &Runner<'_>) -> Result<(String, String), String> {
    let reported = runner.output(&["--version"], &[], b"")?;
    let version = match client {
        Client::Claude => reported.trim().strip_suffix(" (Claude Code)"),
        Client::Codex => reported.trim().strip_prefix("codex-cli "),
        _ => None,
    }
    .filter(|v| {
        !v.is_empty()
            && v.len() <= 64
            && v.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b".+-".contains(&b))
    })
    .ok_or("This executable did not report a recognized client version.")?;
    let model = match client {
        Client::Claude => claude::probe(runner, version)?,
        Client::Codex => codex::probe(runner)?,
        _ => unreachable!(),
    };
    Ok((version.into(), model))
}

/// Check the exact reviewed text, including any appended public guidance.
/// Reject client command syntax instead of silently escaping a user's input.
pub(crate) fn preflight(client: Client, text: &str) -> Result<(), String> {
    if text.trim().is_empty() || text.contains('\0') || text.len() > 65536 {
        return Err("Review a nonempty text request of at most 64 KiB.".into());
    }
    if client == Client::Gemini {
        gemini::preflight(text)?;
    }
    Ok(())
}

pub(crate) fn run(
    installation: &Installation,
    prompt: &str,
    cancel: &Cancellation,
) -> Result<String, String> {
    if cancel.is_cancelled() {
        return Err("Client task stopped.".into());
    }
    let key = installation.client.session_key().ok_or_else(|| {
        format!(
            "Start Aster with {} set for {}.",
            installation.client.key_env(),
            installation.client.label()
        )
    })?;
    execute(installation, prompt, cancel, key)
}

/// This boundary makes it possible to exercise the entire adapter with a
/// disposable key in offline tests, without consulting a user's credentials.
fn execute(
    installation: &Installation,
    prompt: &str,
    cancel: &Cancellation,
    key: &str,
) -> Result<String, String> {
    preflight(installation.client, prompt)?;
    let runner = Runner::open(installation.client, &installation.path, Some(key), cancel)?;
    if runner.identity != installation.identity {
        return Err(
            "The client changed since review. Refresh it and review the task again.".into(),
        );
    }
    let result = match installation.client {
        Client::Claude => claude::run(&runner, prompt),
        Client::Codex => codex::run(&runner, &installation.model, prompt),
        Client::Gemini => gemini::run(&runner, prompt),
        _ => Err("This client cannot run an isolated task.".into()),
    };
    if cancel.is_cancelled() {
        return Err("Client task stopped.".into());
    }
    // Never use an error payload, stderr, or an incomplete response as
    // Markdown. In particular, suppress any accidentally echoed credential.
    validate(result?, key)
}

fn validate(reply: String, key: &str) -> Result<String, String> {
    if reply.trim().is_empty() || reply.contains('\0') || reply.contains(key) {
        return Err("The client did not return a usable text reply.".into());
    }
    if reply.len() > 65536 {
        return Err("The reply exceeded 64 KiB. Try asking for a shorter answer.".into());
    }
    Ok(reply)
}
