//! Cutting curves where they cross, so the loops they bound can be traced.
//!
//! A drawing's curves cross each other, and a graph only has faces where the crossings are nodes.
//! [`split_crossings`] finds where two segments meet and cuts both there, keeping every piece a piece
//! of the same curve, so a caller's curve ids survive the cut.
//!
//! Two straight segments are solved exactly. Any other pair is located by alternating the exact
//! projections the segments already have, from the closest of a set of samples, until the two parameters
//! stop moving: the crossing is then known to `tol` mm and the pieces either side are exact pieces of the
//! same curves, because `Seg2Geom::split_at` is exact for every kind. That tolerance is the location of a
//! node, not a number a caller reports: lengths, areas and centres stay the exact measures.

use lili_geom_core::{Seg2Geom as _, Vec2Geom as _};
use sketcore_record::Seg2;

/// Samples a curved segment is searched at before the projections refine a crossing.
const SEARCH_SAMPLES: usize = 32;

/// Where two segments cross, as each one's own parameter, or `None` when they do not cross inside both.
pub fn crossing(p: &Seg2, q: &Seg2, tol: f64) -> Option<(f64, f64)> {
    let inside = |t: f64| t > 1e-9 && t < 1.0 - 1e-9;
    if let (Seg2::Line { a, b }, Seg2::Line { a: c, b: d }) = (*p, *q) {
        let (r, s) = (b - a, d - c);
        let den = r.cross(s);
        if den.abs() < 1e-15 {
            return None;
        }
        let (u, v) = ((c - a).cross(s) / den, (c - a).cross(r) / den);
        return (inside(u) && inside(v)).then_some((u, v));
    }
    // The closest sample is the seed; the exact projections then walk to the crossing.
    let mut seed = (0.0, f64::INFINITY);
    for k in 0..=SEARCH_SAMPLES {
        let t = k as f64 / SEARCH_SAMPLES as f64;
        let d = p.point_at(t).dist(q.point_at(q.closest_param(p.point_at(t))));
        if d < seed.1 {
            seed = (t, d);
        }
    }
    let (mut tp, _) = seed;
    let mut tq = q.closest_param(p.point_at(tp));
    for _ in 0..32 {
        let next_p = p.closest_param(q.point_at(tq));
        let next_q = q.closest_param(p.point_at(next_p));
        let moved = (next_p - tp).abs().max((next_q - tq).abs());
        tp = next_p;
        tq = next_q;
        if moved < 1e-15 {
            break;
        }
    }
    if !(inside(tp) && inside(tq)) {
        return None;
    }
    (p.point_at(tp).dist(q.point_at(tq)) <= tol).then_some((tp, tq))
}

/// The curves with every crossing cut into a node, each curve's pieces in its own order. A curve whose
/// segments do not cross anything is handed back as it was.
pub fn split_crossings(curves: &[Vec<Seg2>], tol: f64) -> Vec<Vec<Seg2>> {
    let mut cuts: Vec<Vec<Vec<f64>>> = curves.iter().map(|c| vec![Vec::new(); c.len()]).collect();
    for (ci, c) in curves.iter().enumerate() {
        for (si, p) in c.iter().enumerate() {
            for (cj, d) in curves.iter().enumerate().skip(ci) {
                for (sj, q) in d.iter().enumerate() {
                    if ci == cj && si >= sj {
                        continue;
                    }
                    if let Some((tp, tq)) = crossing(p, q, tol) {
                        cuts[ci][si].push(tp);
                        cuts[cj][sj].push(tq);
                    }
                }
            }
        }
    }
    let mut out = Vec::with_capacity(curves.len());
    for (ci, c) in curves.iter().enumerate() {
        let mut pieces = Vec::new();
        for (si, seg) in c.iter().enumerate() {
            let mut ts = cuts[ci][si].clone();
            ts.sort_by(f64::total_cmp);
            ts.dedup_by(|a, b| (*a - *b).abs() < 1e-12);
            let mut rest = *seg;
            let mut at = 0.0;
            for t in ts {
                if !(t > at + 1e-12 && t < 1.0 - 1e-12) {
                    continue;
                }
                let local = (t - at) / (1.0 - at);
                let (head, tail) = rest.split_at(local);
                pieces.push(head);
                rest = tail;
                at = t;
            }
            pieces.push(rest);
        }
        out.push(pieces);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::loop_length;
    use sketcore_record::{Loop2, Vec2};

    fn line(a: (f64, f64), b: (f64, f64)) -> Seg2 {
        Seg2::Line { a: Vec2::new(a.0, a.1), b: Vec2::new(b.0, b.1) }
    }

    fn total_length(segs: &[Seg2]) -> f64 {
        loop_length(&Loop2 { segs: segs.to_vec() }).unwrap_or(f64::NAN)
    }

    /// Two straight lines crossing in the middle are cut into four pieces, two of each.
    #[test]
    fn two_crossing_lines_are_cut_into_four_pieces() {
        let curves = vec![vec![line((0.0, 0.0), (10.0, 0.0))], vec![line((5.0, -5.0), (5.0, 5.0))]];
        let split = split_crossings(&curves, 1e-9);
        let counts: Vec<usize> = split.iter().map(|c| c.len()).collect();
        let lengths: Vec<f64> = split.iter().map(|c| total_length(c)).collect();
        println!("SPLIT: plus sign, pieces per curve {counts:?} against [2, 2], lengths {lengths:?} against [10, 10]");
        assert_eq!(counts, vec![2, 2], "each line is cut once");
        assert!((lengths[0] - 10.0).abs() < 1e-9, "lengths {lengths:?}");
        assert!((lengths[1] - 10.0).abs() < 1e-9, "lengths {lengths:?}");
    }

    /// A line crossing a quarter arc cuts the arc where it crosses, and the pieces are the same arc.
    #[test]
    fn a_line_crossing_an_arc_cuts_the_arc_exactly() {
        let quarter = Seg2::Arc { center: Vec2::new(0.0, 0.0), radius: 10.0, start: 0.0, sweep: std::f64::consts::FRAC_PI_2 };
        let original = quarter.length();
        let curves = vec![vec![quarter], vec![line((0.0, 5.0), (10.0, 5.0))]];
        let split = split_crossings(&curves, 1e-9);
        let counts: Vec<usize> = split.iter().map(|c| c.len()).collect();
        let arc_lengths = total_length(&split[0]);
        println!(
            "SPLIT: line through a quarter arc, pieces per curve {counts:?} against [2, 2], arc pieces {arc_lengths:.9} mm against {original:.9}"
        );
        assert_eq!(counts, vec![2, 2], "the arc and the line are each cut once");
        assert!((arc_lengths - original).abs() < 1e-9, "the pieces are the arc: {arc_lengths} against {original}");
        let first = split[0][0].length();
        println!("SPLIT: first arc piece {first:.9} mm against {:.9}", 10.0 * std::f64::consts::FRAC_PI_6);
        assert!((first - 10.0 * std::f64::consts::FRAC_PI_6).abs() < 1e-6, "first piece {first}");
    }

    /// Segments that do not cross are handed back untouched.
    #[test]
    fn segments_that_miss_are_left_alone() {
        let curves = vec![vec![line((0.0, 0.0), (10.0, 0.0))], vec![line((0.0, 5.0), (10.0, 5.0))]];
        let split = split_crossings(&curves, 1e-9);
        let counts: Vec<usize> = split.iter().map(|c| c.len()).collect();
        println!("SPLIT: two parallel lines, pieces per curve {counts:?} against [1, 1]");
        assert_eq!(counts, vec![1, 1]);
    }
}
