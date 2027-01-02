//! Prepare bundled and imported SVG wallpapers for the desktop canvas.
//! Native SMIL and supported CSS keyframes share a timeline. A worker loads
//! the scene and renders its first frame before the canvas changes.
//!
//! Preparation returns a complete first frame or all the reusable layers
//! needed to draw one, without rebuilding the SVG on each display tick.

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

pub use gpu::probe_graphics;
pub(crate) use gpu::software as software_renderer;
pub use player::{canvas_size, forced_cairo, GraphicsStatus, Motion, Player};
pub(crate) use raster::icon;
use scene::{Scene, MAX_BYTES};
use serde::{Deserialize, Serialize};
use std::{fs::OpenOptions, io::Read, os::unix::fs::OpenOptionsExt, path::PathBuf, sync::Arc};

pub const AURORA: &str = include_str!("../assets/wallpapers/aurora.svg");
pub const EMBERFALL: &str = include_str!("../assets/wallpapers/emberfall.svg");
pub const TIDELIGHT: &str = include_str!("../assets/wallpapers/tidelight.svg");
pub const STARVEIL: &str = include_str!("../assets/wallpapers/starveil.svg");

pub const JELLYLIGHT: &str = include_str!("../assets/wallpapers/jellylight.svg");
pub const CINDERGROVE: &str = include_str!("../assets/wallpapers/cindergrove.svg");
pub const PRISMFLOW: &str = include_str!("../assets/wallpapers/prismflow.svg");
pub const SUNSPOKE: &str = include_str!("../assets/wallpapers/sunspoke.svg");
pub const OVERTONE: &str = include_str!("../assets/wallpapers/overtone.svg");
pub const UMBRA: &str = include_str!("../assets/wallpapers/umbra.svg");

/// Flatten the first frame of a bundled scene in a worker. The locker
/// receives only pixels and never loads a user-supplied vector document.
pub(crate) fn lock_snapshot(xml: &'static str, size: (i32, i32)) -> Result<Vec<u8>, String> {
    let frame = Scene::load(xml)?
        .render(0.0, size, Fit::Cover)?
        .into_inner();
    let mut png = Vec::new();
    frame.write_to_png(&mut png).map_err(|e| e.to_string())?;
    Ok(png)
}

/// A gallery selection is a compile-time document. Only an explicit import
/// or the workspace's stored copy can request a read from the filesystem.
pub enum Input {
    Bundled(&'static str),
    File(PathBuf),
    Saved(u64, Option<String>),
}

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
    pixels: Pixels,
    pub original: Option<String>,
}

enum Pixels {
    Frame(cairo::ImageSurfaceDataOwned, Fit),
    Layers(layers::Batch),
}

pub async fn prepare(input: Input, size: (i32, i32), fit: Fit) -> Result<Prepared, String> {
    let jobs = crate::landscape::workers::current();
    gio::spawn_blocking(move || {
        let from_file = |file: std::fs::File| -> Result<_, String> {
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
            Ok((Scene::load(&text)?, Some(text)))
        };
        let (scene, original) = match input {
            Input::Bundled(xml) => (Scene::load(xml)?, None),
            Input::File(path) => {
                // Check the opened handle to avoid racing a filename change, and
                // don't block the worker opening a pipe named like a wallpaper.
                let file = OpenOptions::new()
                    .read(true)
                    .custom_flags(libc::O_NONBLOCK)
                    .open(path)
                    .map_err(|e| format!("Cannot open this SVG. {e}"))?;
                from_file(file)?
            }
            // Reopen only the private copy, inside its numeric project profile.
            Input::Saved(id, connector) => {
                let file = crate::config::open_wallpaper(id, connector.as_deref())
                    .map_err(|e| format!("Cannot open the saved SVG. {e}"))?;
                from_file(file)?
            }
        };
        let _drawing = jobs.begin().ok_or("The desktop is shutting down")?;
        let scene = Arc::new(scene);
        let animated = !scene.finished(0.);
        let frame = || scene.render(0., player::frame_size(size, animated), fit);
        // An import must pass a whole-document render before being saved.
        // Gallery scenes are validated at build/test time too. When all
        // their layers render, avoid building a second unused composite.
        let layers = animated
            .then(|| layers::Batch::build(&scene.source, size, fit))
            .flatten();
        let pixels = if let Some(layers) = layers {
            if original.is_some() {
                frame()?;
            }
            Pixels::Layers(layers)
        } else {
            Pixels::Frame(frame()?, fit)
        };
        Ok(Prepared {
            pixels,
            scene,
            original,
        })
    })
    .await
    .map_err(|_| "The SVG renderer stopped unexpectedly")?
}
