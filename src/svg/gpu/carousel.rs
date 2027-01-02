//! GPU-backed upright tiles. Each pose maps a texture coordinate into
//! homogeneous clip coordinates. Keeping the actual camera depth in w
//! lets OpenGL project the four corners and interpolate the artwork in
//! perspective. A far-to-near pass preserves transparent edges and shadows.
use super::*;
mod device;
pub(crate) use device::valid_node;

const VERTEX: &str = r#"
uniform mat3 transform;
out vec2 uv;
void main() {
    uv = vec2(gl_VertexID & 1, gl_VertexID >> 1);
    vec3 p = transform * vec3(uv, 1.0);
    gl_Position = vec4(p.xy, p.z - 1.0, p.z);
}
"#;

const FRAGMENT: &str = r#"
uniform sampler2D layer;
uniform float opacity;
in vec2 uv;
out vec4 color;
void main() {
    vec4 art = texture(layer, uv).CHANNELS;
    if (opacity < 0.0) {
        // The shell supplies only its own cached wallpaper. Keep the full
        // output opaque, with a dusk wash and a dark floor under the title.
        vec2 d = (uv - vec2(0.5, 0.42)) * vec2(1.28, 1.0);
        float edge = smoothstep(0.04, 0.74, dot(d, d));
        float titleY = -opacity;
        float floorShade = smoothstep(titleY - 0.33, titleY, uv.y);
        float veil = 0.28 + 0.28 * edge + 0.47 * floorShade;
        vec3 night = vec3(0.035, 0.046, 0.092);
        color = vec4(mix(art.rgb, night, min(0.90, veil)), 1.0);
        return;
    }
    // Rounded glass rims in tile space. The front edge grows brighter
    // with proximity. Antialias against pixel coverage, including at HiDPI.
    vec2 q = abs((uv - 0.5) * vec2(1.6, 1.0)) - vec2(0.676, 0.372);
    float d = length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - 0.083;
    float aa = max(fwidth(d), 0.001);
    float front = smoothstep(0.945, 0.999, opacity);
    float face = 1.0 - smoothstep(-aa, aa, d);
    float rim = smoothstep(-aa, aa, d + mix(0.008, 0.016, front));
    vec3 edge = mix(vec3(0.47, 0.58, 0.74), vec3(1.0, 0.74, 0.59), front);
    vec3 tile = mix(art.rgb * opacity, edge, rim);
    float shadow = (1.0 - smoothstep(0.0, 0.042, d)) * 0.65;
    vec3 halo = mix(vec3(0.0, 0.01, 0.04), vec3(0.84, 0.35, 0.18), 0.70 * front);
    color = mix(vec4(halo, 1.0) * shadow, vec4(tile, 1.0), face);
}
"#;

/// Bound both uploads and per-frame draws independently of the client count.
pub(crate) const MAX_CARDS: usize = 11;

pub(crate) struct Face<'a> {
    pub serial: u64,
    pub art: &'a cairo::ImageSurface,
    pub perspective: [f32; 9],
    pub light: f32,
}

pub(crate) struct Scene(Renderer);

impl Scene {
    pub(crate) fn new(context: gdk::GLContext, node: &str) -> Option<Self> {
        if gdk::GLContext::current().as_ref() != Some(&context) || !device::verified(node) {
            return None;
        }
        let mut renderer = Renderer::build(context, false, VERTEX, FRAGMENT).ok()?;
        let pixel = cairo::ImageSurface::create(cairo::Format::ARgb32, 1, 1).ok()?;
        renderer.upload(0, &pixel, None).ok()?;
        Some(Self(renderer))
    }

    /// Only the isolated test binary can exercise the same shaders on a
    /// software fixture. There is no production override or forced mode.
    #[cfg(test)]
    pub(crate) fn diagnostic(context: gdk::GLContext) -> Option<Self> {
        Renderer::build(context, true, VERTEX, FRAGMENT)
            .ok()
            .map(Self)
    }

    fn current(&self) -> bool {
        gdk::GLContext::current().as_ref() == Some(&self.0.context)
    }

    pub(crate) fn draw(
        &mut self,
        area: &gtk::GLArea,
        backdrop: &cairo::ImageSurface,
        title_y: f32,
        faces: &[Face<'_>],
    ) -> Option<()> {
        if !self.current() || faces.is_empty() || faces.len() > MAX_CARDS {
            return None;
        }
        let scale = area.scale_factor();
        let width = area.allocated_width().checked_mul(scale)?;
        let height = area.allocated_height().checked_mul(scale)?;
        let renderer = &mut self.0;
        if !(1..=renderer.limit).contains(&width) || !(1..=renderer.limit).contains(&height) {
            return None;
        }
        // Texture zero remains on the same monitor through this entire
        // burst and is retired with the cards when the overlay disappears.
        if !renderer
            .textures
            .first()
            .is_some_and(|t| t.serial == Some(0))
        {
            renderer.upload(0, backdrop, Some(0)).ok()?;
        }
        // The draw order changes each frame. Reorder the texture handles
        // instead of uploading art a second time as a tile crosses the ring.
        for (index, face) in faces.iter().enumerate() {
            let slot = index + 1;
            if !face.perspective.iter().all(|x| x.is_finite()) || !(0.0..=1.0).contains(&face.light)
            {
                return None;
            }
            let serial = Some(face.serial);
            if let Some(index) = renderer.textures.iter().position(|t| t.serial == serial) {
                if index < slot {
                    return None;
                }
                renderer.textures.swap(index, slot);
            } else {
                // Avoid evicting the next visible card when the ring advances.
                if slot < renderer.textures.len() {
                    if let Some(free) = renderer.textures[slot..].iter().position(|texture| {
                        !faces[index..]
                            .iter()
                            .any(|face| Some(face.serial) == texture.serial)
                    }) {
                        renderer.textures.swap(slot, slot + free);
                    } else {
                        let tail = renderer.textures.len();
                        renderer.upload(tail, face.art, serial).ok()?;
                        renderer.textures.swap(slot, tail);
                        continue;
                    }
                }
                renderer.upload(slot, face.art, serial).ok()?;
            }
        }
        let gl = &renderer.gl;
        // SAFETY: GTK has bound this GLArea's framebuffer and context. The
        // textures, program and VAO were created in that same context. The
        // matrices are nine contiguous floats copied by UniformMatrix3fv.
        unsafe {
            (*gl.Viewport)(0, 0, width, height);
            (*gl.Disable)(GL_SCISSOR_TEST);
            (*gl.ClearColor)(0., 0., 0., 0.);
            (*gl.Clear)(GL_COLOR_BUFFER_BIT);
            (*gl.UseProgram)(renderer.program);
            (*gl.BindVertexArray)(renderer.vao);
            (*gl.ActiveTexture)(GL_TEXTURE0);
            (*gl.Disable)(GL_BLEND);
            let screen = [2.0_f32, 0., 0., 0., -2., 0., -1., 1., 1.];
            (*gl.BindTexture)(GL_TEXTURE_2D, renderer.textures[0].id);
            (*gl.UniformMatrix3fv)(renderer.transform, 1, 0, screen.as_ptr());
            // A negative value marks the single wallpaper pass and locates
            // its dark contrast band even on a portrait monitor.
            (*gl.Uniform1f)(renderer.opacity, -title_y.clamp(0.1, 1.));
            (*gl.DrawArrays)(GL_TRIANGLE_STRIP, 0, 4);
            (*gl.Enable)(GL_BLEND);
            (*gl.BlendFunc)(GL_ONE, GL_ONE_MINUS_SRC_ALPHA);
            for (texture, face) in renderer.textures[1..].iter().zip(faces) {
                (*gl.BindTexture)(GL_TEXTURE_2D, texture.id);
                (*gl.UniformMatrix3fv)(renderer.transform, 1, 0, face.perspective.as_ptr());
                (*gl.Uniform1f)(renderer.opacity, face.light);
                (*gl.DrawArrays)(GL_TRIANGLE_STRIP, 0, 4);
            }
            (*gl.Disable)(GL_BLEND);
            (*gl.BindTexture)(GL_TEXTURE_2D, 0);
            (*gl.BindVertexArray)(0);
            (*gl.UseProgram)(0);
        }
        gl.check("drawing the switcher").ok()
    }

    /// Drop all window textures and clear the last frame at the end of
    /// a burst. Keep only the program and VAO for the next shortcut.
    pub(crate) fn clear(&mut self, area: &gtk::GLArea) -> Option<()> {
        if !self.current()
            || area.error().is_some()
            || area.context().as_ref() != Some(&self.0.context)
        {
            return None;
        }
        area.attach_buffers();
        let gl = &self.0.gl;
        // SAFETY: The above checks establish the renderer's own context.
        // GTK has attached this area's framebuffer.
        unsafe {
            for texture in self.0.textures.drain(..) {
                (*gl.DeleteTextures)(1, &texture.id);
            }
            (*gl.Disable)(GL_SCISSOR_TEST);
            (*gl.ClearColor)(0., 0., 0., 0.);
            (*gl.Clear)(GL_COLOR_BUFFER_BIT);
        }
        gl.check("clearing the switcher").ok()
    }
}

#[cfg(test)]
impl Scene {
    pub(crate) fn texture_count(&self) -> usize {
        self.0.textures.len()
    }

    /// Read only the test GLArea's framebuffer, before it is composited.
    pub(crate) fn sample_frame(&self, area: &gtk::GLArea) -> bool {
        self.sample_pixel(area, 3)
            .is_some_and(|rgb| rgb.iter().any(|c| *c > 10))
    }

    pub(crate) fn sample_center(&self, area: &gtk::GLArea) -> Option<[u8; 3]> {
        self.sample_pixel(area, 2)
    }

    fn sample_pixel(&self, area: &gtk::GLArea, divisor: i32) -> Option<[u8; 3]> {
        if !self.current() || area.error().is_some() {
            return None;
        }
        let gl = &self.0.gl;
        let width = area.allocated_width() * area.scale_factor();
        let height = area.allocated_height() * area.scale_factor();
        area.attach_buffers();
        let mut center = [0u8; 4];
        let mut corner = [0u8; 4];
        // SAFETY: GTK owns the bound framebuffer. Reset all GL packing
        // offsets before reading a single RGBA8 pixel into a four-byte array.
        unsafe {
            type Read = unsafe extern "C" fn(i32, i32, i32, i32, u32, u32, *mut c_void);
            let read = **gl
                ._epoxy
                .get::<*const Read>(b"epoxy_glReadPixels\0")
                .unwrap();
            (*gl.BindBuffer)(0x88eb, 0);
            (*gl.PixelStorei)(0x0d03, 0);
            (*gl.PixelStorei)(0x0d04, 0);
            read(
                0,
                0,
                1,
                1,
                GL_RGBA,
                GL_UNSIGNED_BYTE,
                corner.as_mut_ptr().cast(),
            );
            read(
                width / 2,
                height / divisor,
                1,
                1,
                GL_RGBA,
                GL_UNSIGNED_BYTE,
                center.as_mut_ptr().cast(),
            );
        }
        (gl.check("read test frame").is_ok()
            && corner[3] == 255
            && corner[..3] != center[..3]
            && center[3] == 255)
            .then_some([center[0], center[1], center[2]])
    }
}
