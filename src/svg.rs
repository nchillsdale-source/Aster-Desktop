//! Prepare bundled and imported SVG wallpapers for the desktop canvas.
//! Native SMIL and supported CSS keyframes share a timeline. A worker loads
//! the scene and renders its first frame before the canvas changes.
//!
//! Every prepared wallpaper includes that frame. An optional layer cache
//! lets the player animate suitable artwork without rebuilding the SVG on
//! each display tick.

mod affine;
mod animation;
mod css;
mod frames;
mod gpu;
mod layers;
mod player;
mod raster;
mod scene;
mod validate;

pub use player::{canvas_size, Motion, Player};
use scene::{Scene, MAX_BYTES};
use serde::{Deserialize, Serialize};
use std::{fs::OpenOptions, io::Read, os::unix::fs::OpenOptionsExt, path::PathBuf, sync::Arc};

pub const AURORA: &str = include_str!("../assets/wallpapers/aurora.svg");

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fit {
    #[default]
    Cover,
    Contain,
    Stretch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Playback {
    /// Zero follows the output's frame clock. Other values limit expensive
    /// SVG sampling. Smooth playback can fill the gaps at presentation time.
    pub fps: u8,
    pub smooth: bool,
    pub paused: bool,
    pub fit: Fit,
}

impl Default for Playback {
    fn default() -> Self {
        Self {
            fps: 0,
            smooth: true,
            paused: false,
            fit: Fit::Cover,
        }
    }
}

impl Playback {
    pub fn normalized(mut self) -> Self {
        if !matches!(self.fps, 0 | 12 | 20 | 30 | 60) {
            self.fps = 0;
        }
        self
    }
}

/// Prepare before replacing the displayed picture. A failed read, unsupported
/// animation, or renderer error therefore leaves the working canvas intact.
pub struct Prepared {
    scene: Arc<Scene>,
    first: cairo::ImageSurfaceDataOwned,
    layers: Option<layers::Batch>,
    pub original: Option<String>,
}

pub async fn prepare(
    path: Option<PathBuf>,
    size: (i32, i32),
    fit: Fit,
) -> Result<Prepared, String> {
    gio::spawn_blocking(move || {
        let original = if let Some(path) = path {
            // Check the opened handle to avoid racing a filename change, and
            // don't block the worker opening a pipe named like a wallpaper.
            let file = OpenOptions::new()
                .read(true)
                .custom_flags(libc::O_NONBLOCK)
                .open(path)
                .map_err(|e| format!("Cannot open this SVG. {e}"))?;
            if !file
                .metadata()
                .is_ok_and(|m| m.is_file() && m.len() <= MAX_BYTES as u64)
            {
                return Err("Choose a regular SVG file of 2 MiB or less".into());
            }
            let mut text = String::new();
            file.take(MAX_BYTES as u64 + 1)
                .read_to_string(&mut text)
                .map_err(|_| "Choose a readable UTF-8 SVG file")?;
            Some(text)
        } else {
            None
        };
        let scene = Arc::new(Scene::load(original.as_deref().unwrap_or(AURORA))?);
        let first = scene.render(0., size, fit)?;
        let layers = if scene.finished(0.) {
            None
        } else {
            layers::Batch::build(&scene.source, size)
        };
        Ok(Prepared {
            layers,
            scene,
            first,
            original,
        })
    })
    .await
    .map_err(|_| "The SVG renderer stopped unexpectedly")?
}
