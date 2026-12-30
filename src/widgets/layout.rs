//! Compute temporary card positions for the available canvas. The saved
//! `Spot` records the user's preference. Resizing the window must leave it
//! intact so a larger canvas can restore the original arrangement.
//!
//! Prefer nearby free space and allow edges to touch when a full gap would
//! move a card much farther. On a crowded canvas, preserve a deliberate
//! overlap when the user drops a card and no free position remains.

use super::model::{Desktop, Recipe, Spot};

type Point = (i32, i32);
const GAP: i32 = 14;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Rect {
    pub x: i32,
    pub y: i32,
    w: i32,
    h: i32,
}

impl Rect {
    fn at((w, h): Point, spot: Spot, space: Point) -> Self {
        let (x, y) = spot.pixels(space, (w, h));
        Self { x, y, w, h }
    }

    fn spot(self, space: Point) -> Spot {
        Spot::at((self.x, self.y), space, (self.w, self.h))
    }

    fn transpose(self) -> Self {
        Self {
            x: self.y,
            y: self.x,
            w: self.h,
            h: self.w,
        }
    }

    fn overlap(self, other: Self) -> i64 {
        let w = (self.x + self.w).min(other.x + other.w) - self.x.max(other.x);
        let h = (self.y + self.h).min(other.y + other.h) - self.y.max(other.y);
        i64::from(w.max(0)) * i64::from(h.max(0))
    }

    fn distance(self, to: Self) -> i64 {
        i64::from(self.x - to.x).pow(2) + i64::from(self.y - to.y).pow(2)
    }
}

impl Desktop {
    pub(super) fn layout(&self, space: Point) -> Vec<Rect> {
        let preferences: Vec<_> = self
            .widgets
            .iter()
            .map(|card| Rect::at(card.size(), card.spot, space))
            .collect();
        reflow(preferences, space)
    }

    /// Work with the current on-screen positions, including any temporary
    /// offsets caused by shrinking the host, when adding or dropping a card.
    pub(super) fn place(&self, recipe: &Recipe, space: Point) -> Spot {
        let occupied = self.layout(space);
        // Start aligned with the default clock, so the first additional
        // widget naturally forms a second row on the same left margin.
        let start = Rect::at((recipe.width(), recipe.height()), Spot::Clock, space);
        nearest(start, &occupied, space)
            .unwrap_or_else(|| least_covered(start, &occupied, space))
            .spot(space)
    }

    pub(super) fn dropped(&self, index: usize, target: Point, space: Point) -> Spot {
        let mut others = self.layout(space);
        let old = others.swap_remove(index);
        let requested = Spot::at(target, space, (old.w, old.h));
        let wanted = Rect::at((old.w, old.h), requested, space);
        // Honor close but nonoverlapping placements, including flush edges.
        // On an overfull desktop, respect the user's chosen overlap instead
        // of moving their card back to the corner on every release.
        if others.iter().all(|&other| wanted.overlap(other) == 0) {
            return requested;
        }
        nearest(wanted, &others, space).map_or(requested, |rect| rect.spot(space))
    }
}

/// Find the closest feasible top-left coordinate. In the horizontal direction
/// a nearest point is either at the requested X or flush against an obstacle.
/// At each such X, sweep blockers from top to bottom for free vertical runs.
/// This finds even single-pixel, exact-fit openings without a screen-sized
/// grid. Cost depends on card count, independent of display resolution.
fn fit(wanted: Rect, sorted: &[Rect], space: Point, gap: i32) -> Option<Rect> {
    let (max_x, max_y) = (space.0 - wanted.w, space.1 - wanted.h);
    if max_x < 0 || max_y < 0 {
        return None;
    }
    let mut best: Option<Rect> = None;
    let edges = sorted
        .iter()
        .flat_map(|b| [b.x - gap - wanted.w, b.x + b.w + gap]);
    for x in std::iter::once(wanted.x).chain(edges) {
        if !(0..=max_x).contains(&x) {
            continue;
        }
        let mut consider = |top, bottom| {
            if top <= bottom {
                let trial = Rect {
                    x,
                    y: wanted.y.clamp(top, bottom),
                    ..wanted
                };
                if best.is_none_or(|old| trial.distance(wanted) < old.distance(wanted)) {
                    best = Some(trial);
                }
            }
        };
        let mut top = 0;
        for b in sorted {
            if x + wanted.w + gap <= b.x || x >= b.x + b.w + gap {
                continue;
            }
            consider(top, (b.y - gap - wanted.h).min(max_y));
            top = top.max(b.y + b.h + gap);
            if top > max_y {
                break;
            }
        }
        consider(top, max_y);
    }
    best
}

fn nearest(wanted: Rect, occupied: &[Rect], space: Point) -> Option<Rect> {
    let mut sorted = occupied.to_vec();
    sorted.sort_unstable_by_key(|r| (r.y, r.x));
    let close = fit(wanted, &sorted, space, 0)?;
    // Prefer a small visual gutter unless doing so would force the widget
    // much farther away than simply letting two edges touch.
    if let Some(padded) = fit(wanted, &sorted, space, GAP) {
        if (padded.distance(wanted) as f64).sqrt()
            <= (close.distance(wanted) as f64).sqrt() + f64::from(2 * GAP)
        {
            return Some(padded);
        }
    }
    Some(close)
}

/// A full desktop may have no free rectangle. Sample a small, bounded set
/// of positions for a new card and favor leaving existing headers visible.
/// A manually dropped card never takes this fallback.
fn least_covered(start: Rect, others: &[Rect], space: Point) -> Rect {
    let width = (space.0 - start.w).max(0);
    let height = (space.1 - start.h).max(0);
    let mut best = (i64::MAX, i64::MAX);
    let mut chosen = start;
    for row in 0..=6 {
        for column in 0..=8 {
            let trial = Rect {
                x: width * column / 8,
                y: height * row / 6,
                ..start
            };
            let covered = others
                .iter()
                .map(|&old| trial.overlap(old) + trial.overlap(Rect { h: 40, ..old }))
                .sum::<i64>();
            let cost = (covered, trial.distance(start));
            if cost < best {
                chosen = trial;
                best = cost;
            }
        }
    }
    chosen
}

/// Reserve every unaffected card first. A displaced card may then move
/// without starting a cascade through the rest of the user's desktop.
fn anchor(wanted: &[Rect], space: Point, order: impl Iterator<Item = usize>) -> Vec<Rect> {
    let mut out = wanted.to_vec();
    let mut fixed = Vec::new();
    let mut conflicts = Vec::new();
    for i in order {
        if fixed.iter().any(|&other| wanted[i].overlap(other) > 0) {
            conflicts.push(i);
        } else {
            fixed.push(wanted[i]);
        }
    }
    // The set of obstacles only grows. On a very full board, avoid retrying
    // an expensive failed search for every duplicate of the same size.
    let mut failed = Vec::new();
    for index in conflicts {
        let card = wanted[index];
        if !failed.contains(&(card.w, card.h)) {
            if let Some(free) = nearest(card, &fixed, space) {
                out[index] = free;
            } else {
                failed.push((card.w, card.h));
            }
        }
        fixed.push(out[index]);
    }
    out
}

/// Spread a row (or a stack of rows) across the available room. Clamp each
/// item near its preferred anchor while reserving space for those still ahead.
fn line(items: &[(i32, i32)], limit: i32, gap: i32) -> Option<Vec<i32>> {
    let mut remaining = items.iter().map(|(_, size)| size + gap).sum::<i32>() - gap;
    if remaining > limit {
        return None;
    }
    let mut start = 0;
    Some(
        items
            .iter()
            .map(|&(target, size)| {
                let here = target.clamp(start, limit - remaining);
                remaining -= size + gap;
                start = here + size + gap;
                here
            })
            .collect(),
    )
}

/// Two cards centered on a narrow board can each block the other's only
/// escape route. As a last resort try fitting whole rows, then whole columns
/// by transposing the axes. Never commit a partial arrangement.
fn rows(wanted: &[Rect], space: Point, gap: i32) -> Option<Vec<Rect>> {
    let mut order: Vec<_> = (0..wanted.len()).collect();
    order.sort_by_key(|&i| (wanted[i].y, wanted[i].x));
    let mut rows: Vec<Vec<usize>> = Vec::new();
    let mut width = 0;
    for i in order {
        if rows.is_empty() || width + wanted[i].w > space.0 {
            rows.push(Vec::new());
            width = 0;
        }
        rows.last_mut()?.push(i);
        width += wanted[i].w + gap;
    }
    let bands: Vec<_> = rows
        .iter()
        .map(|row| {
            let height = row.iter().map(|&i| wanted[i].h).max().unwrap_or(0);
            (wanted[row[0]].y, height)
        })
        .collect();
    let tops = line(&bands, space.1, gap)?;
    let mut out = wanted.to_vec();
    for ((row, y), (_, height)) in rows.iter_mut().zip(tops).zip(bands) {
        row.sort_by_key(|&i| wanted[i].x);
        let spans: Vec<_> = row.iter().map(|&i| (wanted[i].x, wanted[i].w)).collect();
        for (&i, x) in row.iter().zip(line(&spans, space.0, gap)?) {
            out[i].x = x;
            out[i].y = wanted[i].y.clamp(y, y + height - wanted[i].h);
        }
    }
    Some(out)
}

fn covered(rects: &[Rect]) -> i64 {
    rects
        .iter()
        .enumerate()
        .map(|(i, &r)| {
            rects[..i]
                .iter()
                .map(|&other| r.overlap(other))
                .sum::<i64>()
        })
        .sum()
}

fn reflow(wanted: Vec<Rect>, space: Point) -> Vec<Rect> {
    if covered(&wanted) == 0 {
        return wanted;
    }
    let movement = |candidate: &[Rect]| {
        candidate
            .iter()
            .zip(&wanted)
            .map(|(&a, &b)| a.distance(b))
            .sum::<i64>()
    };
    let score = |candidate: &[Rect]| (covered(candidate), movement(candidate));
    let mut best = anchor(&wanted, space, 0..wanted.len());
    let reverse = anchor(&wanted, space, (0..wanted.len()).rev());
    if score(&reverse) < score(&best) {
        best = reverse;
    }
    if covered(&best) == 0 {
        return best;
    }

    let vertical: Vec<_> = wanted.iter().map(|r| r.transpose()).collect();
    for gap in [GAP, 0] {
        let horizontal = rows(&wanted, space, gap);
        let columns = rows(&vertical, (space.1, space.0), gap)
            .map(|rects| rects.into_iter().map(Rect::transpose).collect::<Vec<_>>());
        if let Some(packed) = horizontal
            .into_iter()
            .chain(columns)
            .min_by_key(|rects| movement(rects))
        {
            return packed;
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widgets::model::{Card, Kind, Size};

    fn add(desktop: &mut Desktop, space: Point, recipe: Recipe) {
        let spot = desktop.place(&recipe, space);
        desktop.widgets.push(Card::new(recipe, spot));
    }

    fn assert_clear(desktop: &Desktop, space: Point) {
        let positions = desktop.layout(space);
        assert_eq!(
            covered(&positions),
            0,
            "overlap at {space:?} in {positions:?}"
        );
        for r in positions {
            assert!(r.x >= 0 && r.x + r.w <= space.0);
            assert!(r.y >= 0 && r.y + r.h <= space.1);
        }
    }

    #[test]
    fn larger_text_reflows_cards_without_overwriting_the_user_layout() {
        let mut desktop = Desktop::default();
        let space = (1100, 740);
        add(&mut desktop, space, Recipe::new(Kind::AgentQueue));
        let original = desktop.layout(space);
        let saved = serde_json::to_vec(&desktop).unwrap();
        desktop.widgets[0].measured.set((320, 166));
        let larger = desktop.layout(space);
        assert_eq!((larger[0].w, larger[0].h), (320, 166));
        assert_ne!(larger[3].y, original[3].y);
        assert_clear(&desktop, space);
        assert_eq!(serde_json::to_vec(&desktop).unwrap(), saved);
        desktop.widgets[0].measured.set((0, 0));
        assert_eq!(desktop.layout(space), original);
    }

    #[test]
    fn window_resize_preserves_the_document_and_restores_original_positions() {
        let mut desktop = Desktop::default();
        let original = (1600, 940);
        for _ in 0..3 {
            add(&mut desktop, original, Recipe::default());
        }
        let before = desktop.layout(original);
        let saved = serde_json::to_vec(&desktop).unwrap();
        for size in [(760, 490), (800, 504), (1000, 550), (1400, 800)] {
            assert_clear(&desktop, size);
        }
        assert_eq!(desktop.layout(original), before);
        assert_eq!(serde_json::to_vec(&desktop).unwrap(), saved);
    }

    #[test]
    fn resizing_a_card_does_not_move_unaffected_neighbors() {
        let mut desktop = Desktop::default();
        let size = (1080, 600);
        let initial = desktop.layout(size);
        desktop.widgets[1].recipe.size = Size::Large;
        assert_clear(&desktop, size);
        assert_eq!(desktop.layout(size)[0], initial[0]);
        desktop.widgets[1].recipe.size = Size::Medium;
        assert_eq!(desktop.layout(size), initial);
    }

    #[test]
    fn exact_fit_can_require_moving_both_cards() {
        let centered = Rect {
            x: 144,
            y: 0,
            w: 288,
            h: 155,
        };
        let out = reflow(vec![centered, centered], (576, 155));
        assert_eq!(covered(&out), 0);
        assert_eq!((out[0].x, out[1].x), (0, 288));
        let vertical = centered.transpose();
        let out = reflow(vec![vertical, vertical], (155, 576));
        assert_eq!((out[0].y, out[1].y), (0, 288));
    }

    #[test]
    fn free_drops_stay_exact_and_overfull_boards_keep_the_requested_overlap() {
        let mut desktop = Desktop {
            widgets: Vec::new(),
            ..Desktop::default()
        };
        let size = (288, 155);
        let roomy = (900, 500);
        for _ in 0..2 {
            add(&mut desktop, roomy, Recipe::new(Kind::Note));
        }
        let first = desktop.layout(roomy)[0];
        let touching = (first.x + first.w, first.y);
        assert_eq!(
            desktop.dropped(1, touching, roomy).pixels(roomy, size),
            touching
        );
        let collision = desktop.dropped(1, (first.x, first.y), roomy);
        desktop.widgets[1].spot = collision;
        assert_clear(&desktop, roomy);
        let crowded = (400, 190);
        let target = (68, 27);
        desktop.widgets[1].spot = desktop.dropped(1, target, crowded);
        let actual = desktop.layout(crowded)[1];
        assert_eq!((actual.x, actual.y), target);
    }

    #[test]
    fn edge_search_matches_every_pixel_on_a_small_board() {
        // Independently find the closest legal point. The pure edge sweep
        // should find the same minimum even in a narrow gap between blockers.
        let obstacles = [
            Rect {
                x: 7,
                y: 0,
                w: 5,
                h: 8,
            },
            Rect {
                x: 1,
                y: 4,
                w: 2,
                h: 6,
            },
            Rect {
                x: 11,
                y: 11,
                w: 6,
                h: 2,
            },
        ];
        let mut points = Vec::new();
        for y in 0..=10 {
            for x in 0..=13 {
                points.push(Rect { x, y, w: 4, h: 3 });
            }
        }
        for gap in [0, 1, 2] {
            for &target in &points {
                let brute = points
                    .iter()
                    .filter(|r| {
                        let padded = Rect {
                            x: r.x - gap,
                            y: r.y - gap,
                            w: r.w + gap * 2,
                            h: r.h + gap * 2,
                        };
                        obstacles.iter().all(|&b| padded.overlap(b) == 0)
                    })
                    .map(|r| target.distance(*r))
                    .min();
                let found = fit(target, &obstacles, (17, 13), gap);
                assert_eq!(found.map(|r| target.distance(r)), brute, "{target:?}");
            }
        }
    }

    #[test]
    fn shared_examples_deserialize_and_fit() {
        let recipes: Vec<Recipe> =
            serde_json::from_str(include_str!("../../examples/templates.json")).unwrap();
        assert!(recipes.iter().any(|r| r.kind == Kind::Custom));
        let mut desktop = Desktop::default();
        let space = (1280, 744);
        for recipe in recipes {
            add(&mut desktop, space, recipe);
        }
        assert_clear(&desktop, space);
    }
}
