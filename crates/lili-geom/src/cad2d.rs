//! The CAD 2D to [`Region2`] bridge: closed loops of drawn curves become the planar regions the
//! kernel extrudes and revolves.
//!
//! A CAD drawing holds curves, not regions: lines, arcs, ellipses and splines, in any order and
//! with either winding, with islands drawn inside them. [`regions_from_loops`] turns that into
//! [`Region2`] values the kernel accepts. Each loop must be closed; the largest loop of a group
//! becomes the outer boundary (counter-clockwise) and the loops inside it become its holes
//! (clockwise). A loop that is open, flat, self-crossing, or nested deeper than one island is
//! refused with the reason instead of being handed to the kernel to fail on.
//!
//! The bridge is exact where the drawing is exact. A line becomes a line and a circular arc an
//! arc. An elliptical arc becomes as many rational quadratic Bézier pieces as it needs (each
//! swept at most 90°, where the weight stays well conditioned), which represents the ellipse
//! exactly rather than sampling it. A cubic Bézier is passed through as the cubic it is.

use std::f64::consts::PI;

use sketcore_record::{Loop2, Region2, Seg2, Vec2};

use crate::{KernelError, Result};

/// How far apart two curve ends may be and still count as joined (mm).
pub const JOIN_TOL: f64 = 1e-6;

/// A loop smaller than this in area is refused as flat (mm²).
pub const MIN_AREA: f64 = 1e-9;

/// One drawn curve of a profile, in sketch units (millimetres, sketch coordinates).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Curve2 {
    /// A straight segment from `a` to `b`.
    Line { a: Vec2, b: Vec2 },
    /// A circular arc from angle `start` sweeping `sweep` radians (positive is counter-clockwise).
    Arc { center: Vec2, radius: f64, start: f64, sweep: f64 },
    /// An elliptical arc. `x_axis` and `y_axis` are the ellipse's half-axes as vectors, so the
    /// point at parameter `t` is `center + x_axis*cos(t) + y_axis*sin(t)`.
    EllipseArc { center: Vec2, x_axis: Vec2, y_axis: Vec2, start: f64, sweep: f64 },
    /// A cubic Bézier from `p0` to `p3`.
    Cubic { p0: Vec2, p1: Vec2, p2: Vec2, p3: Vec2 },
}

fn dot(a: Vec2, b: Vec2) -> f64 {
    a.x * b.x + a.y * b.y
}

fn cross(a: Vec2, b: Vec2) -> f64 {
    a.x * b.y - a.y * b.x
}

fn len(a: Vec2) -> f64 {
    dot(a, a).sqrt()
}

fn finite(p: Vec2) -> bool {
    p.is_finite()
}

fn ellipse_point(c: &Curve2, t: f64) -> Vec2 {
    match *c {
        Curve2::EllipseArc { center, x_axis, y_axis, .. } => {
            center + x_axis * t.cos() + y_axis * t.sin()
        }
        _ => Vec2::ZERO,
    }
}

/// Samples a full turn is split into, for area and containment tests.
const SAMPLES_PER_TURN: f64 = 64.0;

impl Curve2 {
    /// Where the curve starts.
    pub fn start(&self) -> Vec2 {
        match *self {
            Curve2::Line { a, .. } => a,
            Curve2::Arc { center, radius, start, .. } => {
                center + Vec2::new(radius * start.cos(), radius * start.sin())
            }
            Curve2::EllipseArc { start, .. } => ellipse_point(self, start),
            Curve2::Cubic { p0, .. } => p0,
        }
    }

    /// Where the curve ends.
    pub fn end(&self) -> Vec2 {
        match *self {
            Curve2::Line { b, .. } => b,
            Curve2::Arc { center, radius, start, sweep } => {
                let e = start + sweep;
                center + Vec2::new(radius * e.cos(), radius * e.sin())
            }
            Curve2::EllipseArc { start, sweep, .. } => ellipse_point(self, start + sweep),
            Curve2::Cubic { p3, .. } => p3,
        }
    }

    /// The same curve drawn the other way.
    pub fn reversed(&self) -> Curve2 {
        match *self {
            Curve2::Line { a, b } => Curve2::Line { a: b, b: a },
            Curve2::Arc { center, radius, start, sweep } => {
                Curve2::Arc { center, radius, start: start + sweep, sweep: -sweep }
            }
            Curve2::EllipseArc { center, x_axis, y_axis, start, sweep } => Curve2::EllipseArc {
                center,
                x_axis,
                y_axis,
                start: start + sweep,
                sweep: -sweep,
            },
            Curve2::Cubic { p0, p1, p2, p3 } => Curve2::Cubic { p0: p3, p1: p2, p2: p1, p3: p0 },
        }
    }

    /// Whether every number the curve carries is finite and its size is usable.
    fn well_formed(&self) -> bool {
        match *self {
            Curve2::Line { a, b } => finite(a) && finite(b),
            Curve2::Arc { center, radius, start, sweep } => {
                finite(center) && radius.is_finite() && radius > 1e-9 && start.is_finite() && sweep.is_finite()
            }
            Curve2::EllipseArc { center, x_axis, y_axis, start, sweep } => {
                finite(center)
                    && finite(x_axis)
                    && finite(y_axis)
                    && len(x_axis) > 1e-9
                    && len(y_axis) > 1e-9
                    && start.is_finite()
                    && sweep.is_finite()
            }
            Curve2::Cubic { p0, p1, p2, p3 } => finite(p0) && finite(p1) && finite(p2) && finite(p3),
        }
    }

    /// The kernel segments the curve becomes: one for a line, an arc or a cubic; one per 90° of
    /// sweep for an elliptical arc.
    fn segs(&self) -> Vec<Seg2> {
        match *self {
            Curve2::Line { a, b } => vec![Seg2::Line { a, b }],
            Curve2::Arc { center, radius, start, sweep } => vec![Seg2::Arc { center, radius, start, sweep }],
            Curve2::EllipseArc { center, x_axis, y_axis, start, sweep } => {
                let pieces = ((sweep.abs() / (PI / 2.0)).ceil()).max(1.0);
                let pieces = if pieces.is_finite() { pieces as usize } else { 1 };
                let d = sweep / pieces as f64;
                let w = (d / 2.0).cos();
                (0..pieces)
                    .map(|i| {
                        let t0 = start + d * i as f64;
                        let t1 = t0 + d;
                        let tm = 0.5 * (t0 + t1);
                        let radial = x_axis * tm.cos() + y_axis * tm.sin();
                        let apex = center + radial * (1.0 / w);
                        let arc = Curve2::EllipseArc { center, x_axis, y_axis, start: t0, sweep: d };
                        Seg2::Conic { a: ellipse_point(&arc, t0), apex, b: ellipse_point(&arc, t1), w }
                    })
                    .collect()
            }
            Curve2::Cubic { p0, p1, p2, p3 } => vec![Seg2::Cubic { p0, p1, p2, p3 }],
        }
    }

    /// Adds the points after the start of the curve, ending at its end point.
    fn sample_into(&self, out: &mut Vec<Vec2>) {
        let (n, from, to) = match *self {
            Curve2::Line { .. } => (1usize, 0.0, 0.0),
            Curve2::Arc { start, sweep, .. } => (
                (sweep.abs() / (std::f64::consts::TAU / SAMPLES_PER_TURN)).ceil().max(2.0) as usize,
                start,
                start + sweep,
            ),
            Curve2::EllipseArc { start, sweep, .. } => (
                (sweep.abs() / (std::f64::consts::TAU / SAMPLES_PER_TURN)).ceil().max(2.0) as usize,
                start,
                start + sweep,
            ),
            Curve2::Cubic { .. } => (16, 0.0, 1.0),
        };
        for i in 1..=n {
            let u = i as f64 / n as f64;
            let p = match *self {
                Curve2::Line { a, b } => a + (b - a) * u,
                Curve2::Arc { center, radius, .. } => {
                    let t = from + (to - from) * u;
                    center + Vec2::new(radius * t.cos(), radius * t.sin())
                }
                Curve2::EllipseArc { .. } => ellipse_point(self, from + (to - from) * u),
                Curve2::Cubic { p0, p1, p2, p3 } => {
                    let v = 1.0 - u;
                    p0 * (v * v * v) + p1 * (3.0 * v * v * u) + p2 * (3.0 * v * u * u) + p3 * (u * u * u)
                }
            };
            out.push(p);
        }
    }
}

/// The closed polygon through the loop's curves, for area, winding and containment tests.
fn polygon_of(loops: &[Curve2]) -> Vec<Vec2> {
    let mut poly = Vec::new();
    if let Some(first) = loops.first() {
        poly.push(first.start());
    }
    for c in loops {
        c.sample_into(&mut poly);
    }
    // A full circle's samples end where they started; the polygon does not need that point twice.
    if poly.len() > 1 {
        let first = poly[0];
        let last = poly[poly.len() - 1];
        if len(last - first) <= JOIN_TOL {
            poly.pop();
        }
    }
    poly
}

/// Twice the signed area of a closed polygon (positive counter-clockwise).
fn double_area(poly: &[Vec2]) -> f64 {
    let n = poly.len();
    if n < 3 {
        return 0.0;
    }
    let mut s = 0.0;
    for i in 0..n {
        s += cross(poly[i], poly[(i + 1) % n]);
    }
    s
}

/// Whether `p` is strictly inside the closed polygon (ray crossing to the right).
fn inside(poly: &[Vec2], p: Vec2) -> bool {
    let n = poly.len();
    if n < 3 {
        return false;
    }
    let mut hit = false;
    for i in 0..n {
        let a = poly[i];
        let b = poly[(i + 1) % n];
        if (a.y > p.y) != (b.y > p.y) {
            let t = (p.y - a.y) / (b.y - a.y);
            let x = a.x + (b.x - a.x) * t;
            if x > p.x {
                hit = !hit;
            }
        }
    }
    hit
}

/// Whether the two segments cross each other properly (sharing an end point does not count).
fn crosses(a: Vec2, b: Vec2, c: Vec2, d: Vec2) -> bool {
    let d1 = cross(b - a, c - a);
    let d2 = cross(b - a, d - a);
    let d3 = cross(d - c, a - c);
    let d4 = cross(d - c, b - c);
    d1 * d2 < 0.0 && d3 * d4 < 0.0
}

/// Whether the polygon crosses itself.
fn self_crossing(poly: &[Vec2]) -> bool {
    let n = poly.len();
    if n < 4 {
        return false;
    }
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        for j in (i + 1)..n {
            // Skip the pairs that share a vertex.
            if j == i || (j + 1) % n == i || j == (i + 1) % n {
                continue;
            }
            let (c, d) = (poly[j], poly[(j + 1) % n]);
            let lo_x = a.x.min(b.x).max(c.x.min(d.x));
            let hi_x = a.x.max(b.x).min(c.x.max(d.x));
            if lo_x > hi_x {
                continue;
            }
            let lo_y = a.y.min(b.y).max(c.y.min(d.y));
            let hi_y = a.y.max(b.y).min(c.y.max(d.y));
            if lo_y > hi_y {
                continue;
            }
            if crosses(a, b, c, d) {
                return true;
            }
        }
    }
    false
}

/// A checked loop: its curves and the polygon through them.
struct Checked {
    curves: Vec<Curve2>,
    poly: Vec<Vec2>,
    area: f64,
}

fn check_loop(loops: &[Curve2], index: usize) -> Result<Checked> {
    if loops.is_empty() {
        return Err(KernelError::Invalid(format!("loop {index} has no curves")));
    }
    for (i, c) in loops.iter().enumerate() {
        if !c.well_formed() {
            return Err(KernelError::Invalid(format!("loop {index}, curve {i}: not finite or of zero size")));
        }
    }
    for i in 0..loops.len() {
        let end = loops[i].end();
        let next = loops[(i + 1) % loops.len()].start();
        let gap = len(next - end);
        if !(gap <= JOIN_TOL) {
            return Err(KernelError::Invalid(format!(
                "loop {index} is open: curve {i} ends {gap:.3e} mm from where the next one starts"
            )));
        }
    }
    let poly = polygon_of(loops);
    // Crossing first: a bow tie's two lobes wind opposite ways and cancel, so it reads as no
    // area, and "it crosses itself" is the reason a person can act on.
    if self_crossing(&poly) {
        return Err(KernelError::Invalid(format!("loop {index} crosses itself")));
    }
    let area = double_area(&poly) / 2.0;
    if !(area.abs() > MIN_AREA) {
        return Err(KernelError::Invalid(format!("loop {index} has no area ({area:.3e} mm2)")));
    }
    Ok(Checked { curves: loops.to_vec(), poly, area })
}

impl Checked {
    /// The loop with the winding `counter_clockwise` asks for.
    fn oriented(&self, counter_clockwise: bool) -> Vec<Curve2> {
        let is_ccw = self.area > 0.0;
        if is_ccw == counter_clockwise {
            return self.curves.clone();
        }
        self.curves.iter().rev().map(Curve2::reversed).collect()
    }
}

/// Turns a group of drawn loops into the regions the kernel sweeps.
///
/// The largest loop of each group is the outer boundary and the loops drawn inside it are its
/// holes, whichever way they were drawn. Loops that are disjoint give several regions. A loop
/// inside a hole is refused: a region is one outer boundary and its holes, so that shape is two
/// regions and the drawing has to say which one it means.
pub fn regions_from_loops(loops: &[Vec<Curve2>]) -> Result<Vec<Region2>> {
    if loops.is_empty() {
        return Err(KernelError::Invalid("no profile selected".into()));
    }
    let mut checked = Vec::with_capacity(loops.len());
    for (i, l) in loops.iter().enumerate() {
        checked.push(check_loop(l, i)?);
    }
    // How many loops each one sits inside.
    let mut depth = vec![0usize; checked.len()];
    for i in 0..checked.len() {
        let p = match checked[i].poly.first() {
            Some(p) => *p,
            None => return Err(KernelError::Invalid(format!("loop {i} has no points"))),
        };
        for j in 0..checked.len() {
            if i == j {
                continue;
            }
            if inside(&checked[j].poly, p) {
                depth[i] += 1;
            }
        }
    }
    if depth.iter().all(|d| *d > 0) {
        return Err(KernelError::Invalid(
            "no outer loop: the loops overlap or each one sits inside another".into(),
        ));
    }
    if let Some(i) = depth.iter().position(|d| *d > 1) {
        return Err(KernelError::Invalid(format!(
            "loop {i} sits inside a hole; a region is one outer boundary and its holes, so draw that shape as its own region"
        )));
    }
    let mut regions = Vec::new();
    for i in 0..checked.len() {
        if depth[i] != 0 {
            continue;
        }
        let outer = Loop2 { segs: checked[i].oriented(true).iter().flat_map(Curve2::segs).collect() };
        let mut holes = Vec::new();
        for j in 0..checked.len() {
            if depth[j] != 1 {
                continue;
            }
            let p = match checked[j].poly.first() {
                Some(p) => *p,
                None => continue,
            };
            if inside(&checked[i].poly, p) {
                holes.push(Loop2 { segs: checked[j].oriented(false).iter().flat_map(Curve2::segs).collect() });
            }
        }
        regions.push(Region2 { outer, holes });
    }
    Ok(regions)
}

/// [`regions_from_loops`] for a drawing that must give exactly one region.
pub fn region_from_loops(loops: &[Vec<Curve2>]) -> Result<Region2> {
    let mut regions = regions_from_loops(loops)?;
    if regions.len() != 1 {
        return Err(KernelError::Invalid(format!(
            "expected one region, the loops give {}",
            regions.len()
        )));
    }
    regions.pop().ok_or_else(|| KernelError::Invalid("no region".into()))
}

/// A closed loop of straight lines through the points, in order: what a CAD boundary or hatch
/// pick returns. A repeated last point is not needed and is dropped.
pub fn loop_from_polyline(points: &[Vec2]) -> Result<Vec<Curve2>> {
    let mut pts: Vec<Vec2> = points.to_vec();
    if pts.len() > 1 {
        let first = pts[0];
        let last = pts[pts.len() - 1];
        if len(last - first) <= JOIN_TOL {
            pts.pop();
        }
    }
    if pts.len() < 3 {
        return Err(KernelError::Invalid(format!(
            "a closed loop needs three points, this one has {}",
            pts.len()
        )));
    }
    Ok((0..pts.len())
        .map(|i| Curve2::Line { a: pts[i], b: pts[(i + 1) % pts.len()] })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(h: f64) -> Vec<Curve2> {
        let pts = [Vec2::new(-h, -h), Vec2::new(h, -h), Vec2::new(h, h), Vec2::new(-h, h)];
        loop_from_polyline(&pts).expect("a square loop")
    }

    fn circle(c: Vec2, r: f64) -> Vec<Curve2> {
        vec![Curve2::Arc { center: c, radius: r, start: 0.0, sweep: std::f64::consts::TAU }]
    }

    #[test]
    fn a_clockwise_square_is_turned_counter_clockwise() {
        let mut l = square(10.0);
        l.reverse();
        for c in &mut l {
            *c = c.reversed();
        }
        let region = region_from_loops(&[l]).expect("one region");
        assert_eq!(region.outer.segs.len(), 4);
        let poly = polygon_of(
            &region
                .outer
                .segs
                .iter()
                .map(|s| match *s {
                    Seg2::Line { a, b } => Curve2::Line { a, b },
                    _ => Curve2::Line { a: Vec2::ZERO, b: Vec2::ZERO },
                })
                .collect::<Vec<_>>(),
        );
        assert!(double_area(&poly) > 0.0, "the outer loop must come out counter-clockwise");
    }

    #[test]
    fn an_island_inside_becomes_a_hole() {
        let region = region_from_loops(&[square(10.0), circle(Vec2::ZERO, 3.0)]).expect("one region");
        assert_eq!(region.holes.len(), 1, "the circle is a hole");
        assert_eq!(region.outer.segs.len(), 4);
        assert_eq!(region.holes[0].segs.len(), 1, "a full circle stays one arc");
    }

    #[test]
    fn an_open_loop_is_refused() {
        let mut l = square(10.0);
        l.pop();
        let err = region_from_loops(&[l]).expect_err("an open loop must be refused");
        assert!(format!("{err}").contains("open"), "{err}");
    }

    #[test]
    fn a_flat_loop_is_refused() {
        let pts = [Vec2::new(0.0, 0.0), Vec2::new(5.0, 0.0), Vec2::new(10.0, 0.0)];
        let l = loop_from_polyline(&pts).expect("a loop of three points");
        let err = region_from_loops(&[l]).expect_err("a flat loop must be refused");
        assert!(format!("{err}").contains("no area"), "{err}");
    }

    #[test]
    fn a_figure_eight_is_refused() {
        let pts = [
            Vec2::new(0.0, 0.0),
            Vec2::new(10.0, 0.0),
            Vec2::new(0.0, 10.0),
            Vec2::new(10.0, 10.0),
        ];
        let l = loop_from_polyline(&pts).expect("a loop");
        let err = region_from_loops(&[l]).expect_err("a crossing loop must be refused");
        assert!(format!("{err}").contains("crosses itself"), "{err}");
    }

    #[test]
    fn a_loop_inside_a_hole_is_refused() {
        let inner = circle(Vec2::ZERO, 1.0);
        let err = region_from_loops(&[square(10.0), circle(Vec2::ZERO, 3.0), inner])
            .expect_err("a loop inside a hole must be refused");
        assert!(format!("{err}").contains("inside a hole"), "{err}");
    }

    #[test]
    fn disjoint_loops_give_several_regions() {
        let a = loop_from_polyline(&[
            Vec2::new(0.0, 0.0),
            Vec2::new(4.0, 0.0),
            Vec2::new(4.0, 4.0),
            Vec2::new(0.0, 4.0),
        ])
        .expect("a loop");
        let b = loop_from_polyline(&[
            Vec2::new(10.0, 0.0),
            Vec2::new(14.0, 0.0),
            Vec2::new(14.0, 4.0),
            Vec2::new(10.0, 4.0),
        ])
        .expect("a loop");
        let regions = regions_from_loops(&[a, b]).expect("two regions");
        assert_eq!(regions.len(), 2);
        assert!(regions.iter().all(|r| r.holes.is_empty()));
    }
}
