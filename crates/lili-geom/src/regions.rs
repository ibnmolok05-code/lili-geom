//! A drawing's curves in, the regions they enclose out: the four steps in the order they belong.
//!
//! [`regions_from_curves`] is the call an app makes when it has curves rather than loops: it cuts them
//! where they cross (`crate::split_crossings`), keeps one edge where two lie on top of each other
//! (`crate::dedupe_segments`), traces the faces (`crate::trace_loops`) and decides which face is a hole
//! of which (`crate::nest_loops`). Each region reports the indices of the curves that bound it and of the
//! curves that bound each of its holes, so a caller keeps its own ids and can put the exact whole pieces
//! back afterwards if it wants to.
//!
//! Nothing here measures anything: a caller's numbers come from `crate::loop_area`, `crate::loop_length`
//! and `crate::loop_centroid`, which are exact for lines and arcs and refuse the rest.

use sketcore_record::{Loop2, Region2, Seg2};

use crate::{Nested, TracedLoop, dedupe_segments, nest_loops, split_crossings, trace_loops};

/// One region and the curves that bound it, as indices into the curves given.
#[derive(Clone, Debug)]
pub struct CurveRegion {
    /// The region itself: its outer loop and its holes.
    pub region: Region2,
    /// Which curve each of the outer loop's segments came from, in order.
    pub outer_curves: Vec<usize>,
    /// Which curve each hole's segments came from, one list per hole.
    pub hole_curves: Vec<Vec<usize>>,
}

/// The regions `curves` enclose, with every crossing cut and every shared edge counted once.
pub fn regions_from_curves(curves: &[Vec<Seg2>], tol: f64) -> Vec<CurveRegion> {
    let split = split_crossings(curves, tol);
    let deduped = dedupe_segments(&split, tol);
    let traced: Vec<TracedLoop> = trace_loops(&deduped, tol);
    let loops: Vec<Vec<Seg2>> = traced.iter().map(|t| t.segs.clone()).collect();
    let nested: Vec<Nested> = nest_loops(&loops);
    nested
        .into_iter()
        .map(|n| {
            let outer = &traced[n.outer];
            let holes: Vec<&TracedLoop> = n.holes.iter().map(|&h| &traced[h]).collect();
            CurveRegion {
                region: Region2 {
                    outer: Loop2 { segs: outer.segs.clone() },
                    holes: holes.iter().map(|h| Loop2 { segs: h.segs.clone() }).collect(),
                },
                outer_curves: outer.curves.clone(),
                hole_curves: holes.iter().map(|h| h.curves.clone()).collect(),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{loop_area, loop_length};
    use sketcore_record::Vec2;

    fn line(a: (f64, f64), b: (f64, f64)) -> Seg2 {
        Seg2::Line { a: Vec2::new(a.0, a.1), b: Vec2::new(b.0, b.1) }
    }

    /// A square with a square drawn inside it, every side a curve of its own: one region, one hole.
    #[test]
    fn a_square_with_a_square_inside_is_one_region_with_a_hole() {
        let curves = vec![
            vec![line((0.0, 0.0), (100.0, 0.0))],
            vec![line((100.0, 0.0), (100.0, 60.0))],
            vec![line((100.0, 60.0), (0.0, 60.0))],
            vec![line((0.0, 60.0), (0.0, 0.0))],
            vec![
                line((40.0, 20.0), (40.0, 40.0)),
                line((40.0, 40.0), (60.0, 40.0)),
                line((60.0, 40.0), (60.0, 20.0)),
                line((60.0, 20.0), (40.0, 20.0)),
            ],
        ];
        let regions = regions_from_curves(&curves, 1e-6);
        assert_eq!(regions.len(), 1, "one region");
        let r = &regions[0];
        let outer = loop_area(&r.region.outer).unwrap_or(f64::NAN);
        let hole = loop_area(&r.region.holes[0]).unwrap_or(f64::NAN);
        println!(
            "REGIONS: square 100 x 60 with a 20 x 20 hole, {} region(s), outer {outer:.3} mm2 against 6000, hole {hole:.3} mm2 against 400, outer curves {:?}, hole curves {:?}",
            regions.len(),
            r.outer_curves,
            r.hole_curves
        );
        assert!((outer - 6000.0).abs() < 1e-9, "outer {outer}");
        assert!((hole - 400.0).abs() < 1e-9, "hole {hole}");
        assert_eq!(r.outer_curves.len(), 4, "four curves bound the outside");
        assert_eq!(r.hole_curves.len(), 1, "one hole");
        assert!(r.hole_curves[0].iter().all(|&c| c == 4), "the hole is curve 4's four pieces");
    }

    /// Two squares overlapping at a corner are cut where they cross: three bounded faces, and their
    /// areas add up to the union.
    #[test]
    fn crossing_squares_are_cut_and_traced() {
        let a = vec![
            line((0.0, 0.0), (100.0, 0.0)),
            line((100.0, 0.0), (100.0, 100.0)),
            line((100.0, 100.0), (0.0, 100.0)),
            line((0.0, 100.0), (0.0, 0.0)),
        ];
        let b = vec![
            line((50.0, 50.0), (150.0, 50.0)),
            line((150.0, 50.0), (150.0, 150.0)),
            line((150.0, 150.0), (50.0, 150.0)),
            line((50.0, 150.0), (50.0, 50.0)),
        ];
        let regions = regions_from_curves(&vec![a, b], 1e-6);
        let areas: Vec<f64> = regions.iter().map(|r| loop_area(&r.region.outer).unwrap_or(f64::NAN)).collect();
        let total: f64 = areas.iter().map(|a| a.abs()).sum();
        let lengths: Vec<f64> = regions.iter().map(|r| loop_length(&r.region.outer).unwrap_or(f64::NAN)).collect();
        println!(
            "REGIONS: two 100 x 100 squares overlapping at a 50 x 50 corner, {} faces, areas {areas:?}, total {total:.3} mm2 against 17500, outer lengths {lengths:?}",
            regions.len()
        );
        assert_eq!(regions.len(), 3, "two squares crossing make three bounded faces");
        assert!((total - 17500.0).abs() < 1e-6, "the faces add up to the union: {areas:?}");
    }
}
