//! The curves-to-loops graph: what a drawing's curves bound when they are handed over as the segments
//! they are, rather than as loops someone has already ordered.
//!
//! [`trace_loops`] merges curve ends that are within a tolerance into one node, prunes an edge with a
//! free end as a dangling one, and traces the faces with the first clockwise turn at every node. Each
//! bounded face comes out counter-clockwise, the outside face clockwise and is dropped. Every traced
//! loop says which input curve each of its segments came from, so a caller keeps its own ids.
//!
//! What it does not do, on purpose and in one place at a time: it does not split a curve where it
//! crosses another, does not merge two segments lying on top of each other, and does not nest one loop
//! inside another. A caller that needs those does them before and after this.

use std::collections::HashMap;

use lili_geom_core::{Seg2Geom as _, Vec2Geom as _};
use sketcore_record::{Seg2, Vec2};

/// How far apart two curve ends may be and still be one node (mm).
pub const NODE_TOL: f64 = 1e-6;

/// A closed loop the graph traced.
#[derive(Clone, Debug)]
pub struct TracedLoop {
    /// Its segments, in order of travel, each in the direction the loop runs.
    pub segs: Vec<Seg2>,
    /// Which input curve each segment came from, in the same order.
    pub curves: Vec<usize>,
}

/// One direction of travel along one input segment.
#[derive(Clone, Copy)]
struct Dir {
    from: usize,
    to: usize,
    seg: Seg2,
    curve: usize,
}

fn heading(s: &Seg2) -> f64 {
    let t = s.start_tangent();
    t.y.atan2(t.x)
}

fn arriving(s: &Seg2) -> f64 {
    let t = s.end_tangent();
    let mut a = t.y.atan2(t.x) + std::f64::consts::PI;
    if a > std::f64::consts::PI {
        a -= std::f64::consts::TAU;
    }
    a
}

/// End points within `tol` of each other, as one node.
struct Nodes {
    points: Vec<Vec2>,
    grid: HashMap<(i64, i64), Vec<usize>>,
    tol: f64,
}

impl Nodes {
    fn new(tol: f64) -> Nodes {
        Nodes { points: Vec::new(), grid: HashMap::new(), tol: if tol.is_finite() && tol > 0.0 { tol } else { NODE_TOL } }
    }

    fn cell(&self, p: Vec2) -> (i64, i64) {
        ((p.x / self.tol).floor() as i64, (p.y / self.tol).floor() as i64)
    }

    /// The node at `p`, made when there is none yet. `None` for a point that is not finite.
    fn node(&mut self, p: Vec2) -> Option<usize> {
        if !(p.x.is_finite() && p.y.is_finite()) {
            return None;
        }
        let (cx, cy) = self.cell(p);
        for dx in -1..=1 {
            for dy in -1..=1 {
                if let Some(ids) = self.grid.get(&(cx + dx, cy + dy)) {
                    for &i in ids {
                        if self.points[i].dist(p) <= self.tol {
                            return Some(i);
                        }
                    }
                }
            }
        }
        let id = self.points.len();
        self.points.push(p);
        self.grid.entry((cx, cy)).or_default().push(id);
        Some(id)
    }
}

/// The closed loops `curves` bound: each curve as the segments it is made of, in any order and either
/// direction, with `tol` as the distance two ends may be apart and still be one node. A curve that is
/// already closed (a circle drawn as one arc) is a loop of its own.
pub fn trace_loops(curves: &[Vec<Seg2>], tol: f64) -> Vec<TracedLoop> {
    let mut nodes = Nodes::new(tol);
    let tol = nodes.tol;
    let mut dirs: Vec<Dir> = Vec::new();
    let mut pairs: Vec<usize> = Vec::new();
    let mut und: Vec<(usize, usize)> = Vec::new();
    let mut closed: Vec<TracedLoop> = Vec::new();
    for (ci, curve) in curves.iter().enumerate() {
        for &seg in curve {
            let (a, b) = (seg.start(), seg.end());
            if !(a.x.is_finite() && a.y.is_finite() && b.x.is_finite() && b.y.is_finite()) {
                continue;
            }
            if a.dist(b) <= tol {
                if seg.length() > tol {
                    closed.push(TracedLoop { segs: vec![seg], curves: vec![ci] });
                }
                continue;
            }
            let (Some(u), Some(v)) = (nodes.node(a), nodes.node(b)) else { continue };
            if u == v {
                continue;
            }
            let id = und.len();
            und.push((u, v));
            dirs.push(Dir { from: u, to: v, seg, curve: ci });
            pairs.push(id);
            dirs.push(Dir { from: v, to: u, seg: seg.reversed(), curve: ci });
            pairs.push(id);
        }
    }
    // An edge with a free end is no part of a loop: prune until none is left.
    let mut alive = vec![true; und.len()];
    loop {
        let mut deg = vec![0usize; nodes.points.len()];
        for (i, &(u, v)) in und.iter().enumerate() {
            if alive[i] {
                deg[u] += 1;
                deg[v] += 1;
            }
        }
        let mut changed = false;
        for (i, &(u, v)) in und.iter().enumerate() {
            if alive[i] && (deg[u] < 2 || deg[v] < 2) {
                alive[i] = false;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    // The ways out of every node, by heading.
    let mut out: Vec<Vec<usize>> = vec![Vec::new(); nodes.points.len()];
    for (i, d) in dirs.iter().enumerate() {
        if alive[pairs[i]] {
            out[d.from].push(i);
        }
    }
    for list in out.iter_mut() {
        list.sort_by(|&a, &b| heading(&dirs[a].seg).total_cmp(&heading(&dirs[b].seg)));
    }
    let mut used = vec![false; dirs.len()];
    let mut loops: Vec<TracedLoop> = Vec::new();
    for start in 0..dirs.len() {
        if used[start] || !alive[pairs[start]] {
            continue;
        }
        let mut segs = Vec::new();
        let mut ids = Vec::new();
        let mut cur = start;
        loop {
            used[cur] = true;
            segs.push(dirs[cur].seg);
            ids.push(dirs[cur].curve);
            let node = dirs[cur].to;
            let back = arriving(&dirs[cur].seg);
            // The first edge clockwise from the way we came in: the largest heading below `back`, and
            // when there is none, the largest there is (that is the turn across the wrap).
            let mut next: Option<usize> = None;
            for &cand in &out[node] {
                if cand == cur {
                    continue;
                }
                let a = heading(&dirs[cand].seg);
                if a < back - 1e-12 && next.map_or(true, |b| a > heading(&dirs[b].seg)) {
                    next = Some(cand);
                }
            }
            let next = next.or_else(|| {
                out[node].iter().copied().filter(|&c| c != cur).max_by(|&a, &b| heading(&dirs[a].seg).total_cmp(&heading(&dirs[b].seg)))
            });
            match next {
                Some(n) if n != start && !used[n] => cur = n,
                _ => break,
            }
        }
        // The outside face runs clockwise and encloses a negative area: it is not a loop of anything.
        let area: f64 = segs.iter().map(|s| s.area_term()).sum();
        if area > 0.0 && !segs.is_empty() {
            loops.push(TracedLoop { segs, curves: ids });
        }
    }
    loops.extend(closed);
    loops
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{loop_area, loop_centroid, loop_length};
    use sketcore_record::Loop2;

    fn line(a: (f64, f64), b: (f64, f64)) -> Seg2 {
        Seg2::Line { a: Vec2::new(a.0, a.1), b: Vec2::new(b.0, b.1) }
    }

    /// Four sides handed over out of order and in both directions, as a drawing's curves are: one loop
    /// comes back, counter-clockwise, with the numbers a person works out by hand.
    #[test]
    fn a_square_given_as_four_stray_segments_traces_one_loop() {
        let curves = vec![
            vec![line((100.0, 60.0), (0.0, 60.0))],
            vec![line((0.0, 0.0), (100.0, 0.0))],
            vec![line((100.0, 60.0), (100.0, 0.0))],
            vec![line((0.0, 60.0), (0.0, 0.0))],
        ];
        let loops = trace_loops(&curves, NODE_TOL);
        assert_eq!(loops.len(), 1, "one bounded face, and not the outside one too");
        let loop2 = Loop2 { segs: loops[0].segs.clone() };
        let area = loop_area(&loop2).expect("lines have an exact area");
        let length = loop_length(&loop2).expect("lines have an exact length");
        let centre = loop_centroid(&loop2).expect("lines have an exact centre");
        println!(
            "TRACE: square 100 x 60, area {area:.6} mm2 against 6000, length {length:.6} mm against 320, centre ({:.6}, {:.6}) against (50, 30), from curves {:?}",
            centre.x, centre.y, loops[0].curves
        );
        assert!((area - 6000.0).abs() < 1e-9, "area {area}");
        assert!((length - 320.0).abs() < 1e-9, "length {length}");
        assert!((centre.x - 50.0).abs() < 1e-9, "centre x {centre:?}");
        assert!((centre.y - 30.0).abs() < 1e-9, "centre y {centre:?}");
    }

    /// A stray edge hanging off a corner is pruned, and two separate squares stay two loops.
    #[test]
    fn a_dangling_edge_is_pruned_and_two_squares_stay_two_loops() {
        let curves = vec![
            vec![line((0.0, 0.0), (100.0, 0.0)), line((100.0, 0.0), (100.0, 60.0))],
            vec![line((100.0, 60.0), (0.0, 60.0)), line((0.0, 60.0), (0.0, 0.0))],
            vec![line((0.0, 60.0), (-40.0, 90.0))],
            vec![
                line((200.0, 0.0), (250.0, 0.0)),
                line((250.0, 0.0), (250.0, 50.0)),
                line((250.0, 50.0), (200.0, 50.0)),
                line((200.0, 50.0), (200.0, 0.0)),
            ],
        ];
        let loops = trace_loops(&curves, NODE_TOL);
        let areas: Vec<f64> = loops.iter().map(|l| loop_area(&Loop2 { segs: l.segs.clone() }).unwrap_or(f64::NAN)).collect();
        println!("TRACE: two squares and a dangling edge, {} loops, areas {areas:?} against [6000, 2500]", loops.len());
        assert_eq!(loops.len(), 2, "the dangling edge is no loop: {areas:?}");
        let total: f64 = areas.iter().sum();
        assert!((total - 8500.0).abs() < 1e-9, "areas {areas:?}");
    }

    /// A circle drawn as one closed arc is a loop of its own, with no nodes to merge.
    #[test]
    fn a_closed_curve_is_a_loop_of_its_own() {
        let circle = Seg2::Arc { center: Vec2::new(10.0, 5.0), radius: 20.0, start: 0.0, sweep: std::f64::consts::TAU };
        let loops = trace_loops(&[vec![circle]], NODE_TOL);
        assert_eq!(loops.len(), 1);
        let loop2 = Loop2 { segs: loops[0].segs.clone() };
        let area = loop_area(&loop2).expect("an arc has an exact area");
        let length = loop_length(&loop2).expect("an arc has an exact length");
        println!("TRACE: circle r 20, area {area:.6} mm2 against {:.6}, length {length:.6} mm against {:.6}", std::f64::consts::PI * 400.0, std::f64::consts::TAU * 20.0);
        assert!((area - std::f64::consts::PI * 400.0).abs() < 1e-9, "area {area}");
        assert!((length - std::f64::consts::TAU * 20.0).abs() < 1e-9, "length {length}");
    }
}
