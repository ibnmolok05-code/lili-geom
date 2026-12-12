//! Which loop is a region's boundary and which loops are its holes.
//!
//! A drawing gives closed loops, not regions: one loop outside, others inside it, and a loop drawn
//! inside a hole is an island again, with a boundary of its own. [`nest_loops`] decides that from the
//! loops alone, by every point of one loop against the polygon through another, sampled the way the
//! 2D bridge samples for winding and area. A loop is inside another only when all of it is: two faces
//! that share an edge or touch at a corner are neighbours, not one inside the other. It reports indices, so a caller keeps its own curve ids and
//! its own order.
//!
//! This is topology, not measurement: the sampling decides which loop encloses which, and no number a
//! caller reports comes from it. Areas and centres stay [`crate::loop_area`] and
//! [`crate::loop_centroid`], which are exact for lines and arcs and refuse the rest.

use lili_geom_core::{Seg2Geom as _, Vec2Geom as _};
use sketcore_record::{Seg2, Vec2};

/// How many samples a full turn of a curve is split into, for the containment test.
pub const SAMPLES_PER_TURN: f64 = 64.0;

/// One region's boundary and its holes, as indices into the loops given to [`nest_loops`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Nested {
    /// The loop that bounds the region.
    pub outer: usize,
    /// The loops drawn inside it, each of which bounds nothing but a hole.
    pub holes: Vec<usize>,
}

/// How many points a segment contributes to the polygon, after its start.
fn samples(seg: &Seg2) -> usize {
    match *seg {
        Seg2::Line { .. } => 1,
        Seg2::Arc { sweep, .. } => ((sweep.abs() / (std::f64::consts::TAU / SAMPLES_PER_TURN)).ceil().max(2.0)) as usize,
        _ => 16,
    }
}

/// The polygon through a loop: its start, then each segment's samples, ending where the loop closes.
fn polygon(loop_: &[Seg2]) -> Vec<Vec2> {
    let mut poly = Vec::new();
    let Some(first) = loop_.first() else { return poly };
    poly.push(first.start());
    for seg in loop_ {
        let n = samples(seg);
        for i in 1..=n {
            poly.push(seg.point_at(i as f64 / n as f64));
        }
    }
    if poly.len() > 1 {
        let (a, b) = (poly[0], poly[poly.len() - 1]);
        if a.dist(b) <= 1e-9 {
            poly.pop();
        }
    }
    poly
}

/// Twice the signed area of a closed polygon, positive counter-clockwise.
fn double_area(poly: &[Vec2]) -> f64 {
    let n = poly.len();
    if n < 3 {
        return 0.0;
    }
    let mut s = 0.0;
    for i in 0..n {
        s += poly[i].cross(poly[(i + 1) % n]);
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
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        if (a.y > p.y) != (b.y > p.y) {
            let t = (p.y - a.y) / (b.y - a.y);
            if a.x + (b.x - a.x) * t > p.x {
                hit = !hit;
            }
        }
    }
    hit
}

/// The regions the loops enclose: each outermost loop with the loops drawn directly inside it as its
/// holes, and a loop drawn inside a hole as a region of its own. A loop that encloses nothing is not a
/// region and is left out.
pub fn nest_loops(loops: &[Vec<Seg2>]) -> Vec<Nested> {
    let polys: Vec<Vec<Vec2>> = loops.iter().map(|l| polygon(l)).collect();
    let areas: Vec<f64> = polys.iter().map(|p| double_area(p) / 2.0).collect();
    // The smallest loop that contains each one, which is the one that makes it a hole.
    let mut container: Vec<Option<usize>> = vec![None; loops.len()];
    for i in 0..loops.len() {
        if !(areas[i].abs() > 0.0) || polys[i].is_empty() {
            continue;
        }
        let mut best: Option<usize> = None;
        for j in 0..loops.len() {
            if i == j || !(areas[j].abs() > areas[i].abs()) {
                continue;
            }
            // The first point is the cheap question, and it is enough to rule a loop out. A loop is
            // inside another only when all of it is, so that two faces sharing an edge or a corner are
            // neighbours and neither is the other's hole.
            if !inside(&polys[j], polys[i][0]) || !polys[i].iter().all(|&p| inside(&polys[j], p)) {
                continue;
            }
            if best.map_or(true, |b| areas[j].abs() < areas[b].abs()) {
                best = Some(j);
            }
        }
        container[i] = best;
    }
    // Depth by containment: an outermost loop is depth 0, a hole in it depth 1, an island in that hole
    // depth 2, and an even depth bounds a region.
    let mut depth: Vec<Option<usize>> = vec![None; loops.len()];
    for i in 0..loops.len() {
        let mut d = 0;
        let mut cur = i;
        let mut guard = 0;
        while let Some(c) = container[cur] {
            if let Some(known) = depth[c] {
                d = known + 1;
                break;
            }
            d += 1;
            cur = c;
            guard += 1;
            if guard > loops.len() {
                break;
            }
        }
        depth[i] = Some(d);
    }
    // Every even depth bounds a region: the outside at 0, an island inside a hole at 2, and so on.
    let mut regions: Vec<Nested> = Vec::new();
    let mut slot: Vec<Option<usize>> = vec![None; loops.len()];
    for i in 0..loops.len() {
        if areas[i].abs() > 0.0 && depth[i].is_some_and(|d| d % 2 == 0) {
            slot[i] = Some(regions.len());
            regions.push(Nested { outer: i, holes: Vec::new() });
        }
    }
    // Every odd depth is a hole in the loop that directly contains it.
    for i in 0..loops.len() {
        if !depth[i].is_some_and(|d| d % 2 == 1) {
            continue;
        }
        if let Some(c) = container[i] {
            if let Some(r) = slot[c] {
                regions[r].holes.push(i);
            }
        }
    }
    regions
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{loop_area, loop_length};
    use sketcore_record::Loop2;

    fn line(a: (f64, f64), b: (f64, f64)) -> Seg2 {
        Seg2::Line { a: Vec2::new(a.0, a.1), b: Vec2::new(b.0, b.1) }
    }

    fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<Seg2> {
        vec![line((x0, y0), (x1, y0)), line((x1, y0), (x1, y1)), line((x1, y1), (x0, y1)), line((x0, y1), (x0, y0))]
    }

    fn area_of(l: &[Seg2]) -> f64 {
        loop_area(&Loop2 { segs: l.to_vec() }).unwrap_or(f64::NAN)
    }

    /// A square with a square drawn inside it is one region with one hole.
    #[test]
    fn a_loop_inside_another_is_a_hole() {
        let loops = vec![rect(0.0, 0.0, 100.0, 60.0), rect(40.0, 20.0, 60.0, 40.0)];
        let regions = nest_loops(&loops);
        let outer = area_of(&loops[regions[0].outer]);
        let holes: Vec<f64> = regions[0].holes.iter().map(|&h| area_of(&loops[h])).collect();
        println!("NEST: one region, outer {outer:.3} mm2 against 6000, holes {holes:?} against [400], regions {}", regions.len());
        assert_eq!(regions.len(), 1, "one region");
        assert_eq!(regions[0].outer, 0, "the big square is the boundary");
        assert_eq!(regions[0].holes, vec![1], "the small one is its hole");
        assert!((outer - 6000.0).abs() < 1e-9, "outer {outer}");
        assert!((holes[0] - 400.0).abs() < 1e-9, "hole {holes:?}");
    }

    /// A loop drawn inside a hole is an island: a region of its own, with no holes of its own.
    #[test]
    fn an_island_inside_a_hole_is_its_own_region() {
        let loops = vec![rect(0.0, 0.0, 100.0, 60.0), rect(10.0, 10.0, 90.0, 50.0), rect(40.0, 25.0, 60.0, 35.0)];
        let regions = nest_loops(&loops);
        let shapes: Vec<(usize, Vec<usize>)> = regions.iter().map(|r| (r.outer, r.holes.clone())).collect();
        println!("NEST: island in a hole, {} regions, {shapes:?} against [(0, [1]), (2, [])]", regions.len());
        assert_eq!(regions.len(), 2, "the outer with its hole, and the island");
        assert_eq!(regions[0].outer, 0);
        assert_eq!(regions[0].holes, vec![1]);
        assert_eq!(regions[1].outer, 2);
        assert!(regions[1].holes.is_empty());
    }

    /// Two squares that do not touch are two regions, and neither is a hole.
    #[test]
    fn separate_loops_are_separate_regions() {
        let loops = vec![rect(0.0, 0.0, 100.0, 60.0), rect(200.0, 0.0, 250.0, 50.0)];
        let regions = nest_loops(&loops);
        let lengths: Vec<f64> = loops.iter().map(|l| loop_length(&Loop2 { segs: l.clone() }).unwrap_or(f64::NAN)).collect();
        println!("NEST: two separate squares, {} regions, no holes, lengths {lengths:?} against [320, 200]", regions.len());
        assert_eq!(regions.len(), 2);
        assert!(regions.iter().all(|r| r.holes.is_empty()));
    }

    /// The faces of one arrangement are neighbours, not holes of one another: three faces that share
    /// edges come back as three regions, none of them inside another.
    #[test]
    fn faces_that_share_an_edge_are_neighbours_not_holes() {
        // Two 100 x 100 squares crossing at a corner leave three faces: 7500, 2500 and 7500 mm2.
        let loops = vec![
            vec![
                line((0.0, 0.0), (100.0, 0.0)),
                line((100.0, 0.0), (100.0, 50.0)),
                line((100.0, 50.0), (50.0, 50.0)),
                line((50.0, 50.0), (50.0, 100.0)),
                line((50.0, 100.0), (0.0, 100.0)),
                line((0.0, 100.0), (0.0, 0.0)),
            ],
            vec![
                line((100.0, 50.0), (100.0, 100.0)),
                line((100.0, 100.0), (50.0, 100.0)),
                line((50.0, 100.0), (50.0, 50.0)),
                line((50.0, 50.0), (100.0, 50.0)),
            ],
            vec![
                line((100.0, 100.0), (100.0, 50.0)),
                line((100.0, 50.0), (150.0, 50.0)),
                line((150.0, 50.0), (150.0, 150.0)),
                line((150.0, 150.0), (50.0, 150.0)),
                line((50.0, 150.0), (50.0, 100.0)),
                line((50.0, 100.0), (100.0, 100.0)),
            ],
        ];
        let regions = nest_loops(&loops);
        let shapes: Vec<(usize, Vec<usize>)> = regions.iter().map(|r| (r.outer, r.holes.clone())).collect();
        let areas: Vec<f64> = regions.iter().map(|r| area_of(&loops[r.outer])).collect();
        println!(
            "NEST: three faces of two crossing squares, {} regions, {shapes:?} against [(0, []), (1, []), (2, [])], areas {areas:?} against [7500, 2500, 7500]",
            regions.len()
        );
        assert_eq!(regions.len(), 3, "each face bounds itself: {shapes:?}");
        assert!(regions.iter().all(|r| r.holes.is_empty()), "no face is a hole of another: {shapes:?}");
        let total: f64 = areas.iter().sum();
        assert!((total - 17500.0).abs() < 1e-9, "the faces add up to the union: {areas:?}");
    }
}
