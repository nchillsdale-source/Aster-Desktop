// SPDX-License-Identifier: GPL-3.0-only
//! Aster's drag deformation lives entirely in the render tree. The pointer,
//! surface input regions, client size and eventual drop position stay exact.
//! All the pieces of a window share one curve in physical output coordinates,
//! including the decoration and shadow. Draw the existing textures directly:
//! no framebuffer copy, client readback or extra per-window backing texture.

use super::{AsGlowRenderer, CosmicMappedRenderElement};
use crate::shell::aster::effects;
use smallvec::SmallVec;
use smithay::{
    backend::renderer::{
        Renderer,
        element::{Element, Id, Kind, RenderElement},
        utils::{CommitCounter, DamageSet},
    },
    utils::{Buffer, Physical, Point, Rectangle, Scale, Transform, user_data::UserDataMap},
};

type Rect = Rectangle<i32, Physical>;
type Source = Rectangle<f64, Buffer>;

#[derive(Clone, Copy)]
pub(crate) struct Curve {
    grip: i32,
    center: i32,
    reach: f64,
    lag: f64,
    stretch: f64,
    taper: f64,
    divisions: i32,
}

impl Curve {
    /// Pull the free edge toward its previous position. Vertical motion
    /// stretches the window about the grabbed row. As a small counterweight,
    /// widen the far edge when compressed and narrow it when stretched.
    pub(crate) fn new(window: Rect, grip: i32, offset: (f64, f64), scale: f64) -> Option<Self> {
        let dx = offset.0 * scale;
        let dy = offset.1 * scale;
        if window.is_empty() || dx.abs().max(dy.abs()) < 0.5 {
            return None;
        }

        let above = grip - window.loc.y;
        let below = window.size.h - above;
        let reach = f64::from(above.max(below)).max(1.);
        let stretch = (if above > below { -dy } else { dy } / reach).clamp(-0.14, 0.14);
        let taper = (-stretch * reach * 0.5 / f64::from(window.size.w)).clamp(-0.07, 0.07);
        let sweep = dx.abs() + 0.5 * taper.abs() * f64::from(window.size.w);
        Some(Self {
            grip,
            center: window.loc.x + window.size.w / 2,
            reach: reach * (1. + stretch),
            lag: dx,
            stretch,
            taper,
            // Most drags need only a handful of bands. Cap work even at
            // high output scales and with an extreme spring impulse.
            divisions: (sweep * 1.5).ceil().clamp(1., 48.) as i32,
        })
    }

    fn y(self, y: i32) -> i32 {
        y + (f64::from(y - self.grip) * self.stretch).round() as i32
    }

    fn x(self, x: i32, force: f64) -> i32 {
        x + (force * (self.lag + self.taper * f64::from(x - self.center))).round() as i32
    }

    fn bounds(self, rect: Rect) -> Rect {
        let l = rect.loc.x;
        let r = l + rect.size.w;
        // Keep one pixel outside the envelope. When the spring settles,
        // the tracker then also sees the return to the unwarped rectangle
        // on a completely static client with no new buffer commit.
        let x = l.min(self.x(l, 1.)) - 1;
        let y = self.y(rect.loc.y);
        Rect::new(
            (x, y).into(),
            (
                r.max(self.x(r, 1.)) + 1 - x,
                (self.y(rect.loc.y + rect.size.h) - y).max(1),
            )
                .into(),
        )
    }

    /// All surfaces use the same band boundaries, even when the surface
    /// starts halfway through a band. Rounding only shared endpoints avoids
    /// gaps at fractional output scales and double blends at partial alpha.
    fn bands(self, rect: Rect, bounds: Rect, mut draw: impl FnMut(i32, i32, i32, i32)) {
        let n = self.divisions;
        let pitch = self.reach / f64::from(n);
        let mut top = bounds.loc.y;
        let end = top + bounds.size.h;
        let mut start = top;
        let mut span = None;
        let first = ((f64::from(top - self.grip) / pitch).round() as i32).clamp(-n, n);
        for i in first..=n {
            let bottom = if i == n {
                end
            } else {
                end.min(self.grip + ((f64::from(i) + 0.5) * pitch).round() as i32)
            };
            if bottom > top {
                let weight = effects::ease(f64::from(i.abs()) / f64::from(n));
                // Rounding leaves neighboring bands with the same target
                // near the grip and edges. Merge them before a GPU call.
                let next = (
                    self.x(rect.loc.x, weight),
                    self.x(rect.loc.x + rect.size.w, weight),
                );
                if let Some((left, right)) = span.replace(next)
                    && next != (left, right)
                {
                    draw(left, right, start, top);
                    start = top;
                }
                top = bottom;
            }
            if top >= end {
                break;
            }
        }
        if let Some((left, right)) = span {
            draw(left, right, start, top);
        }
    }
}

pub(crate) fn bend<R>(
    elem: CosmicMappedRenderElement<R>,
    curve: Option<Curve>,
    scale: Scale<f64>,
) -> CosmicMappedRenderElement<R>
where
    R: AsGlowRenderer,
    R::TextureId: Send + 'static,
{
    let Some(curve) = curve else { return elem };
    let rect = elem.geometry(scale);
    // Backdrop blur captures the scene behind the window. Keep that
    // independent capture in the compositor's original screen coordinates.
    if rect.is_empty() || elem.is_framebuffer_effect() {
        return elem;
    }
    CosmicMappedRenderElement::Bent(Box::new(Bent {
        inner: elem,
        curve,
        rect,
        bounds: curve.bounds(rect),
    }))
}

pub struct Bent<E> {
    inner: E,
    curve: Curve,
    rect: Rect,
    bounds: Rect,
}

impl<E: Element> Element for Bent<E> {
    fn id(&self) -> &Id {
        self.inner.id()
    }
    fn current_commit(&self) -> CommitCounter {
        self.inner.current_commit()
    }
    fn geometry(&self, _: Scale<f64>) -> Rect {
        self.bounds
    }
    fn src(&self) -> Source {
        // Expose a logical canvas for Smithay's outer crop/zoom wrappers.
        // The inner element still samples its exact native source rectangle
        // and applies its own Wayland transform when it draws.
        Source::from_size((self.bounds.size.w as f64, self.bounds.size.h as f64).into())
    }
    fn transform(&self) -> Transform {
        Transform::Normal
    }
    fn alpha(&self) -> f32 {
        self.inner.alpha()
    }
    fn kind(&self) -> Kind {
        self.inner.kind()
    }
    fn damage_since(&self, _: Scale<f64>, _: Option<CommitCounter>) -> DamageSet<i32, Physical> {
        // An elastic edge can move without the client drawing a new frame.
        // The untouched corners are transparent, so don't claim an opaque
        // rectangle or offer the untransformed buffer for hardware scanout.
        DamageSet::from_slice(&[Rect::from_size(self.bounds.size)])
    }
}

impl<R: Renderer, E: RenderElement<R>> RenderElement<R> for Bent<E> {
    fn draw(
        &self,
        frame: &mut R::Frame<'_, '_>,
        src: Source,
        dst: Rect,
        damage: &[Rect],
        _: &[Rect],
        cache: Option<&UserDataMap>,
    ) -> Result<(), R::Error> {
        if damage.is_empty() || src.is_empty() || dst.is_empty() {
            return Ok(());
        }
        let size = self.bounds.size;
        let sx = f64::from(dst.size.w) / src.size.w;
        let sy = f64::from(dst.size.h) / src.size.h;
        let x = |v| ((f64::from(v - self.bounds.loc.x) - src.loc.x) * sx).round() as i32;
        let y = |v| ((f64::from(v - self.bounds.loc.y) - src.loc.y) * sy).round() as i32;
        let y0 = y(self.bounds.loc.y);
        let height = y(self.bounds.loc.y + size.h) - y0;
        let mut clips = SmallVec::<[Rect; 4]>::new();
        let mut result = Ok(());
        self.curve
            .bands(self.rect, self.bounds, |left, right, top, bottom| {
                if result.is_err() {
                    return;
                }
                let (left, right, top, bottom) = (x(left), x(right), y(top), y(bottom));
                if left >= right || top >= bottom {
                    return;
                }
                let band = Rect::new((left, top).into(), (right - left, bottom - top).into());
                let offset = Point::from((left, y0));
                clips.clear();
                clips.extend(damage.iter().filter_map(|d| {
                    let mut clip = d.intersection(band)?;
                    clip.loc -= offset;
                    (!clip.is_empty()).then_some(clip)
                }));
                if !clips.is_empty() {
                    // The full texture transform is retained for every band.
                    // Only the clipped pixels are emitted into the framebuffer.
                    let target = Rect::new(dst.loc + offset, (right - left, height).into());
                    result = self
                        .inner
                        .draw(frame, self.inner.src(), target, &clips, &[], cache);
                }
            });
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smithay::backend::{
        allocator::Fourcc,
        renderer::{
            Bind, ExportMem, Offscreen,
            damage::OutputDamageTracker,
            element::solid::{SolidColorBuffer, SolidColorRenderElement},
            pixman::PixmanRenderer,
        },
    };

    #[test]
    fn shared_edges_stay_together_at_fractional_scale() {
        let window = Rect::new((-310, 15).into(), (813, 550).into());
        assert!(Curve::new(window, 31, (0.0, 0.0), 2.0).is_none());
        for anchor in [15, 31, 261, 549] {
            for scale in [1., 1.25, 1.5, 2.] {
                for lag in [(-47., 8.), (0., -40.), (1., 1.), (18., 32.)] {
                    let curve = Curve::new(window, anchor, lag, scale).unwrap();
                    let rows = |rect| {
                        let bounds = curve.bounds(rect);
                        let mut rows = Vec::new();
                        let mut count = 0;
                        curve.bands(rect, bounds, |l, r, y, end| {
                            count += 1;
                            assert!(bounds.loc.x <= l && r <= bounds.loc.x + bounds.size.w);
                            assert_eq!(bounds.loc.y + rows.len() as i32, y);
                            rows.extend((y..end).map(|_| (l, r)));
                        });
                        assert!(count <= 97);
                        assert_eq!(rows.len(), bounds.size.h as usize);
                        rows
                    };
                    let all = rows(window);
                    let mut pieces = rows(Rect::new(window.loc, (813, 86).into()));
                    pieces.extend(rows(Rect::new((-310, 101).into(), (813, 464).into())));
                    assert_eq!(all, pieces);
                    let grip = (anchor - curve.bounds(window).loc.y) as usize;
                    assert_eq!(all[grip], (-310, 503));
                }
            }
        }
    }

    #[test]
    fn translucent_edges_leave_no_trail_on_a_static_client() {
        // Paint the same client buffer and commit three times with a
        // real damage tracker. Color checks catch double blends, missed
        // damage at the trailing edge and a rigidly translated window.
        let mut renderer = PixmanRenderer::new().unwrap();
        let mut image = renderer
            .create_buffer(Fourcc::Argb8888, (200, 130).into())
            .unwrap();
        let mut fb = renderer.bind(&mut image).unwrap();
        let mut tracker = OutputDamageTracker::new((200, 130), 1., Transform::Normal);
        let surface = SolidColorBuffer::new((80, 90), [1.; 4]);
        let client =
            SolidColorRenderElement::from_buffer(&surface, (60, 20), 1., 0.5, Kind::Unspecified);
        let rect = client.geometry(1.0.into());
        let background = [0., 0., 0., 1.];
        for shift in [32, -24, 0] {
            if let Some(curve) = Curve::new(rect, 28, (f64::from(shift), 0.), 1.) {
                let effect = Bent {
                    inner: &client,
                    rect,
                    bounds: curve.bounds(rect),
                    curve,
                };
                tracker
                    .render_output(&mut renderer, &mut fb, 1, &[effect], background)
                    .unwrap();
            } else {
                tracker
                    .render_output(&mut renderer, &mut fb, 1, &[&client], background)
                    .unwrap();
            }
            let readback = renderer
                .copy_framebuffer(
                    &fb,
                    Rectangle::from_size((200, 130).into()),
                    Fourcc::Argb8888,
                )
                .unwrap();
            for (y, row) in renderer
                .map_texture(&readback)
                .unwrap()
                .chunks_exact(800)
                .enumerate()
            {
                let mut visible = Vec::new();
                for (x, pixel) in row.chunks_exact(4).enumerate() {
                    let red = (u32::from_ne_bytes(pixel.try_into().unwrap()) >> 16) & 255;
                    if red != 0 {
                        assert!((126..=129).contains(&red));
                        visible.push(x as i32);
                    }
                }
                if !(20..110).contains(&y) {
                    assert!(visible.is_empty());
                } else {
                    assert_eq!(visible.len(), 80);
                    if y == 28 || shift == 0 {
                        assert_eq!(visible[0], 60);
                    }
                    if y == 109 {
                        assert_eq!(visible[0], 60 + shift);
                    }
                }
            }
        }
    }
}
