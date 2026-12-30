//! An edit history holds coordinates, never a bitmap per undo step. Integer
//! right-angle transforms keep original pixels exact, including hidden RGB
//! values under transparent pixels. The screen and export use the same ink.
use super::super::{decode::Pixels, Result};
use gdk_pixbuf::{Colorspace, InterpType, Pixbuf};

pub(super) const FAILED: &str = "Could not prepare the full image for editing.";
pub(super) type Point = (f64, f64);

#[derive(Clone)]
pub(super) struct Image {
    pub width: i32,
    pub height: i32,
    bytes: glib::Bytes,
}

impl Image {
    pub fn new(pixels: Pixels) -> Self {
        Self {
            width: pixels.width,
            height: pixels.height,
            bytes: glib::Bytes::from_owned(pixels.data),
        }
    }

    pub fn pixbuf(&self) -> Pixbuf {
        Pixbuf::from_bytes(
            &self.bytes,
            Colorspace::Rgb,
            true,
            8,
            self.width,
            self.height,
            self.width * 4,
        )
    }

    pub fn display(&self) -> Result<Self> {
        let longest = self.width.max(self.height);
        if longest <= 2048 {
            return Ok(self.clone());
        }
        let size = |n: i32| (n * 2048 / longest).max(1);
        let pixels = self
            .pixbuf()
            .scale_simple(size(self.width), size(self.height), InterpType::Bilinear)
            .ok_or(FAILED)?;
        Ok(Self {
            width: pixels.width(),
            height: pixels.height(),
            bytes: pixels.read_pixel_bytes(),
        })
    }

    pub fn transparent(&self) -> bool {
        self.bytes
            .as_chunks::<4>()
            .0
            .iter()
            .any(|pixel| pixel[3] != 255)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Rect {
    pub fn between(start: Point, end: Point) -> Self {
        let x = start.0.min(end.0).floor() as i32;
        let y = start.1.min(end.1).floor() as i32;
        Self {
            x,
            y,
            width: ((start.0.max(end.0).ceil() as i32) - x).max(1),
            height: ((start.1.max(end.1).ceil() as i32) - y).max(1),
        }
    }
}

/// Output rectangle in the original image. Each axis always points along
/// exactly one source axis. Coordinates here describe pixel *edges*.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Region {
    pub width: i32,
    pub height: i32,
    origin: (i32, i32),
    right: (i32, i32),
    down: (i32, i32),
}

impl Region {
    fn new(width: i32, height: i32) -> Self {
        Self {
            width,
            height,
            origin: (0, 0),
            right: (1, 0),
            down: (0, 1),
        }
    }

    fn at(self, x: i32, y: i32) -> (i32, i32) {
        (
            self.origin.0 + x * self.right.0 + y * self.down.0,
            self.origin.1 + x * self.right.1 + y * self.down.1,
        )
    }

    pub fn source(self, (x, y): Point) -> Point {
        (
            self.origin.0 as f64 + x * self.right.0 as f64 + y * self.down.0 as f64,
            self.origin.1 as f64 + x * self.right.1 as f64 + y * self.down.1 as f64,
        )
    }

    /// Inverse of source(), taking Cairo from source space into output.
    pub fn transform(self, cr: &cairo::Context) {
        cr.transform(cairo::Matrix::new(
            self.right.0 as f64,
            self.down.0 as f64,
            self.right.1 as f64,
            self.down.1 as f64,
            0.,
            0.,
        ));
        cr.translate(-self.origin.0 as f64, -self.origin.1 as f64);
    }

    pub fn rotate(self, clockwise: bool) -> Self {
        let neg = |(x, y): (i32, i32)| (-x, -y);
        let (origin, right, down) = if clockwise {
            (self.at(0, self.height), neg(self.down), self.right)
        } else {
            (self.at(self.width, 0), self.down, neg(self.right))
        };
        Self {
            origin,
            right,
            down,
            width: self.height,
            height: self.width,
        }
    }

    pub fn flip(self, horizontal: bool) -> Self {
        if horizontal {
            Self {
                origin: self.at(self.width, 0),
                right: (-self.right.0, -self.right.1),
                ..self
            }
        } else {
            Self {
                origin: self.at(0, self.height),
                down: (-self.down.0, -self.down.1),
                ..self
            }
        }
    }

    pub fn crop(self, rect: Rect) -> Option<Self> {
        (rect.x >= 0
            && rect.y >= 0
            && rect.width > 0
            && rect.height > 0
            && rect.x <= self.width - rect.width
            && rect.y <= self.height - rect.height)
            .then(|| Self {
                origin: self.at(rect.x, rect.y),
                width: rect.width,
                height: rect.height,
                ..self
            })
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Tool {
    Freehand,
    Arrow,
    Rectangle,
}

#[derive(Clone)]
pub(super) struct Stroke {
    pub tool: Tool,
    pub color: [f64; 3],
    pub width: f64,
    pub points: Vec<Point>,
}

impl Stroke {
    /// A shape spans the press and release. Motion updates the endpoint
    /// in place, so a very long drag is still just one Undo step.
    pub fn extend(&mut self, point: Point) {
        if self.tool != Tool::Freehand {
            self.points.truncate(1);
        }
        if self.points.last() != Some(&point) {
            self.points.push(point);
        }
    }

    pub fn draw(&self, cr: &cairo::Context) -> Result<()> {
        let Some(&(x, y)) = self.points.first() else {
            return Ok(());
        };
        let [r, g, b] = self.color;
        cr.set_source_rgb(r, g, b);
        cr.set_line_width(self.width);
        cr.set_line_cap(cairo::LineCap::Round);
        cr.set_line_join(cairo::LineJoin::Round);
        let &(end_x, end_y) = self.points.last().unwrap();
        let (dx, dy) = (end_x - x, end_y - y);
        match self.tool {
            Tool::Freehand => {
                cr.move_to(x, y);
                // A single tap draws a dot with the configured round cap.
                for &(x, y) in &self.points {
                    cr.line_to(x, y);
                }
            }
            Tool::Rectangle => cr.rectangle(x, y, dx, dy),
            Tool::Arrow => {
                let length = dx.hypot(dy);
                if length == 0. {
                    return Ok(());
                }
                cr.move_to(x, y);
                cr.line_to(end_x, end_y);
                // Keep the head in proportion to both the pen and shaft.
                let depth = (self.width * 3.6).max(12.).min(length * 0.46);
                let (ax, ay) = (dx / length * depth, dy / length * depth);
                for side in [-0.55, 0.55] {
                    cr.move_to(end_x, end_y);
                    cr.line_to(end_x - ax + ay * side, end_y - ay - ax * side);
                }
            }
        }
        cr.stroke().map_err(|_| FAILED)
    }
}

#[derive(Clone)]
enum Step {
    Geometry(Region),
    Draw(Stroke),
    Reset(Region),
}

#[derive(Clone)]
pub(super) struct Plan {
    pub region: Region,
    steps: Vec<Step>,
}

impl Plan {
    pub fn new(image: &Image) -> Self {
        Self {
            region: Region::new(image.width, image.height),
            steps: Vec::new(),
        }
    }

    pub fn changed(&self) -> bool {
        !matches!(self.steps.last(), None | Some(Step::Reset(_)))
    }

    pub fn can_undo(&self) -> bool {
        !self.steps.is_empty()
    }

    pub fn reset(&mut self, source: &Image) {
        self.steps.push(Step::Reset(self.region));
        self.region = Region::new(source.width, source.height);
    }

    pub fn set(&mut self, next: Region) {
        if self.region != next {
            self.steps.push(Step::Geometry(self.region));
            self.region = next;
        }
    }

    pub fn ink(&mut self, stroke: Stroke) {
        if stroke.tool == Tool::Freehand || stroke.points.len() > 1 {
            self.steps.push(Step::Draw(stroke));
        }
    }

    pub fn undo(&mut self) {
        if let Some(Step::Geometry(previous) | Step::Reset(previous)) = self.steps.pop() {
            self.region = previous;
        }
    }

    fn visible_steps(&self) -> &[Step] {
        let start = self
            .steps
            .iter()
            .rposition(|s| matches!(s, Step::Reset(_)))
            .map_or(0, |index| index + 1);
        &self.steps[start..]
    }

    pub fn draw(&self, cr: &cairo::Context) -> Result<()> {
        for step in self.visible_steps() {
            if let Step::Draw(stroke) = step {
                stroke.draw(cr)?;
            }
        }
        Ok(())
    }

    pub fn render(&self, source: &Image) -> Result<Image> {
        let region = self.region;
        // For reversed axes the source pixel lies before its upper edge.
        let dx = (region.right.0 + region.down.0).min(0);
        let dy = (region.right.1 + region.down.1).min(0);
        let mut data = Vec::with_capacity((region.width * region.height * 4) as usize);
        for y in 0..region.height {
            for x in 0..region.width {
                let (sx, sy) = region.at(x, y);
                let i = ((sy + dy) * source.width + sx + dx) as usize * 4;
                data.extend_from_slice(&source.bytes[i..i + 4]);
            }
        }

        if self
            .visible_steps()
            .iter()
            .any(|step| matches!(step, Step::Draw(_)))
        {
            let mut ink =
                cairo::ImageSurface::create(cairo::Format::ARgb32, region.width, region.height)
                    .map_err(|_| FAILED)?;
            {
                let cr = cairo::Context::new(&ink).map_err(|_| FAILED)?;
                region.transform(&cr);
                self.draw(&cr)?;
            }
            // Cairo's ARGB channels are premultiplied. Keep the source in
            // straight RGBA and composite only painted pixels to avoid
            // rounding every partially transparent edge in the photo.
            let layer = ink.data().map_err(|_| FAILED)?;
            for (dest, over) in data
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(layer.as_chunks::<4>().0)
            {
                let [a, r, g, b] = u32::from_ne_bytes(*over).to_be_bytes();
                if a == 0 {
                    continue;
                }
                let background = (255 - u32::from(a)) * u32::from(dest[3]);
                let alpha = u32::from(a) * 255 + background;
                for (channel, ink) in dest.iter_mut().zip([r, g, b]) {
                    let value = u32::from(ink) * 255 * 255 + u32::from(*channel) * background;
                    *channel = ((value + alpha / 2) / alpha).min(255) as u8;
                }
                dest[3] = ((alpha + 127) / 255) as u8;
            }
        }
        Ok(Image {
            width: region.width,
            height: region.height,
            bytes: glib::Bytes::from_owned(data),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn example() -> Image {
        Image::new(Pixels {
            width: 3,
            height: 2,
            channels: 4,
            data: (1..7)
                .flat_map(|n| [n, 0, 0, if n == 1 { 0 } else { 170 }])
                .collect(),
        })
    }

    #[test]
    fn orientation_crop_and_undo_preserve_exact_source_channels() {
        let frame = example();
        let mut plan = Plan::new(&frame);
        let values = |p: &Plan| {
            let image = p.render(&frame).unwrap();
            image
                .bytes
                .as_chunks::<4>()
                .0
                .iter()
                .map(|p| p[0])
                .collect::<Vec<_>>()
        };
        let initial = plan.region;
        assert_eq!(initial.rotate(true).rotate(false), initial);
        assert_eq!(initial.flip(true).flip(true), initial);
        assert!(initial
            .crop(Rect {
                x: 1,
                y: 0,
                width: 3,
                height: 2
            })
            .is_none());
        plan.set(initial.rotate(true));
        assert_eq!(values(&plan), [4, 1, 5, 2, 6, 3]);
        plan.set(plan.region.flip(true));
        assert_eq!(values(&plan), [1, 4, 2, 5, 3, 6]);
        plan.set(plan.region.flip(false));
        assert_eq!(values(&plan), [3, 6, 2, 5, 1, 4]);
        let selection = Rect::between((2., 3.), (0., 1.));
        plan.set(plan.region.crop(selection).unwrap());
        assert_eq!(values(&plan), [2, 5, 1, 4]);
        assert!(plan.render(&frame).unwrap().transparent());
        while plan.changed() {
            plan.undo();
        }
        assert_eq!(plan.render(&frame).unwrap().bytes, frame.bytes);
    }

    #[test]
    fn shapes_follow_endpoints_and_remain_single_undo_steps() {
        let source = Image::new(Pixels {
            width: 80,
            height: 40,
            channels: 4,
            data: vec![0; 80 * 40 * 4],
        });
        let mut plan = Plan::new(&source);
        let mut arrow = Stroke {
            tool: Tool::Arrow,
            color: [1., 0., 0.],
            width: 4.,
            points: vec![(6., 20.)],
        };
        plan.ink(arrow.clone());
        assert!(!plan.changed());
        arrow.extend((1., 0.));
        arrow.extend((57., 20.));
        assert_eq!(arrow.points.len(), 2);
        plan.ink(arrow);
        let arrow_only = plan.render(&source).unwrap();
        let pixel = |image: &Image, x: usize, y: usize| {
            image.bytes.as_chunks::<4>().0[y * image.width as usize + x]
        };
        let red = [255, 0, 0, 255];
        assert_eq!(pixel(&arrow_only, 1, 0), [0; 4]);
        assert_eq!(pixel(&arrow_only, 30, 20), red);
        assert_eq!(pixel(&arrow_only, 47, 15), red);
        assert_eq!(pixel(&arrow_only, 47, 25), red);
        let mut rectangle = Stroke {
            tool: Tool::Rectangle,
            color: [0., 1., 0.],
            width: 3.,
            points: vec![(74., 36.)],
        };
        rectangle.extend((8., 4.));
        plan.ink(rectangle);
        let both = plan.render(&source).unwrap();
        assert_eq!(pixel(&both, 8, 14), [0, 255, 0, 255]);
        assert_eq!(pixel(&both, 17, 4), [0, 255, 0, 255]);
        assert_eq!(pixel(&both, 30, 20), red);
        plan.set(plan.region.rotate(true));
        assert_eq!(
            pixel(&plan.render(&source).unwrap(), 25, 8),
            [0, 255, 0, 255]
        );
        plan.undo();
        plan.undo();
        assert_eq!(plan.render(&source).unwrap().bytes, arrow_only.bytes);
        plan.undo();
        assert!(!plan.changed());
    }

    #[test]
    fn ink_tracks_geometry_across_edits_and_undo() {
        let image = Image::new(Pixels {
            width: 20,
            height: 12,
            channels: 4,
            data: vec![0; 20 * 12 * 4],
        });
        let mut plan = Plan::new(&image);
        let painted = |p: &Plan, x: i32, y: i32| -> [u8; 4] {
            let i = (y * p.region.width + x) as usize;
            p.render(&image).unwrap().bytes.as_chunks::<4>().0[i]
        };
        let red = [255, 0, 0, 255];
        plan.ink(Stroke {
            tool: Tool::Freehand,
            color: [1., 0., 0.],
            width: 3.,
            points: vec![(2.5, 3.5), (9.5, 3.5)],
        });
        assert_eq!(painted(&plan, 5, 3), red);
        assert_eq!(painted(&plan, 5, 7), [0; 4]);
        plan.set(plan.region.rotate(true));
        assert_eq!(painted(&plan, 8, 5), red);
        plan.set(
            plan.region
                .crop(Rect {
                    x: 6,
                    y: 2,
                    width: 6,
                    height: 8,
                })
                .unwrap(),
        );
        assert_eq!(painted(&plan, 2, 3), red);
        plan.ink(Stroke {
            tool: Tool::Freehand,
            color: [0., 1., 0.],
            width: 4.,
            points: vec![plan.region.source((2.5, 3.5))],
        });
        assert_eq!(painted(&plan, 2, 3), [0, 255, 0, 255]);
        plan.reset(&image);
        assert!(!plan.changed() && plan.can_undo());
        assert_eq!(plan.render(&image).unwrap().bytes, image.bytes);
        plan.undo();
        assert_eq!(painted(&plan, 2, 3), [0, 255, 0, 255]);
        plan.undo();
        assert_eq!(painted(&plan, 2, 3), red);
        for _ in 0..3 {
            plan.undo();
        }
        assert_eq!(plan.render(&image).unwrap().bytes, image.bytes);
    }
}
