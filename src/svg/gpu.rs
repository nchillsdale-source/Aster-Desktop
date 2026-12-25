//! Composite cached wallpaper layers in GTK's OpenGL context. Upload each
//! premultiplied Cairo surface once per context, then send only transforms
//! and opacity on each frame. GTK owns the framebuffer.
//!
//! Keep the source surfaces available across unrealize and realize. A new
//! context needs fresh textures, and the player can reuse the same pixels
//! for Cairo if context creation fails before the first render signal.

use gtk::prelude::*;
use libloading::Library;
use std::{
    cell::{Cell, RefCell},
    ffi::{c_char, c_void, CStr, CString},
    ptr,
    rc::Rc,
};

#[derive(Clone, Copy, Debug, PartialEq)]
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

/// Provide bottom-to-top, premultiplied Cairo ARgb32 layers. Each call to
/// queue_render() samples the current pose of each layer in the same order.
/// Failures reach the controller on the next idle turn, outside GTK drawing.
pub(super) fn area(
    layers: Vec<cairo::ImageSurface>,
    frame: impl Fn(i32, i32) -> Vec<Pose> + 'static,
    failed: impl Fn(String) + 'static,
) -> gtk::GLArea {
    build(layers, frame, failed, false)
}

fn build(
    layers: Vec<cairo::ImageSurface>,
    frame: impl Fn(i32, i32) -> Vec<Pose> + 'static,
    failed: impl Fn(String) + 'static,
    allow_software: bool,
) -> gtk::GLArea {
    let area = gtk::GLArea::new();
    area.set_required_version(3, 2);
    area.set_auto_render(false);
    area.set_has_alpha(false);
    area.set_hexpand(true);
    area.set_vexpand(true);

    let state = Rc::new(RefCell::new(None));
    let report = {
        let sent = Rc::new(Cell::new(false));
        let failed = Rc::new(failed);
        move |message| {
            if !sent.replace(true) {
                let failed = failed.clone();
                glib::idle_add_local_once(move || failed(message));
            }
        }
    };
    // Realize is important even if render never fires. GTK can fail to
    // create a context, in which case it suppresses the render signal.
    let start = state.clone();
    let fail = report.clone();
    area.connect_realize(move |area| {
        area.make_current();
        if let Some(error) = area.error() {
            fail(error.to_string());
            return;
        }
        let Some(context) = area.context() else {
            fail("OpenGL context unavailable".into());
            return;
        };
        match Renderer::new(context, &layers, allow_software) {
            Ok(renderer) => {
                start.replace(Some(renderer));
                area.queue_render();
            }
            Err(reason) => fail(reason),
        }
    });
    let active = state.clone();
    area.connect_render(move |area, _| {
        let width = area.allocated_width().max(1);
        let height = area.allocated_height().max(1);
        if active.borrow().is_some() {
            let poses = frame(width, height);
            let result = active
                .borrow()
                .as_ref()
                .map(|renderer| renderer.draw(width, height, area.scale_factor(), &poses));
            if let Some(Err(reason)) = result {
                active.take();
                report(reason);
            }
        }
        glib::Propagation::Stop
    });
    area.connect_unrealize(move |area| {
        // GTK still owns a valid context at this point. A later realization
        // gets a new set of objects from the same shared Cairo surfaces.
        if state.borrow().is_some() {
            area.make_current();
            state.take();
        }
    });
    area
}

struct Texture {
    id: u32,
    width: i32,
    height: i32,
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

fn software(name: &str) -> bool {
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
}

impl Renderer {
    fn new(
        context: gdk::GLContext,
        layers: &[cairo::ImageSurface],
        allow_software: bool,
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
        if !allow_software && software(&name) {
            return Err(format!("OpenGL is using a software renderer ({name})"));
        }

        // Every handle is recorded immediately. Drop can unwind any partial
        // initialization, including shader errors and out-of-memory uploads.
        let mut renderer = Self {
            gl,
            context,
            program: 0,
            vao: 0,
            transform: -1,
            opacity: -1,
            textures: Vec::with_capacity(layers.len()),
        };
        renderer.compile(es)?;
        renderer.upload(layers)?;
        Ok(renderer)
    }

    fn compile(&mut self, es: bool) -> Result<(), String> {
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
        let fragment = FRAGMENT.replace("CHANNELS", channels);
        // SAFETY: Only static strings are compiled. OpenGL copies the source
        // during ShaderSource. The status outputs are single GL integers.
        unsafe {
            self.program = (*gl.CreateProgram)();
            if self.program == 0 {
                return Err("Could not allocate a wallpaper GL program".into());
            }
            for (kind, source) in [(GL_VERTEX_SHADER, VERTEX), (GL_FRAGMENT_SHADER, &fragment)] {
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

    fn upload(&mut self, layers: &[cairo::ImageSurface]) -> Result<(), String> {
        let gl = &self.gl;
        let mut limit = 0;
        // SAFETY: GL_MAX_TEXTURE_SIZE writes one integer. Ensure that the CPU
        // slice passed to TexImage2D is read as bytes and never a buffer offset.
        unsafe {
            (*gl.GetIntegerv)(GL_MAX_TEXTURE_SIZE, &mut limit);
            (*gl.BindBuffer)(GL_PIXEL_UNPACK_BUFFER, 0);
            (*gl.PixelStorei)(GL_UNPACK_ALIGNMENT, 4);
            (*gl.PixelStorei)(GL_UNPACK_SKIP_ROWS, 0);
            (*gl.PixelStorei)(GL_UNPACK_SKIP_PIXELS, 0);
        }
        for image in layers {
            let (width, height, stride) = (image.width(), image.height(), image.stride());
            if image.format() != cairo::Format::ARgb32
                || !(1..=limit).contains(&width)
                || !(1..=limit).contains(&height)
                || stride % 4 != 0
                || stride / 4 < width
            {
                return Err("A wallpaper layer exceeds OpenGL texture limits".into());
            }
            let mut id = 0;
            // SAFETY: The context is current, the id output is a single
            // GLuint, and the validated row length is expressed in pixels.
            unsafe {
                (*gl.GenTextures)(1, &mut id);
                if id == 0 {
                    return Err("Could not allocate a wallpaper texture".into());
                }
                self.textures.push(Texture { id, width, height });
                (*gl.BindTexture)(GL_TEXTURE_2D, id);
                for key in [GL_TEXTURE_MIN_FILTER, GL_TEXTURE_MAG_FILTER] {
                    (*gl.TexParameteri)(GL_TEXTURE_2D, key, GL_LINEAR);
                }
                for key in [GL_TEXTURE_WRAP_S, GL_TEXTURE_WRAP_T] {
                    (*gl.TexParameteri)(GL_TEXTURE_2D, key, GL_CLAMP_TO_EDGE);
                }
                (*gl.PixelStorei)(GL_UNPACK_ROW_LENGTH, stride / 4);
            }
            image
                .with_data(|bytes| {
                    // SAFETY: Cairo lends height * stride bytes. The row length
                    // was checked above, and GL finishes reading the slice before
                    // returning. No CPU-side staging image or per-frame upload.
                    unsafe {
                        (*gl.TexImage2D)(
                            GL_TEXTURE_2D,
                            0,
                            GL_RGBA8,
                            width,
                            height,
                            0,
                            GL_RGBA,
                            GL_UNSIGNED_BYTE,
                            bytes.as_ptr().cast(),
                        );
                    }
                })
                .map_err(|err| err.to_string())?;
            gl.check("texture upload")?;
        }
        // SAFETY: Restore unpack defaults for GTK after the last upload.
        unsafe {
            (*gl.PixelStorei)(GL_UNPACK_ROW_LENGTH, 0);
            (*gl.BindTexture)(GL_TEXTURE_2D, 0);
        }
        Ok(())
    }

    fn draw(&self, width: i32, height: i32, scale: i32, poses: &[Pose]) -> Result<(), String> {
        if gdk::GLContext::current().as_ref() != Some(&self.context) {
            return Err("Wallpaper GL context is no longer current".into());
        }
        if poses.len() != self.textures.len() {
            return Err("Wallpaper pose count changed".into());
        }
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
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn corners_and_rotation_use_top_left_pixels() {
        let texture = Texture {
            id: 1,
            width: 40,
            height: 30,
        };
        let mut pose = Pose {
            matrix: [2., 0., 0., 2., 0., 0.],
            opacity: 1.,
            clip: None,
        };
        assert_eq!(
            pose.transform(&texture, 80, 60),
            [2., -0., 0., 0., -2., 0., -1., 1., 1.]
        );
        pose.matrix = [0., 1., -1., 0., 30., 0.];
        assert_eq!(
            pose.transform(&texture, 30, 40),
            [0., -2., 0., -2., 0., 0., 1., 1., 1.]
        );
    }

    #[test]
    fn clip_uses_physical_pixels_and_clamps_before_subtraction() {
        assert_eq!(scissor([5., 3., 40., 20.], 200, 80, 2), [10, 34, 80, 40]);
        assert_eq!(scissor([-30., 4., 300., 600.], 200, 80, 2), [0, 0, 200, 72]);
        assert_eq!(scissor([30., 50., -5., 60.], 200, 80, 2), [60, 0, 0, 0]);
    }

    #[test]
    fn software_renderers_are_never_an_acceleration_path() {
        for name in [
            "llvmpipe (LLVM 21)",
            "softpipe",
            "Google SwiftShader",
            "Zink (lavapipe)",
        ] {
            assert!(software(name));
        }
        assert!(!software("AMD Radeon RX 7600"));
        assert!(!software("Mesa Intel(R) Graphics"));
    }

    fn sample(area: &gtk::GLArea, x: i32, y: i32, expected: [u8; 4]) {
        area.make_current();
        assert!(area.error().is_none());
        area.attach_buffers();
        let gl = Gl::load().unwrap();
        let scale = area.scale_factor();
        let mut pixel = [0u8; 4];
        // SAFETY: The GLArea owns the current framebuffer. A single RGBA8
        // pixel needs exactly four bytes with no pack buffer or row skips.
        unsafe {
            type Read = unsafe extern "C" fn(i32, i32, i32, i32, u32, u32, *mut c_void);
            let read = **gl
                ._epoxy
                .get::<*const Read>(b"epoxy_glReadPixels\0")
                .unwrap();
            (*gl.BindBuffer)(0x88eb, 0); // GL_PIXEL_PACK_BUFFER
            (*gl.PixelStorei)(0x0d03, 0); // GL_PACK_SKIP_ROWS
            (*gl.PixelStorei)(0x0d04, 0); // GL_PACK_SKIP_PIXELS
            read(
                x * scale,
                (area.allocated_height() - y) * scale - 1,
                1,
                1,
                GL_RGBA,
                GL_UNSIGNED_BYTE,
                pixel.as_mut_ptr().cast(),
            );
        }
        gl.check("test readback").unwrap();
        assert!(
            pixel.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 2),
            "pixel {x},{y} was {pixel:?}, expected {expected:?}"
        );
    }

    #[track_caller]
    fn wait_until(test: impl Fn() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !test() {
            assert!(
                Instant::now() < deadline,
                "Timed out waiting for the GLArea"
            );
            glib::MainContext::default().iteration(false);
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    #[ignore = "Private Mesa Wayland display via scripts/test-wayland"]
    fn gpu_composite_and_fallback() {
        assert_eq!(std::env::var("HOME").as_deref(), Ok("/case/fixture/home"));
        assert_eq!(std::env::var("LIBGL_ALWAYS_SOFTWARE").as_deref(), Ok("1"));
        gtk::init().unwrap();
        let window = gtk::Window::new(gtk::WindowType::Toplevel);
        window.set_default_size(400, 300);
        window.set_decorated(false);

        let failures = Rc::new(RefCell::new(Vec::new()));
        let report = glib::clone!(@strong failures => move |s| failures.borrow_mut().push(s));
        let fallback = area(Vec::new(), |_, _| Vec::new(), report.clone());
        window.add(&fallback);
        window.show_all();
        wait_until(|| !failures.borrow().is_empty());
        let reason = failures.borrow_mut().pop().unwrap();
        eprintln!("Production fallback: {reason}");
        if fallback.error().is_some() {
            // A headless GTK build lacking GL still verifies the fallback.
            window.hide();
            return;
        }
        assert!(reason.contains("software renderer"), "{reason}");
        window.remove(&fallback);

        // Two 8×8 textures, with 8 extra bytes of row padding. The first
        // has red and blue halves. The second is premultiplied half-green.
        let texture = |top: u32, bottom: u32| {
            let mut bytes = vec![0u8; 40 * 8];
            for (y, row) in bytes.chunks_mut(40).enumerate() {
                let color = if y < 4 { top } else { bottom };
                for pixel in row[..32].chunks_mut(4) {
                    pixel.copy_from_slice(&color.to_ne_bytes());
                }
            }
            cairo::ImageSurface::create_for_data(bytes, cairo::Format::ARgb32, 8, 8, 40).unwrap()
        };
        let base = texture(0xffff0000, 0xff0000ff);
        let overlay = texture(0x80008000, 0x80008000);
        let count = Rc::new(Cell::new(0));
        let step = Rc::new(Cell::new(0));
        // Only this test bypasses the software check. This exercises the
        // actual shader and texture path on Mesa without using a host GPU.
        let sample_frame = {
            let step = step.clone();
            let count = count.clone();
            move |_, _| {
                count.set(count.get() + 1);
                if step.get() == 2 {
                    return Vec::new();
                }
                let rotate = step.get() == 1;
                vec![
                    Pose {
                        matrix: if rotate {
                            [0., 10., -10., 0., 90., 20.]
                        } else {
                            [10., 0., 0., 10., 20., 10.]
                        },
                        opacity: 1.,
                        clip: (!rotate).then_some([25., 10., 70., 60.]),
                    },
                    Pose {
                        matrix: [5., 0., 0., 5., 50., 10.],
                        opacity: if rotate { 0. } else { 0.5 },
                        clip: None,
                    },
                ]
            }
        };
        let accelerated = build(vec![base.clone(), overlay], sample_frame, report, true);
        window.add(&accelerated);
        accelerated.show();
        wait_until(|| count.get() > 0 || !failures.borrow().is_empty());
        assert!(failures.borrow().is_empty(), "{:?}", failures.borrow());
        let context = accelerated.context().unwrap();
        eprintln!(
            "GPU test GL {:?}, ES {}, scale {}",
            context.version(),
            context.uses_es(),
            accelerated.scale_factor()
        );
        drop(context);
        sample(&accelerated, 21, 20, [12, 20, 37, 255]);
        sample(&accelerated, 30, 20, [255, 0, 0, 255]);
        sample(&accelerated, 30, 60, [0, 0, 255, 255]);
        sample(&accelerated, 30, 80, [12, 20, 37, 255]);
        sample(&accelerated, 70, 25, [191, 64, 0, 255]);

        // Repainting the Cairo original should not change an uploaded
        // texture until GTK tears down and recreates the GL context.
        cairo::Context::new(&base).unwrap().paint().unwrap();
        let before = count.get();
        step.set(1);
        accelerated.queue_render();
        wait_until(|| count.get() > before);
        sample(&accelerated, 20, 45, [0, 0, 255, 255]);
        sample(&accelerated, 70, 45, [255, 0, 0, 255]);

        let before = count.get();
        window.remove(&accelerated);
        window.add(&accelerated);
        accelerated.show();
        wait_until(|| count.get() > before || !failures.borrow().is_empty());
        assert!(failures.borrow().is_empty(), "{:?}", failures.borrow());
        sample(&accelerated, 70, 45, [0, 0, 0, 255]);

        step.set(2);
        accelerated.queue_render();
        wait_until(|| !failures.borrow().is_empty());
        assert_eq!(failures.borrow().len(), 1);
        window.hide();
    }
}
