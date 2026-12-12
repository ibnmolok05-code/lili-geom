//! One edge where two curves lie on top of each other.
//!
//! A drawing often draws the same boundary twice: two rooms sharing a wall, a line retraced the other
//! way. Traced as they are, each shared edge would be a face on both sides of itself and a sliver of no
//! area between them. [`dedupe_segments`] keeps the first segment of each coincidence, in the caller's
//! own order, and drops the rest: the earliest curve in the caller's order names the shared edge, which
//! is the rule lili-3d's profile builder uses today.
//!
//! This is coincidence, not overlap: two segments that share both ends within `tol` are one. A segment
//! that covers part of another is not handled here; cutting first with `crate::split_crossings` makes the
//! shared ends meet, and this then sees them as one.

use lili_geom_core::{Seg2Geom as _, Vec2Geom as _};
use sketcore_record::Seg2;

/// The curves with coincident segments dropped: the first of each pair kept, the later ones removed. A
/// curve keeps its place, so a caller's ids survive; one whose every segment was a duplicate is empty.
pub fn dedupe_segments(curves: &[Vec<Seg2>], tol: f64) -> Vec<Vec<Seg2>> {
    let mut kept: Vec<Seg2> = Vec::new();
    let mut out: Vec<Vec<Seg2>> = Vec::with_capacity(curves.len());
    for curve in curves {
        let mut pieces = Vec::new();
        for &seg in curve {
            let (a, b) = (seg.start(), seg.end());
            let same = kept.iter().any(|k| {
                let (c, d) = (k.start(), k.end());
                (a.dist(c) <= tol && b.dist(d) <= tol) || (a.dist(d) <= tol && b.dist(c) <= tol)
            });
            if same {
                continue;
            }
            kept.push(seg);
            pieces.push(seg);
        }
        out.push(pieces);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{loop_area, trace_loops};
    use sketcore_record::{Loop2, Vec2};

    fn line(a: (f64, f64), b: (f64, f64)) -> Seg2 {
        Seg2::Line { a: Vec2::new(a.0, a.1), b: Vec2::new(b.0, b.1) }
    }

    /// The same line drawn both ways is one line.
    #[test]
    fn a_line_drawn_twice_the_other_way_is_one_line() {
        let curves = vec![vec![line((0.0, 0.0), (10.0, 0.0))], vec![line((10.0, 0.0), (0.0, 0.0))]];
        let kept = dedupe_segments(&curves, 1e-6);
        let counts: Vec<usize> = kept.iter().map(|c| c.len()).collect();
        println!("DEDUPE: one line drawn both ways, pieces per curve {counts:?} against [1, 0]");
        assert_eq!(counts, vec![1, 0], "the first is kept and the retrace dropped");
    }

    /// A square whose top side is drawn twice still traces one loop of the square's area.
    #[test]
    fn a_square_with_a_retraced_side_traces_one_loop() {
        let curves = vec![
            vec![line((0.0, 0.0), (100.0, 0.0)), line((100.0, 0.0), (100.0, 60.0))],
            vec![line((100.0, 60.0), (0.0, 60.0)), line((0.0, 60.0), (0.0, 0.0))],
            vec![line((0.0, 60.0), (100.0, 60.0))],
        ];
        let kept = dedupe_segments(&curves, 1e-6);
        let counts: Vec<usize> = kept.iter().map(|c| c.len()).collect();
        let flat: Vec<Vec<Seg2>> = kept.into_iter().filter(|c| !c.is_empty()).collect();
        let loops = trace_loops(&flat, 1e-6);
        let area = loops.first().map(|l| loop_area(&Loop2 { segs: l.segs.clone() }).unwrap_or(f64::NAN)).unwrap_or(f64::NAN);
        println!("DEDUPE: square with a retraced side, pieces per curve {counts:?}, {} loops, area {area:.3} mm2 against 6000", loops.len());
        assert_eq!(counts, vec![2, 2, 0], "the retraced side is dropped");
        assert_eq!(loops.len(), 1, "one loop, not a sliver and a loop");
        assert!((area - 6000.0).abs() < 1e-9, "area {area}");
    }

    /// Two segments a millimetre apart are two segments.
    #[test]
    fn segments_that_are_not_the_same_are_kept() {
        let curves = vec![vec![line((0.0, 0.0), (10.0, 0.0))], vec![line((0.0, 0.001), (10.0, 0.001))]];
        let kept = dedupe_segments(&curves, 1e-6);
        let counts: Vec<usize> = kept.iter().map(|c| c.len()).collect();
        println!("DEDUPE: two lines 0.001 mm apart, pieces per curve {counts:?} against [1, 1]");
        assert_eq!(counts, vec![1, 1]);
    }
}
