//! The 2D questions a caller asks of a profile: whether a point lies inside a loop, and where on a
//! curve its closest point to a point is.
//!
//! The arithmetic is the core's, and it is re-exported with these two names so a drawing-side
//! caller needs neither `lili-geom-core` nor a trait import: `Loop2Geom` and `Seg2Geom` are the
//! kernel's own answers to these questions, and reaching them should not mean depending on a
//! sub-crate of this one.

use lili_geom_core::profile::{Loop2Geom as _, Seg2Geom as _};
use sketcore_record::{Loop2, Seg2, Vec2};

/// Whether `p` lies inside `loop2`: even-odd containment against the loop's polyline at the core's
/// 1e-3 chord tolerance, so a point within that distance of a curved side is decided by the
/// approximation, not by the curve. A loop that is not closed answers for the polygon it makes.
pub fn loop_contains(loop2: &Loop2, p: Vec2) -> bool {
    loop2.contains(p)
}

/// The parameter, on `segment`'s own 0..=1, of the point of the segment closest to `p`: the exact
/// projection for a line, and sampling followed by Newton for the curved kinds. `0.0` for a segment
/// that is not finite, which has no closest point to give.
pub fn curve_closest_param(segment: &Seg2, p: Vec2) -> f64 {
    let t = segment.closest_param(p);
    if t.is_finite() { t } else { 0.0 }
}
