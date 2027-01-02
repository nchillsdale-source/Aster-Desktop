//! Composite SVG wallpaper inside GTK's own framebuffer. Motion layers use
//! immutable textures until output size or scale changes. Scenes that change
//! shape or color reuse two full-frame textures, one for each end of a blend.
//! Only newly rendered source images cross from CPU to GPU.
//!
//! GTK owns the context and calls this code on the main thread. The player
//! retains its Cairo buffers and timeline throughout, including while an
//! area is unrealized, so falling back never means reloading the artwork.

pub(crate) mod carousel;
use super::frames::{Blend, Frame};
use gtk::prelude::*;
use libloading::Library;
use std::{
    cell::{Cell, RefCell},
    ffi::{c_char, c_void, CStr, CString},
    ptr,
    rc::{Rc, Weak},
};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Pose {
    /// Cairo order [xx, yx, xy, yy, x0, y0]. Maps texture pixel coordinates
    /// (origin at top left) to logical coordinates in the wallpaper widget.
    pub matrix: [f32; 6],
    /// Layer opacity from 0.0 through 1.0, applied to premultiplied RGBA.
    pub opacity: f32,
    /// Optional [x, y, width, height] in logical widget coordinates, after
    /// transformation. Use the artwork viewport here for letterboxed fits.
    pub clip: Option<[f32; 4]>,
}

/// Sample on demand. A repeated draw can be caused by a resize or remap,
/// even when the animation clock is paused.
pub(super) enum Sample {
    Layers(Rc<Vec<cairo::ImageSurface>>, Rc<[Pose]>),
    Frames(Blend),
}

pub(super) enum State {
    Waiting,
    Active(String),
    Failed(String),
}

/// Only report active acceleration after a successful draw, never just
/// because GTK created a widget. An unrealized area loses its GL resources.
pub(super) fn area(
    frame: impl Fn(i32, i32) -> Sample + 'static,
    report: impl Fn(&gtk::GLArea, State) + 'static,
    fallback: impl Fn(&cairo::Context, i32, i32) + 'static,
) -> gtk::GLArea {
    build(frame, report, false, fallback)
}

fn build(
    frame: impl Fn(i32, i32) -> Sample + 'static,
    report: impl Fn(&gtk::GLArea, State) + 'static,
    allow_software: bool,
    fallback: impl Fn(&cairo::Context, i32, i32) + 'static,
) -> gtk::GLArea {
    let area = gtk::GLArea::new();
    // GTK 3's Wayland backend inherits the shared window context's API.
    // It requests ES major version 3 for an ES context. Validate the real
    // version after activation and choose the corresponding GLSL below.
    area.set_required_version(3, 2);
    area.set_auto_render(false);
    area.set_has_alpha(false);
    area.set_hexpand(true);
    area.set_vexpand(true);

    let state = Rc::new(RefCell::new(None));
    let report = Rc::new(report);
    let fail = {
        let sent = Rc::new(Cell::new(false));
        let report = report.clone();
        move |area: &gtk::GLArea, message| {
            // Removing a child during GTK's draw or realize would invalidate
            // that operation. A detached area can also disappear before idle.
            if !sent.replace(true) {
                let report = report.clone();
                let owner = area.downgrade();
                glib::idle_add_local_once(move || {
                    if let Some(area) = owner.upgrade() {
                        report(&area, State::Failed(message));
                    }
                });
            }
        }
    };
    // Realize is important even if render never fires. GTK can fail to
    // create a context, in which case it suppresses the render signal.
    let start = state.clone();
    let failed = fail.clone();
    area.connect_realize(move |area| {
        area.make_current();
        if let Some(error) = area.error() {
            failed(area, error.to_string());
            return;
        }
        let Some(context) = area.context() else {
            failed(area, "OpenGL context unavailable".into());
            return;
        };
        match Renderer::new(context, allow_software) {
            Ok(renderer) => {
                start.replace(Some(renderer));
                area.queue_render();
            }
            Err(reason) => failed(area, reason),
        }
    });
    // GTK may paint the new workspace before the idle handler can replace
    // a rejected GL area. Render the same wallpaper through Cairo for that
    // interval instead of compositing an empty GL buffer under glass.
    let ready = state.clone();
    area.connect_draw(move |area, cr| {
        if ready.borrow().is_some() {
            return glib::Propagation::Proceed;
        }
        fallback(cr, area.allocated_width(), area.allocated_height());
        glib::Propagation::Stop
    });

    let active = state.clone();
    let rendered = report.clone();
    area.connect_render(move |area, _| {
        let width = area.allocated_width().max(1);
        let height = area.allocated_height().max(1);
        let mut active = active.borrow_mut();
        if let Some(renderer) = active.as_mut() {
            let sample = frame(width, height);
            match renderer.draw(width, height, area.scale_factor(), &sample) {
                Ok(()) => {
                    // The renderer description is needed only once per context.
                    if let Some(description) = renderer.description.take() {
                        rendered(area, State::Active(description));
                    }
                }
                Err(reason) => {
                    active.take();
                    fail(area, reason);
                }
            }
        }
        glib::Propagation::Stop
    });
    area.connect_unrealize(move |area| {
        if state.borrow().is_some() {
            area.make_current();
            state.take();
        }
        report(area, State::Waiting);
    });
    area
}

/// Test the same context, shader and texture requirements as playback,
/// without changing the active wallpaper or allocating a full-size canvas.
/// GDK retains a GL paint context on the first window used for GL. Keep it
/// off the user's settings window by realizing a tiny, never-mapped window.
pub fn probe_graphics(widget: &impl IsA<gtk::Widget>) -> Result<String, String> {
    let screen = widget.screen().ok_or("Graphics display unavailable")?;
    let window = gtk::Window::new(gtk::WindowType::Popup);
    window.set_screen(&screen);
    window.set_default_size(1, 1);
    window.realize();
    let previous = gdk::GLContext::current();
    let result = (|| {
        let display = window.window().ok_or("Cannot prepare a graphics check")?;
        let context = display.create_gl_context().map_err(|e| e.to_string())?;
        context.set_required_version(3, 2);
        context.realize().map_err(|e| e.to_string())?;
        context.make_current();
        let pixel =
            cairo::ImageSurface::create(cairo::Format::ARgb32, 1, 1).map_err(|e| e.to_string())?;
        let mut renderer = Renderer::new(context, false)?;
        renderer.upload(0, &pixel, None)?;
        renderer
            .description
            .take()
            .ok_or_else(|| "Unknown OpenGL renderer".into())
    })();
    if let Some(context) = previous {
        context.make_current();
    } else {
        gdk::GLContext::clear_current();
    }
    window.close();
    result
}

struct Texture {
    id: u32,
    width: i32,
    height: i32,
    serial: Option<u64>,
}

impl Pose {
    /// Convert a unit quad to clip space. Combining texture dimensions with
    /// the pose here saves separate size uniforms and handles rotations and
    /// shears. The clip-space Y axis runs up, while the SVG's runs down.
    fn transform(&self, layer: &Texture, width: i32, height: i32) -> [f32; 9] {
        let [xx, yx, xy, yy, x0, y0] = self.matrix;
        let (sx, sy) = (2.0 / width as f32, -2.0 / height as f32);
        let (w, h) = (layer.width as f32, layer.height as f32);
        // GLSL matrices are column-major.
        [
            sx * xx * w,
            sy * yx * w,
            0.,
            sx * xy * h,
            sy * yy * h,
            0.,
            sx * x0 - 1.,
            sy * y0 + 1.,
            1.,
        ]
    }
}

/// GTK sizes are logical pixels. GL scissor rectangles use physical pixels
/// and their origin is at the lower left. Clamp before computing extents.
fn scissor([x, y, w, h]: [f32; 4], width: i32, height: i32, scale: i32) -> [i32; 4] {
    let px = |value: f32, limit| ((value * scale as f32).round() as i32).clamp(0, limit);
    let (left, top) = (px(x, width), px(y, height));
    let (right, bottom) = (px(x + w, width), px(y + h, height));
    [
        left,
        height - bottom,
        (right - left).max(0),
        (bottom - top).max(0),
    ]
}

/// Shared with Desktop Effects. Only label recognized software drivers.
/// An unfamiliar OpenGL driver name alone cannot prove GPU acceleration.
pub(crate) fn software(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    [
        "llvmpipe",
        "softpipe",
        "swrast",
        "software",
        "swiftshader",
        "lavapipe",
        "basic render",
    ]
    .iter()
    .any(|s| name.contains(s))
}

// These are fixed program sources. The SVG and animation values never
// become shader code. gl_VertexID generates a four-corner triangle strip,
// avoiding vertex buffers, per-frame allocations and attribute bindings.
const VERTEX: &str = r#"
uniform mat3 transform;
out vec2 uv;
void main() {
    uv = vec2(gl_VertexID & 1, gl_VertexID >> 1);
    gl_Position = vec4((transform * vec3(uv, 1.0)).xy, 0.0, 1.0);
}
"#;

const FRAGMENT: &str = r#"
uniform sampler2D layer;
uniform float opacity;
in vec2 uv;
out vec4 color;
void main() {
    color = texture(layer, uv).CHANNELS * opacity;
}
"#;

struct Renderer {
    gl: Gl,
    context: gdk::GLContext,
    program: u32,
    vao: u32,
    transform: i32,
    opacity: i32,
    textures: Vec<Texture>,
    uploaded: Weak<Vec<cairo::ImageSurface>>,
    limit: i32,
    description: Option<String>,
}

impl Renderer {
    fn new(context: gdk::GLContext, allow_software: bool) -> Result<Self, String> {
        Self::build(context, allow_software, VERTEX, FRAGMENT)
    }

    fn build(
        context: gdk::GLContext,
        allow_software: bool,
        vertex: &'static str,
        fragment: &'static str,
    ) -> Result<Self, String> {
        if gdk::GLContext::current().as_ref() != Some(&context) {
            return Err("Cannot activate the wallpaper GL context".into());
        }
        let es = context.uses_es();
        let minimum = if es { (3, 0) } else { (3, 2) };
        if context.version() < minimum {
            return Err("Wallpaper acceleration needs OpenGL 3.2 or OpenGL ES 3".into());
        }
        let gl = Gl::load()?;
        // SAFETY: GTK made this context current. GL owns its NUL-terminated
        // renderer string, which is only borrowed during initialization.
        let name = unsafe { (*gl.GetString)(GL_RENDERER) };
        if name.is_null() {
            return Err("No OpenGL renderer available".into());
        }
        let name = unsafe { CStr::from_ptr(name.cast()) }.to_string_lossy();
        let name = name.trim();
        if name.is_empty() {
            return Err("Unknown OpenGL renderer".into());
        }
        let (major, minor) = context.version();
        let api = if es { "OpenGL ES" } else { "OpenGL" };
        let description = format!("{api} {major}.{minor} · {name}");
        if !allow_software && software(name) {
            return Err(format!("OpenGL is using a software renderer ({name})"));
        }

        let mut limit = 0;
        // SAFETY: With a current context this limit is a single GL integer.
        unsafe { (*gl.GetIntegerv)(GL_MAX_TEXTURE_SIZE, &mut limit) };

        // Every handle is recorded immediately. Drop can unwind any partial
        // initialization, including shader errors and out-of-memory uploads.
        let mut renderer = Self {
            gl,
            context,
            program: 0,
            vao: 0,
            transform: -1,
            opacity: -1,
            textures: Vec::new(),
            uploaded: Weak::new(),
            limit,
            description: Some(description),
        };
        renderer.compile(es, vertex, fragment)?;
        Ok(renderer)
    }

    fn compile(
        &mut self,
        es: bool,
        vertex: &'static str,
        fragment: &'static str,
    ) -> Result<(), String> {
        let gl = &self.gl;
        let version = if es {
            "#version 300 es\nprecision highp float;\n"
        } else {
            "#version 150\n"
        };
        // Cairo ARgb32 is native-endian 0xAARRGGBB. Upload bytes as RGBA,
        // available on both GL and GLES, then swizzle in the fragment shader.
        let channels = if cfg!(target_endian = "little") {
            "bgra"
        } else {
            "gbar"
        };
        let fragment = fragment.replace("CHANNELS", channels);
        // SAFETY: Only static strings are compiled. OpenGL copies the source
        // during ShaderSource. The status outputs are single GL integers.
        unsafe {
            self.program = (*gl.CreateProgram)();
            if self.program == 0 {
                return Err("Could not allocate a wallpaper GL program".into());
            }
            for (kind, source) in [(GL_VERTEX_SHADER, vertex), (GL_FRAGMENT_SHADER, &fragment)] {
                let shader = (*gl.CreateShader)(kind);
                if shader == 0 {
                    return Err("Could not allocate a wallpaper shader".into());
                }
                let source = CString::new(format!("{version}{source}")).unwrap();
                (*gl.ShaderSource)(shader, 1, &source.as_ptr(), ptr::null());
                (*gl.CompileShader)(shader);
                let mut ok = 0;
                (*gl.GetShaderiv)(shader, GL_COMPILE_STATUS, &mut ok);
                if ok == 0 {
                    (*gl.DeleteShader)(shader);
                    return Err("Could not compile a wallpaper shader".into());
                }
                (*gl.AttachShader)(self.program, shader);
                (*gl.DeleteShader)(shader); // retained by the program until cleanup
            }
            (*gl.LinkProgram)(self.program);
            let mut linked = 0;
            (*gl.GetProgramiv)(self.program, GL_LINK_STATUS, &mut linked);
            if linked == 0 {
                return Err("Could not link the wallpaper shaders".into());
            }
            self.transform = (*gl.GetUniformLocation)(self.program, c"transform".as_ptr());
            self.opacity = (*gl.GetUniformLocation)(self.program, c"opacity".as_ptr());
            // Samplers initially address texture unit 0 in a linked program.
            (*gl.GenVertexArrays)(1, &mut self.vao);
            if self.transform < 0 || self.opacity < 0 || self.vao == 0 {
                return Err("Incomplete wallpaper shader setup".into());
            }
        }
        gl.check("initialization")
    }

    /// Allocate a texture slot on first use. During playback, updating an
    /// existing slot of the same dimensions only changes its pixel data.
    fn upload(
        &mut self,
        slot: usize,
        image: &cairo::ImageSurface,
        serial: Option<u64>,
    ) -> Result<(), String> {
        let gl = &self.gl;
        let (width, height, stride) = (image.width(), image.height(), image.stride());
        if image.format() != cairo::Format::ARgb32
            || !(1..=self.limit).contains(&width)
            || !(1..=self.limit).contains(&height)
            || stride % 4 != 0
            || stride / 4 < width
        {
            return Err("The wallpaper exceeds this device's texture limits".into());
        }
        // SAFETY: The context is current. Record every generated name
        // immediately so a later failure releases even a partial allocation.
        unsafe {
            (*gl.ActiveTexture)(GL_TEXTURE0);
            if slot == self.textures.len() {
                let mut id = 0;
                (*gl.GenTextures)(1, &mut id);
                if id == 0 {
                    return Err("Could not allocate a wallpaper texture".into());
                }
                self.textures.push(Texture {
                    id,
                    width: 0,
                    height: 0,
                    serial: None,
                });
                (*gl.BindTexture)(GL_TEXTURE_2D, id);
                for key in [GL_TEXTURE_MIN_FILTER, GL_TEXTURE_MAG_FILTER] {
                    (*gl.TexParameteri)(GL_TEXTURE_2D, key, GL_LINEAR);
                }
                for key in [GL_TEXTURE_WRAP_S, GL_TEXTURE_WRAP_T] {
                    (*gl.TexParameteri)(GL_TEXTURE_2D, key, GL_CLAMP_TO_EDGE);
                }
            } else {
                (*gl.BindTexture)(GL_TEXTURE_2D, self.textures[slot].id);
            }
            // GL must read the borrowed slice as bytes, never an offset
            // into a pixel buffer. Row length counts pixels, including pad.
            (*gl.BindBuffer)(GL_PIXEL_UNPACK_BUFFER, 0);
            (*gl.PixelStorei)(GL_UNPACK_ALIGNMENT, 4);
            (*gl.PixelStorei)(GL_UNPACK_SKIP_ROWS, 0);
            (*gl.PixelStorei)(GL_UNPACK_SKIP_PIXELS, 0);
            (*gl.PixelStorei)(GL_UNPACK_ROW_LENGTH, stride / 4);
        }
        let texture = &mut self.textures[slot];
        let upload = image.with_data(|bytes| {
            // SAFETY: The validated format and stride provide height rows
            // of at least width RGBA pixels. GL finishes reading before the
            // callback returns. Reuse storage only if both dimensions match.
            unsafe {
                let data = bytes.as_ptr().cast();
                if (texture.width, texture.height) == (width, height) {
                    (*gl.TexSubImage2D)(
                        GL_TEXTURE_2D,
                        0,
                        0,
                        0,
                        width,
                        height,
                        GL_RGBA,
                        GL_UNSIGNED_BYTE,
                        data,
                    );
                } else {
                    (*gl.TexImage2D)(
                        GL_TEXTURE_2D,
                        0,
                        GL_RGBA8,
                        width,
                        height,
                        0,
                        GL_RGBA,
                        GL_UNSIGNED_BYTE,
                        data,
                    );
                }
            }
        });
        // SAFETY: Leave GTK's default row length in place on every path.
        unsafe {
            (*gl.PixelStorei)(GL_UNPACK_ROW_LENGTH, 0);
            (*gl.BindTexture)(GL_TEXTURE_2D, 0);
        }
        upload.map_err(|e| e.to_string())?;
        gl.check("texture upload")?;
        texture.width = width;
        texture.height = height;
        texture.serial = serial;
        Ok(())
    }

    /// Reuse the right-hand endpoint as the next left-hand endpoint. A
    /// strict frame cap may need just slot zero. A previously allocated
    /// second texture stays available for the next interpolated sample.
    fn prepare_frame(&mut self, slot: usize, frame: &Frame) -> Result<(), String> {
        let same = |texture: &Texture| texture.serial == Some(frame.serial);
        if self.textures.get(slot).is_some_and(same) {
            return Ok(());
        }
        if slot == 0 && self.textures.get(1).is_some_and(same) {
            self.textures.swap(0, 1);
            return Ok(());
        }
        self.upload(slot, &frame.image, Some(frame.serial))
    }

    fn draw(&mut self, width: i32, height: i32, scale: i32, sample: &Sample) -> Result<(), String> {
        if gdk::GLContext::current().as_ref() != Some(&self.context) {
            return Err("Wallpaper GL context is no longer current".into());
        }
        let pair;
        let poses: &[Pose] = match sample {
            Sample::Layers(images, poses) => {
                if poses.len() != images.len() {
                    return Err("Wallpaper pose count changed".into());
                }
                // One shared image set per completed resize. The weak
                // identity prevents allocator address reuse without keeping
                // the previous pixels alive. Reuse the context and shaders.
                if self.uploaded.as_ptr() != Rc::as_ptr(images) {
                    while self.textures.len() > images.len() {
                        let texture = self.textures.pop().unwrap();
                        // SAFETY: This renderer owns the texture and the
                        // GTK render callback made its context current.
                        unsafe { (*self.gl.DeleteTextures)(1, &texture.id) };
                    }
                    for (slot, image) in images.iter().enumerate() {
                        self.upload(slot, image, None)?;
                    }
                    self.uploaded = Rc::downgrade(images);
                }
                poses
            }
            Sample::Frames(blend) => {
                // The SVG worker already applied the selected fit, including
                // any letterboxing. Scale the complete frame to the viewport.
                let fill = |image: &Frame, opacity| Pose {
                    matrix: [
                        width as f32 / image.image.width() as f32,
                        0.,
                        0.,
                        height as f32 / image.image.height() as f32,
                        0.,
                        0.,
                    ],
                    opacity,
                    clip: None,
                };
                self.prepare_frame(0, &blend.first)?;
                let first = fill(&blend.first, 1.);
                if let Some((next, opacity)) = &blend.next {
                    self.prepare_frame(1, next)?;
                    pair = [first, fill(next, *opacity as f32)];
                    &pair
                } else {
                    pair = [first, first];
                    &pair[..1]
                }
            }
        };
        let gl = &self.gl;
        let (w, h) = (width.saturating_mul(scale), height.saturating_mul(scale));
        let mut valid = true;
        let mut clip = None;
        // SAFETY: GtkGLArea's render signal supplies its current context and
        // framebuffer. The shader, VAO and textures belong to that context.
        unsafe {
            (*gl.Viewport)(0, 0, w, h);
            (*gl.Disable)(GL_SCISSOR_TEST);
            (*gl.ClearColor)(12. / 255., 20. / 255., 37. / 255., 1.);
            (*gl.Clear)(GL_COLOR_BUFFER_BIT);
            (*gl.UseProgram)(self.program);
            (*gl.BindVertexArray)(self.vao);
            (*gl.ActiveTexture)(GL_TEXTURE0);
            (*gl.Enable)(GL_BLEND);
            // The Cairo inputs are already premultiplied. Multiplying RGB
            // by alpha a second time would add fringes to antialiased edges.
            (*gl.BlendFunc)(GL_ONE, GL_ONE_MINUS_SRC_ALPHA);
            for (layer, pose) in self.textures.iter().zip(poses) {
                let transform = pose.transform(layer, width, height);
                if !pose.opacity.is_finite()
                    || !transform.iter().all(|v| v.is_finite())
                    || pose
                        .clip
                        .is_some_and(|clip| clip.iter().any(|v| !v.is_finite()))
                {
                    // Restore GL state before handing control back to GTK.
                    valid = false;
                    break;
                }
                if pose.opacity <= 0. {
                    continue;
                }
                // Every layer of a letterboxed wallpaper usually shares
                // one viewport. Change the scissor only at its boundaries.
                if pose.clip != clip {
                    clip = pose.clip;
                    if let Some(rect) = clip {
                        let [x, y, width, height] = scissor(rect, w, h, scale);
                        (*gl.Enable)(GL_SCISSOR_TEST);
                        (*gl.Scissor)(x, y, width, height);
                    } else {
                        (*gl.Disable)(GL_SCISSOR_TEST);
                    }
                }
                (*gl.BindTexture)(GL_TEXTURE_2D, layer.id);
                (*gl.UniformMatrix3fv)(self.transform, 1, 0, transform.as_ptr());
                (*gl.Uniform1f)(self.opacity, pose.opacity.min(1.));
                (*gl.DrawArrays)(GL_TRIANGLE_STRIP, 0, 4);
            }
            (*gl.Disable)(GL_SCISSOR_TEST);
            (*gl.Disable)(GL_BLEND);
            (*gl.BindTexture)(GL_TEXTURE_2D, 0);
            (*gl.BindVertexArray)(0);
            (*gl.UseProgram)(0);
        }
        if !valid {
            return Err("Invalid wallpaper transform".into());
        }
        gl.check("drawing")
    }
}

impl Drop for Renderer {
    fn drop(&mut self) {
        // A lost context owns its own cleanup. Never delete names from a
        // different GLArea, where identical numeric names can mean something else.
        if gdk::GLContext::current().as_ref() != Some(&self.context) {
            return;
        }
        // SAFETY: These names were created by this renderer in this context.
        unsafe {
            for texture in &self.textures {
                (*self.gl.DeleteTextures)(1, &texture.id);
            }
            if self.vao != 0 {
                (*self.gl.DeleteVertexArrays)(1, &self.vao);
            }
            if self.program != 0 {
                (*self.gl.DeleteProgram)(self.program);
            }
        }
    }
}

// GTK 3 already uses libepoxy to dispatch OpenGL calls. Each epoxy_gl*
// export is a data symbol containing a lazily resolved function pointer.
// See https://github.com/anholt/libepoxy/blob/master/src/gen_dispatch.py
// Resolve the narrow set of core calls once per renderer. Retain the library
// for the entire lifetime of the pointers and fail cleanly on missing symbols.
macro_rules! dispatch {
    ($( $name:ident ( $( $arg:ty ),* ) $( -> $result:ty )?; )*) => {
        #[allow(non_snake_case)]
        struct Gl {
            $( $name: *const unsafe extern "C" fn($($arg),*) $( -> $result )?, )*
            _epoxy: Library,
        }
        impl Gl {
            fn load() -> Result<Self, String> {
                // SAFETY: The declarations below follow the public OpenGL ABI.
                // Retain the address of each dispatch slot. Epoxy replaces its
                // initial resolver with a fast pointer on the first GL call.
                unsafe {
                    let lib = Library::new("libepoxy.so.0").map_err(|e| e.to_string())?;
                    Ok(Self {
                        $( $name: *lib.get::<*const unsafe extern "C" fn($($arg),*) $( -> $result )?>(
                            concat!("epoxy_gl", stringify!($name), "\0").as_bytes()
                        ).map_err(|e| e.to_string())?, )*
                        _epoxy: lib,
                    })
                }
            }
        }
    };
}

dispatch! {
    GetString(u32) -> *const u8;
    GetIntegerv(u32, *mut i32);
    GetError() -> u32;
    CreateProgram() -> u32;
    CreateShader(u32) -> u32;
    ShaderSource(u32, i32, *const *const c_char, *const i32);
    CompileShader(u32);
    GetShaderiv(u32, u32, *mut i32);
    AttachShader(u32, u32);
    DeleteShader(u32);
    LinkProgram(u32);
    GetProgramiv(u32, u32, *mut i32);
    GetUniformLocation(u32, *const c_char) -> i32;
    DeleteProgram(u32);
    UseProgram(u32);
    GenVertexArrays(i32, *mut u32);
    BindVertexArray(u32);
    DeleteVertexArrays(i32, *const u32);
    GenTextures(i32, *mut u32);
    BindTexture(u32, u32);
    TexParameteri(u32, u32, i32);
    TexImage2D(u32, i32, i32, i32, i32, i32, u32, u32, *const c_void);
    TexSubImage2D(u32, i32, i32, i32, i32, i32, u32, u32, *const c_void);
    DeleteTextures(i32, *const u32);
    ActiveTexture(u32);
    BindBuffer(u32, u32);
    PixelStorei(u32, i32);
    Viewport(i32, i32, i32, i32);
    Enable(u32);
    Disable(u32);
    Scissor(i32, i32, i32, i32);
    ClearColor(f32, f32, f32, f32);
    Clear(u32);
    BlendFunc(u32, u32);
    UniformMatrix3fv(i32, i32, u8, *const f32);
    Uniform1f(i32, f32);
    DrawArrays(u32, i32, i32);
}

impl Gl {
    fn check(&self, operation: &str) -> Result<(), String> {
        // SAFETY: Only called on the GTK thread with the area current.
        let status = unsafe { (*self.GetError)() };
        if status == 0 {
            Ok(())
        } else {
            Err(format!("OpenGL {operation} failed (0x{status:04x})"))
        }
    }
}

const GL_RENDERER: u32 = 0x1f01;
const GL_MAX_TEXTURE_SIZE: u32 = 0x0d33;
const GL_VERTEX_SHADER: u32 = 0x8b31;
const GL_FRAGMENT_SHADER: u32 = 0x8b30;
const GL_COMPILE_STATUS: u32 = 0x8b81;
const GL_LINK_STATUS: u32 = 0x8b82;
const GL_PIXEL_UNPACK_BUFFER: u32 = 0x88ec;
const GL_UNPACK_ALIGNMENT: u32 = 0x0cf5;
const GL_UNPACK_SKIP_ROWS: u32 = 0x0cf3;
const GL_UNPACK_SKIP_PIXELS: u32 = 0x0cf4;
const GL_UNPACK_ROW_LENGTH: u32 = 0x0cf2;
const GL_TEXTURE_2D: u32 = 0x0de1;
const GL_TEXTURE_MIN_FILTER: u32 = 0x2801;
const GL_TEXTURE_MAG_FILTER: u32 = 0x2800;
const GL_TEXTURE_WRAP_S: u32 = 0x2802;
const GL_TEXTURE_WRAP_T: u32 = 0x2803;
const GL_LINEAR: i32 = 0x2601;
const GL_CLAMP_TO_EDGE: i32 = 0x812f;
const GL_RGBA8: i32 = 0x8058;
const GL_RGBA: u32 = 0x1908;
const GL_UNSIGNED_BYTE: u32 = 0x1401;
const GL_COLOR_BUFFER_BIT: u32 = 0x4000;
const GL_TEXTURE0: u32 = 0x84c0;
const GL_SCISSOR_TEST: u32 = 0x0c11;
const GL_BLEND: u32 = 0x0be2;
const GL_ONE: u32 = 1;
const GL_ONE_MINUS_SRC_ALPHA: u32 = 0x0303;
const GL_TRIANGLE_STRIP: u32 = 5;

#[cfg(test)]
mod tests;
