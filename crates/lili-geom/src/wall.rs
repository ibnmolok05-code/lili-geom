//! A wall as one exact solid: a plan centreline given its thickness (mitred at the corners),
//! extruded to its height, with rectangular openings cut through it.
//!
//! What a BIM element needs from the kernel instead of a triangle BSP: a wall is a solid whose
//! volume, faces and STEP export are exact, and an opening is a boolean rather than a mesh cut.
//! The plan comes from the same 2D bridge a drawing does (`Region2`), so a wall and a drawn
//! outline are the same geometry.
//!
//! Units are millimetres. Every error says which input was wrong.

use sketcore_record::{Plane, Vec2, Vec3};

use crate::build::{box_solid, extrude};
use crate::cad2d::{loop_from_polyline, region_from_loops};
use crate::{Body, BoolOp, KernelError, Result, boolean};

/// A rectangular opening through a wall: its plan rectangle (`plan[0]` the low corner, `plan[1]`
/// the high one) and the heights it spans, measured from the wall's foot.
#[derive(Clone, Copy, Debug)]
pub struct Opening {
    pub plan: [Vec2; 2],
    pub sill: f64,
    pub head: f64,
}

impl Opening {
    pub fn new(plan: [Vec2; 2], sill: f64, head: f64) -> Opening {
        Opening { plan, sill, head }
    }
}

/// The longest a mitre may run, as a multiple of half the thickness. Past it the wall folds back
/// on itself (a hairpin), and the mitred outline is a spike rather than a corner.
const MITRE_LIMIT: f64 = 4.0;

/// The plan outline of a wall of `thickness` along `centreline`: both sides offset by half the
/// thickness, mitred where the centreline turns, and closed across the two ends.
pub fn wall_plan(centreline: &[Vec2], thickness: f64) -> Result<Vec<Vec2>> {
    if !(thickness.is_finite() && thickness > 0.0) {
        return Err(KernelError::Invalid("a wall's thickness must be a positive length".into()));
    }
    if centreline.len() < 2 {
        return Err(KernelError::Invalid("a wall needs a centreline of at least two points".into()));
    }
    for (i, p) in centreline.iter().enumerate() {
        if !(p.x.is_finite() && p.y.is_finite()) {
            return Err(KernelError::Invalid(format!("centreline point {i} is not finite")));
        }
    }
    let half = thickness * 0.5;
    let left = offset_side(centreline, half, thickness)?;
    let right = offset_side(centreline, -half, thickness)?;
    let mut outline = left;
    outline.extend(right.into_iter().rev());
    Ok(outline)
}

/// One side of the centreline offset by `half` (negative for the other side), one point per
/// centreline point, mitred at the interior ones.
fn offset_side(points: &[Vec2], half: f64, thickness: f64) -> Result<Vec<Vec2>> {
    let n = points.len();
    // Each segment's unit direction and its left normal.
    let mut dir = Vec::with_capacity(n - 1);
    let mut normal = Vec::with_capacity(n - 1);
    for i in 0..n - 1 {
        let (dx, dy) = (points[i + 1].x - points[i].x, points[i + 1].y - points[i].y);
        let len = (dx * dx + dy * dy).sqrt();
        if !(len > 1e-9) {
            return Err(KernelError::Invalid(format!(
                "the centreline has no length between points {i} and {}",
                i + 1
            )));
        }
        let (ux, uy) = (dx / len, dy / len);
        dir.push((ux, uy));
        normal.push((-uy * half, ux * half));
    }
    let mut out = Vec::with_capacity(n);
    out.push(Vec2::new(points[0].x + normal[0].0, points[0].y + normal[0].1));
    for i in 1..n - 1 {
        let (px, py) = (points[i].x + normal[i - 1].0, points[i].y + normal[i - 1].1);
        let (qx, qy) = (points[i].x + normal[i].0, points[i].y + normal[i].1);
        let (d, e) = (dir[i - 1], dir[i]);
        let den = d.0 * e.1 - d.1 * e.0;
        // A hairpin: the two offset lines are parallel, so there is no corner to mitre.
        if den.abs() < 1e-9 {
            return Err(KernelError::Invalid(format!(
                "the centreline turns back on itself at point {i}: no mitre exists there"
            )));
        }
        let t = ((qx - px) * e.1 - (qy - py) * e.0) / den;
        let (mx, my) = (px + d.0 * t, py + d.1 * t);
        let reach = ((mx - points[i].x).powi(2) + (my - points[i].y).powi(2)).sqrt();
        if reach > MITRE_LIMIT * thickness {
            return Err(KernelError::Invalid(format!(
                "the corner at point {i} is too sharp for a mitre: it reaches {reach:.4} mm, more than {:.4}",
                MITRE_LIMIT * thickness
            )));
        }
        out.push(Vec2::new(mx, my));
    }
    let last = n - 1;
    out.push(Vec2::new(points[last].x + normal[last - 1].0, points[last].y + normal[last - 1].1));
    Ok(out)
}

/// A wall: `centreline` in the plan (XY, mm), `thickness` wide, `height` tall from the XY plane,
/// with each of `openings` cut through it.
pub fn wall(centreline: &[Vec2], thickness: f64, height: f64, openings: &[Opening]) -> Result<Body> {
    if !(height.is_finite() && height > 1e-6) {
        return Err(KernelError::Invalid("a wall's height must be a positive length".into()));
    }
    let outline = wall_plan(centreline, thickness)?;
    let region = region_from_loops(&[loop_from_polyline(&outline)?])?;
    let mut bodies = extrude(&Plane::XY, &[region], 0.0, height)?;
    if bodies.len() != 1 {
        return Err(KernelError::Invalid(format!(
            "a wall's plan came out as {} pieces, not one: the centreline crosses itself",
            bodies.len()
        )));
    }
    let mut body = bodies.pop().expect("one body");
    for (i, o) in openings.iter().enumerate() {
        if !(o.head.is_finite() && o.sill.is_finite() && o.head > o.sill) {
            return Err(KernelError::Invalid(format!("opening {i}: its head must be above its sill")));
        }
        if !(o.plan[0].x.is_finite() && o.plan[0].y.is_finite() && o.plan[1].x.is_finite() && o.plan[1].y.is_finite()) {
            return Err(KernelError::Invalid(format!("opening {i}: its plan is not finite")));
        }
        let lo = Vec3::new(o.plan[0].x.min(o.plan[1].x), o.plan[0].y.min(o.plan[1].y), o.sill);
        let hi = Vec3::new(o.plan[0].x.max(o.plan[1].x), o.plan[0].y.max(o.plan[1].y), o.head);
        let tool = box_solid(lo, hi)?;
        if let Some(cut) = boolean(&body, &tool, BoolOp::Cut)? {
            body = cut;
        }
    }
    Ok(body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::measure;

    fn p(x: f64, y: f64) -> Vec2 {
        Vec2::new(x, y)
    }

    fn volume(body: &Body) -> f64 {
        measure(body).expect("measured").volume
    }

    fn check(name: &str, body: &Body, expected: f64) {
        let v = volume(body);
        let err = (v - expected).abs() / expected;
        println!("{name}: volume={v:.4} expected={expected:.4} err={err:.2e} faces={}", body.face_count());
        assert!(err < 1e-9, "{name}: volume {v:.6} != {expected:.6}");
        assert!(body.validity().is_empty(), "{name}: {}", body.validity().join("; "));
    }

    /// 3000 long, 200 thick, 3000 tall: four sides and two caps.
    #[test]
    fn a_straight_wall_is_its_length_by_thickness_by_height() {
        let body = wall(&[p(0.0, 0.0), p(3000.0, 0.0)], 200.0, 3000.0, &[]).expect("a wall");
        check("straight wall 3000x200x3000", &body, 3000.0 * 200.0 * 3000.0);
        assert_eq!(body.face_count(), 6, "four sides and two caps");
    }

    /// Two 3000 legs at a right angle: the mitre makes the plan exactly (3000 + 3000) by 200.
    #[test]
    fn an_l_shaped_wall_mitres_its_corner() {
        let body = wall(&[p(0.0, 0.0), p(3000.0, 0.0), p(3000.0, 3000.0)], 200.0, 3000.0, &[]).expect("an L wall");
        check("L wall 3000+3000 by 200 by 3000", &body, (3000.0 + 3000.0) * 200.0 * 3000.0);
        assert_eq!(body.face_count(), 8, "six sides and two caps");
    }

    /// An opening through the first leg removes its own volume and nothing else.
    #[test]
    fn an_opening_is_cut_through_the_wall() {
        let opening = Opening::new([p(1000.0, -150.0), p(2000.0, 150.0)], 900.0, 2100.0);
        let body = wall(&[p(0.0, 0.0), p(3000.0, 0.0), p(3000.0, 3000.0)], 200.0, 3000.0, &[opening]).expect("a wall with an opening");
        let whole = (3000.0 + 3000.0) * 200.0 * 3000.0;
        check("L wall with a 1000x1200 opening", &body, whole - 1000.0 * 200.0 * 1200.0);
    }

    /// A hairpin has no mitre to build: it is refused with the point it happens at.
    #[test]
    fn a_wall_that_turns_back_on_itself_is_refused() {
        let e = wall(&[p(0.0, 0.0), p(1000.0, 0.0), p(0.0, 0.0)], 200.0, 3000.0, &[]).unwrap_err().to_string();
        assert!(e.contains("turns back on itself"), "{e}");
    }

    /// A corner sharp enough that the mitre would run off the end is refused, with its reach.
    #[test]
    fn a_corner_too_sharp_for_a_mitre_is_refused() {
        let e = wall(&[p(0.0, 0.0), p(3000.0, 0.0), p(0.0, 20.0)], 200.0, 3000.0, &[]).unwrap_err().to_string();
        assert!(e.contains("too sharp for a mitre"), "{e}");
    }
}
