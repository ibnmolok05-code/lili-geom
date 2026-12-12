use serde::Serialize;
use sketcore_record::{Loop2, Region2, Seg2, Vec2, Vec3};
use lili_geom_core::Aabb3;
use lili_geom_core::Seg2Geom as _;

use crate::Result;
use crate::body::Body;
use crate::topo::{TopoCounts, merged_topology};

/// Measured properties of a body.
#[derive(Clone, Debug, Serialize)]
pub struct BodyMeasure {
    pub volume: f64,
    pub area: f64,
    pub centroid: Vec3,
    pub bbox: Aabb3,
    /// Raw kernel topology counts (closed curves and surfaces may be split in pieces).
    pub faces: usize,
    pub edges: usize,
    pub vertices: usize,
    pub shells: usize,
    /// Counts after merging split pieces of the same analytic surface/curve (comparable with
    /// systems that use periodic faces and edges).
    pub merged: TopoCounts,
    /// What volume, area and centre come from: `smlib` (exact, integrated on the surfaces) or
    /// `mesh` (a mesh body's own triangles).
    pub measured_by: &'static str,
    /// Anything the measurement says about itself.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

/// Volume, area, centre and box of a body, as [`measure`] works them out, without the topology
/// counts.
#[derive(Clone, Debug, Serialize)]
pub struct MassMeasure {
    pub volume: f64,
    pub area: f64,
    pub centroid: Vec3,
    pub bbox: Aabb3,
    /// As [`BodyMeasure::measured_by`].
    pub measured_by: &'static str,
    /// As [`BodyMeasure::notes`].
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

/// The relative accuracy SMLib integrates at: the finest the C API takes
/// ([`lili_geom_smlib::MEASURE_ACCURACY`], 1e-8). `smlib_brep_mass_properties` calls the
/// kernel's integration directly because SmApiBrepComputeMassProperties clamps to [1e-4, 1e-1],
/// which leaves curved faces off by 1e-5 to 1e-3; asking 1e-4 here threw that away.
const ACCURACY: f64 = lili_geom_smlib::MEASURE_ACCURACY;

/// Measure a body. A B-rep body's volume, area and centre are SMLib's, integrated on its exact
/// surfaces over its material regions (a sheet's: its faces' area and their centre, volume 0),
/// and its box is SMLib's exact box; a body SMLib cannot measure is an error. A mesh body is
/// measured from its triangles, exactly.
pub fn measure(b: &Body) -> Result<BodyMeasure> {
    let _span = lili_geom_profile::span("kernel", "measure");
    if let Some((pos, tris)) = b.triangle_mesh() {
        // Exact for a mesh body; topology counts are facets, sides and vertices.
        let m = b.mesh(&crate::MeshTolerance::chord(1.0))?;
        let mm = m.measure();
        let edges = b.mesh.as_ref().map(|m| m.edge_count()).unwrap_or(0);
        let merged =
            TopoCounts { faces: tris.len(), edges, vertices: pos.len(), face_types: [("mesh".to_string(), tris.len())].into_iter().collect() };
        return Ok(BodyMeasure {
            volume: mm.volume,
            area: mm.area,
            centroid: mm.centroid,
            bbox: m.bounds(),
            faces: tris.len(),
            edges,
            vertices: pos.len(),
            shells: 1,
            merged,
            measured_by: "mesh",
            notes: Vec::new(),
        });
    }
    let m = measure_mass(b)?;
    let topo = b.mesh(&crate::MeshTolerance::chord((b.size() * 1e-3).max(1e-3)))?;
    Ok(BodyMeasure {
        volume: m.volume,
        area: m.area,
        centroid: m.centroid,
        bbox: m.bbox,
        faces: b.face_count(),
        edges: b.edge_count(),
        vertices: b.vertex_count(),
        shells: b.shell_count(),
        merged: merged_topology(b, &topo)?,
        measured_by: m.measured_by,
        notes: m.notes,
    })
}

/// [`measure`]'s volume, area, centre and box alone (for callers that need no topology counts,
/// such as an interference check).
pub fn measure_mass(b: &Body) -> Result<MassMeasure> {
    let _span = lili_geom_profile::span("kernel", "measure_mass");
    if b.triangle_mesh().is_some() {
        let m = measure(b)?;
        return Ok(MassMeasure { volume: m.volume, area: m.area, centroid: m.centroid, bbox: m.bbox, measured_by: m.measured_by, notes: m.notes });
    }
    let m = crate::guard("SMLib mass properties", || {
        b.smlib()?.mass_properties(ACCURACY).map_err(|e| crate::KernelError::smlib("SMLib mass properties", e))
    })?;
    let [x, y, z] = m.centroid;
    Ok(MassMeasure { volume: m.volume, area: m.area, centroid: Vec3::new(x, y, z), bbox: b.exact_bounds()?, measured_by: "smlib", notes: Vec::new() })
}

/// The area a closed loop encloses, mm², by Green's theorem over its segments: worked out exactly for a
/// loop of lines and arcs, `None` for one with a Bézier or a conic in it, whose term is integrated
/// rather than worked out (so it is not exact, and a caller measuring a solid keeps the solid).
pub fn loop_area(loop2: &Loop2) -> Option<f64> {
    let mut sum = 0.0;
    for segment in &loop2.segs {
        match *segment {
            Seg2::Line { .. } | Seg2::Arc { .. } => sum += segment.area_term(),
            Seg2::Cubic { .. } | Seg2::Conic { .. } | Seg2::Bezier { .. } => return None,
        }
    }
    sum.is_finite().then_some(sum)
}

/// The length of a closed loop's boundary, mm: worked out exactly for a loop of lines and arcs, `None`
/// for one with a cubic, a conic or a Bezier in it, whose length is integrated rather than worked out
/// (so it is not exact, and a caller measuring a solid keeps the solid's own perimeter). The segment
/// lengths are `lili_geom_core::Seg2Geom::length`, the one length function in the workspace.
pub fn loop_length(loop2: &Loop2) -> Option<f64> {
    let mut sum = 0.0;
    for segment in &loop2.segs {
        match *segment {
            Seg2::Line { .. } | Seg2::Arc { .. } => sum += segment.length(),
            Seg2::Cubic { .. } | Seg2::Conic { .. } | Seg2::Bezier { .. } => return None,
        }
    }
    sum.is_finite().then_some(sum)
}

/// The volume between two planes over `region`, mm³: the region's area times the distance between the
/// planes at the region's own area centre. Each plane is given as `[gx, gy, c]`, meaning
/// `z = gx·x + gy·y + c` in mm — a level top is `[0, 0, z]`, and a wall's or a floor's sloping top is the
/// plane it already carries.
///
/// It is exact for a region of lines and arcs between two planes, and it is the same number as the
/// prismatoid sum a caller would make over the same ring, because a plane integrated over a region is its
/// value at the region's area centre times the area. `None` when a loop holds a curve whose area or centre
/// is integrated rather than worked out, when the region encloses nothing, when a plane is not a number, or
/// when the top is not above the bottom at the centre — which leaves the caller its own sum.
pub fn swept_volume_sloped(region: &Region2, bottom: [f64; 3], top: [f64; 3]) -> Option<f64> {
    if !bottom.iter().chain(top.iter()).all(|v| v.is_finite()) {
        return None;
    }
    let (mut area, mut mx, mut my) = (0.0, 0.0, 0.0);
    for (loop2, sign) in std::iter::once((&region.outer, 1.0)).chain(region.holes.iter().map(|h| (h, -1.0))) {
        let a = loop_area(loop2)?.abs();
        let c = loop_centroid(loop2)?;
        area += sign * a;
        mx += sign * a * c.x;
        my += sign * a * c.y;
    }
    if !(area.is_finite() && area > 0.0) {
        return None;
    }
    let (cx, cy) = (mx / area, my / area);
    let height = (top[0] - bottom[0]) * cx + (top[1] - bottom[1]) * cy + (top[2] - bottom[2]);
    (height.is_finite() && height > 0.0).then_some(area * height)
}

/// The centroid of the area a closed loop encloses, mm, by Green's theorem over its segments: the first
/// moments of the same integral [`loop_area`] sums, so a loop of lines and arcs has an exact centre and
/// one with a cubic, a conic or a Bezier in it has `None` (its moments are integrated, not worked out).
/// `None` too for a loop that encloses nothing, whose centre is undefined. This is the area's centre, not
/// the centre of the boundary: a volume's own centre is the solid's, from [`measure_mass`].
pub fn loop_centroid(loop2: &Loop2) -> Option<Vec2> {
    let area = loop_area(loop2)?;
    if !area.is_finite() || !(area.abs() > 0.0) {
        return None;
    }
    let (mut mx, mut my) = (0.0, 0.0);
    for segment in &loop2.segs {
        match *segment {
            Seg2::Line { a, b } => {
                // The first moments of a straight segment, elementary.
                mx += (b.y - a.y) * (a.x * a.x + a.x * b.x + b.x * b.x) / 3.0;
                my += (b.x - a.x) * (a.y * a.y + a.y * b.y + b.y * b.y) / 3.0;
            }
            Seg2::Arc { center, radius, start, sweep } => {
                let (x2dy, y2dx) = arc_moments(center, radius, start, sweep);
                mx += x2dy;
                my += y2dx;
            }
            Seg2::Cubic { .. } | Seg2::Conic { .. } | Seg2::Bezier { .. } => return None,
        }
    }
    let (cx, cy) = (mx / (2.0 * area), -my / (2.0 * area));
    (cx.is_finite() && cy.is_finite()).then_some(Vec2::new(cx, cy))
}

/// The two first moments of a circular arc, exactly: with `x = cx + r cos t` and `y = cy + r sin t`
/// over `start..start + sweep`, every term is elementary.
fn arc_moments(center: Vec2, radius: f64, start: f64, sweep: f64) -> (f64, f64) {
    let (t0, t1) = (start, start + sweep);
    let cos2 = |t: f64| t / 2.0 + (2.0 * t).sin() / 4.0;
    let sin2 = |t: f64| t / 2.0 - (2.0 * t).sin() / 4.0;
    let cos3 = |t: f64| t.sin() - t.sin().powi(3) / 3.0;
    let sin3 = |t: f64| -t.cos() + t.cos().powi(3) / 3.0;
    let x2dy = radius
        * (center.x * center.x * (t1.sin() - t0.sin())
            + 2.0 * center.x * radius * (cos2(t1) - cos2(t0))
            + radius * radius * (cos3(t1) - cos3(t0)));
    let y2dx = -radius
        * (center.y * center.y * (t0.cos() - t1.cos())
            + 2.0 * center.y * radius * (sin2(t1) - sin2(t0))
            + radius * radius * (sin3(t1) - sin3(t0)));
    (x2dy, y2dx)
}

/// The volume of `region` swept straight up by `height` mm, mm³, without building the solid: the area its
/// outer loop encloses less the area of its holes, times the height. The solid's own measurement
/// ([`extrude`] then [`measure_mass`]) is the reference this is tested against, and the answer a caller
/// gets for a region this declines: `None` when a loop has a segment whose area is not exact, when the
/// region encloses nothing, or when the height is not a positive length.
pub fn swept_volume(region: &Region2, height: f64) -> Option<f64> {
    if !height.is_finite() || height <= 0.0 {
        return None;
    }
    let outer = loop_area(&region.outer)?.abs();
    let mut holes = 0.0;
    for hole in &region.holes {
        holes += loop_area(hole)?.abs();
    }
    let net = outer - holes;
    (net.is_finite() && net > 0.0).then_some(net * height)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{extrude, loop_from_polyline, region_from_loops};
    use crate::{BoolOp, boolean, cylinder, torus};
    use lili_geom_core::prelude::*;

    /// The mass properties alone are [`measure`]'s, to the bit; and on a curved intersection
    /// they are the textbook ones.
    #[test]
    fn mass_alone_is_the_full_measure() {
        let ring = torus(Vec3::ZERO, 10.0, 2.0).unwrap();
        let post = cylinder(Vec3::new(10.0, 0.0, -5.0), Vec3::Z, 1.5, 10.0).unwrap();
        let shared = boolean(&ring, &post, BoolOp::Intersect).unwrap().unwrap();
        for b in [&ring, &shared] {
            let (full, mass) = (measure(b).unwrap(), measure_mass(b).unwrap());
            assert_eq!(full.volume.to_bits(), mass.volume.to_bits());
            assert_eq!(full.area.to_bits(), mass.area.to_bits());
            assert_eq!(full.centroid, mass.centroid);
            assert_eq!((full.bbox.min, full.bbox.max), (mass.bbox.min, mass.bbox.max));
        }
        let want = 2.0 * std::f64::consts::PI.powi(2) * 10.0 * 4.0;
        let got = measure_mass(&ring).unwrap().volume;
        assert!((got - want).abs() < 1e-3 * want, "{got} against {want}");
        assert!(measure(&ring).unwrap().merged.faces > 0);
    }

    /// A sloped top is the area at the region's own centre times the height there, and a level one is
    /// [`swept_volume`], the call it stands beside. The numbers are the ones an integral of the same planes
    /// gives: 100 x 60,000 for the level rectangle, plus 0.1 x the rectangle's own first moment for the slope.
    #[test]
    fn a_sloped_top_measures_the_area_at_the_regions_centre() {
        use sketcore_record::{Loop2, Region2, Vec2};
        let ring = |pts: &[(f64, f64)]| Loop2::polygon(&pts.iter().map(|&(x, y)| Vec2::new(x, y)).collect::<Vec<_>>());
        let region = Region2 { outer: ring(&[(0.0, 0.0), (200.0, 0.0), (200.0, 300.0), (0.0, 300.0)]), holes: vec![] };

        let level = swept_volume_sloped(&region, [0.0, 0.0, 0.0], [0.0, 0.0, 100.0]).unwrap();
        assert!((level - 6_000_000.0).abs() < 1e-6, "{level}");
        let swept = swept_volume(&region, 100.0).unwrap();
        assert!((level - swept).abs() < 1e-9 * swept, "a level top is swept_volume: {level} against {swept}");

        // z = 100 + 0.1x over 200 x 300 mm: 6,000,000 + 0.1 x 100 x 60,000.
        let sloped = swept_volume_sloped(&region, [0.0, 0.0, 0.0], [0.1, 0.0, 100.0]).unwrap();
        assert!((sloped - 6_600_000.0).abs() < 1e-6, "{sloped}");

        // The same with a 100 x 100 island in the corner: area 50,000, its centre (110, 170), so 111 up.
        let islanded = Region2 {
            outer: ring(&[(0.0, 0.0), (200.0, 0.0), (200.0, 300.0), (0.0, 300.0)]),
            holes: vec![ring(&[(0.0, 0.0), (100.0, 0.0), (100.0, 100.0), (0.0, 100.0)])],
        };
        let with_hole = swept_volume_sloped(&islanded, [0.0, 0.0, 0.0], [0.1, 0.0, 100.0]).unwrap();
        assert!((with_hole - 5_550_000.0).abs() < 1e-6, "{with_hole}");

        // A top below its bottom, and a plane that is not a number, are refused rather than answered.
        assert!(swept_volume_sloped(&region, [0.0, 0.0, 100.0], [0.0, 0.0, 0.0]).is_none());
        assert!(swept_volume_sloped(&region, [f64::NAN, 0.0, 0.0], [0.0, 0.0, 100.0]).is_none());
    }

    /// A cube 1000 mm from the origin with one 0.5 mm² facet left out: about the box's centre
    /// the sums miss a cone of that facet to the centre (0.08 %), where about the origin they are
    /// 17 % over. Closed, it measures the same about either.
    // A body's measured volume does not depend on where it sits: the same revolved ring of cones
    // and cylinders, moved far from the origin, measures what it measures at the origin.
    use crate::{revolve, transform};
    use sketcore_record::{Loop2, Plane, Region2, Vec2};
    use std::f64::consts::{PI, TAU};

    /// A loop's length and its area centre beside the numbers worked out by hand: a 100 x 60 rectangle,
    /// a circle of radius 25 about (40, -15), and a loop with a cubic in it, which both decline rather
    /// than integrate. Read the lines that start LOOP.
    #[test]
    fn loop_length_and_centroid_are_the_textbook_ones() {
        let rect = Loop2::polygon(&[
            Vec2::new(0.0, 0.0),
            Vec2::new(100.0, 0.0),
            Vec2::new(100.0, 60.0),
            Vec2::new(0.0, 60.0),
        ]);
        let length = loop_length(&rect).expect("a rectangle of lines has an exact length");
        let centre = loop_centroid(&rect).expect("a rectangle of lines has an exact centre");
        println!(
            "LOOP: rectangle 100 x 60, length {length:.6} mm against 320, centre ({:.6}, {:.6}) against (50, 30)",
            centre.x, centre.y
        );
        assert!((length - 320.0).abs() < 1e-9, "length {length}");
        assert!((centre.x - 50.0).abs() < 1e-9, "centre x {centre:?}");
        assert!((centre.y - 30.0).abs() < 1e-9, "centre y {centre:?}");

        let circle = Loop2::circle(Vec2::new(40.0, -15.0), 25.0);
        let length = loop_length(&circle).expect("a circle of arcs has an exact length");
        let centre = loop_centroid(&circle).expect("a circle of arcs has an exact centre");
        println!(
            "LOOP: circle r 25 about (40, -15), length {length:.6} mm against {:.6}, centre ({:.6}, {:.6}) against (40, -15)",
            TAU * 25.0,
            centre.x,
            centre.y
        );
        assert!((length - TAU * 25.0).abs() < 1e-9, "length {length}");
        assert!((centre.x - 40.0).abs() < 1e-9, "centre x {centre:?}");
        assert!((centre.y + 15.0).abs() < 1e-9, "centre y {centre:?}");

        let curved = Loop2 {
            segs: vec![
                Seg2::Line { a: Vec2::new(0.0, 0.0), b: Vec2::new(500.0, 0.0) },
                Seg2::Cubic {
                    p0: Vec2::new(500.0, 0.0),
                    p1: Vec2::new(600.0, 300.0),
                    p2: Vec2::new(300.0, 600.0),
                    p3: Vec2::new(0.0, 0.0),
                },
            ],
        };
        assert_eq!(loop_length(&curved), None, "a cubic's length is integrated, so it is declined");
        assert_eq!(loop_centroid(&curved), None, "a cubic's moment is integrated, so it is declined");
    }

    /// Ring cross-section in (radius, height): cones top and bottom, cylinders inside and out.
    const PROFILE: [(f64, f64); 6] = [(5.0, 0.0), (9.0, 0.0), (11.0, 2.0), (11.0, 6.0), (8.0, 8.0), (5.0, 8.0)];

    /// Pappus: 2π × the section's first moment about the axis.
    fn ring_volume() -> f64 {
        let mut moment6 = 0.0;
        for (i, &(x0, y0)) in PROFILE.iter().enumerate() {
            let (x1, y1) = PROFILE[(i + 1) % PROFILE.len()];
            moment6 += (x0 + x1) * (x0 * y1 - x1 * y0);
        }
        TAU * moment6 / 6.0
    }

    fn revolved(plane: &Plane, pts: &[Vec2]) -> Body {
        let region = Region2 { outer: Loop2::polygon(pts), holes: vec![] };
        revolve(plane, &[region], Vec2::ZERO, Vec2::Y, TAU).unwrap().pop().unwrap()
    }

    fn rel(a: f64, b: f64) -> f64 {
        (a - b).abs() / b.abs()
    }

    #[test]
    fn ring_volume_does_not_depend_on_placement() {
        let pts: Vec<Vec2> = PROFILE.iter().map(|&(r, z)| Vec2::new(r, z)).collect();
        let base = revolved(&Plane::XZ, &pts);
        let at_origin = measure(&base).unwrap();
        assert!(rel(at_origin.volume, ring_volume()) < 1e-4, "{} vs {}", at_origin.volume, ring_volume());
        for d in [100.0, 1000.0, 10000.0] {
            for axis in [Vec3::X, Vec3::Y, Vec3::Z, Vec3::new(1.0, 1.0, 1.0)] {
                let m = measure(&transform(&base, axis * d, Vec3::ZERO, Vec3::Z, 0.0).unwrap()).unwrap();
                assert!(rel(m.volume, at_origin.volume) < 1e-6, "moved {d} along {axis:?}: {} vs {}", m.volume, at_origin.volume);
                let off = m.centroid - at_origin.centroid - axis * d;
                assert!(off.len() < 1e-6 * d, "centroid moved {d} along {axis:?}: off by {off:?}");
            }
        }
    }

    #[test]
    fn cylinder_and_cone_volumes_far_from_the_origin() {
        let (r, h) = (7.0, 12.0);
        // A frustum, radii 7 and 3, height 10: πh/3 (R² + Rr + r²).
        let frustum = [Vec2::new(0.0, 0.0), Vec2::new(7.0, 0.0), Vec2::new(3.0, 10.0), Vec2::new(0.0, 10.0)];
        let cone_volume = PI * 10.0 / 3.0 * (49.0 + 21.0 + 9.0);
        for at in [Vec3::ZERO, Vec3::new(5000.0, -3000.0, 8000.0)] {
            let cyl = measure(&cylinder(at, Vec3::Z, r, h).unwrap()).unwrap();
            assert!(rel(cyl.volume, PI * r * r * h) < 5e-4, "cylinder at {at:?}: {}", cyl.volume);
            let cone = measure(&revolved(&Plane { origin: at, ..Plane::XZ }, &frustum)).unwrap();
            assert!(rel(cone.volume, cone_volume) < 5e-4, "frustum at {at:?}: {} vs {cone_volume}", cone.volume);
        }
    }

    /// A swept profile, worked out from the profile, is the solid the kernel builds and measures: rectangles, an
    /// L, a many-vertex polyline, one with holes, one with a point on the sweep axis, and a circle of arcs.
    #[test]
    fn a_swept_profile_is_the_solid_the_kernel_builds() {
        fn region(outer: &[(f64, f64)], holes: &[&[(f64, f64)]]) -> Region2 {
            let loop_of = |points: &[(f64, f64)]| {
                let pts: Vec<Vec2> = points.iter().map(|&(x, y)| Vec2::new(x, y)).collect();
                loop_from_polyline(&pts).unwrap()
            };
            let mut loops = vec![loop_of(outer)];
            for hole in holes {
                loops.push(loop_of(hole));
            }
            region_from_loops(&loops).unwrap()
        }
        let rect = [(0.0, 0.0), (1000.0, 0.0), (1000.0, 200.0), (0.0, 200.0)];
        let ell = [(0.0, 0.0), (3000.0, 0.0), (3000.0, 500.0), (1200.0, 500.0), (1200.0, 2400.0), (0.0, 2400.0)];
        let many: Vec<(f64, f64)> = (0..64).map(|i| {
            let a = std::f64::consts::TAU * f64::from(i) / 64.0;
            (500.0 * a.cos(), 500.0 * a.sin())
        }).collect();
        let axis = [(0.0, 0.0), (900.0, 0.0), (900.0, 300.0), (0.0, 300.0)];
        let cases: Vec<(&str, Region2, f64)> = vec![
            ("rectangle", region(&rect, &[]), 3000.0),
            ("L", region(&ell, &[]), 2500.0),
            ("64-sided", region(&many, &[]), 1200.0),
            ("hole", region(&rect, &[&[(200.0, 50.0), (800.0, 50.0), (800.0, 150.0), (200.0, 150.0)]]), 3000.0),
            ("two holes", region(&rect, &[&[(100.0, 20.0), (400.0, 20.0), (400.0, 80.0), (100.0, 80.0)], &[(600.0, 120.0), (900.0, 120.0), (900.0, 180.0), (600.0, 180.0)]]), 2000.0),
            ("point on the axis", region(&axis, &[]), 1000.0),
        ];
        let mut deltas: Vec<String> = Vec::new();
        for (name, region, height) in cases {
            let fast = swept_volume(&region, height).unwrap_or_else(|| panic!("{name}: declined"));
            let bodies = extrude(&Plane::XY, std::slice::from_ref(&region), 0.0, height).unwrap();
            let solid = measure_mass(bodies.first().unwrap()).unwrap().volume;
            let delta = (fast - solid).abs();
            deltas.push(format!("{name} fast={fast:.3} solid={solid:.3} delta={delta:.6}"));
            assert!(delta <= 1.0, "{name}: {fast} against the solid's {solid}, off by {delta}");
        }
        // A circle: one arc loop, whose area is exact (pi r^2), against the solid.
        let circle = Loop2::circle(Vec2::new(0.0, 0.0), 400.0);
        let disc = Region2 { outer: circle, holes: Vec::new() };
        let fast = swept_volume(&disc, 500.0).unwrap();
        let bodies = extrude(&Plane::XY, std::slice::from_ref(&disc), 0.0, 500.0).unwrap();
        let solid = measure_mass(bodies.first().unwrap()).unwrap().volume;
        let delta = (fast - solid).abs();
        deltas.push(format!("circle fast={fast:.3} solid={solid:.3} delta={delta:.6}"));
        assert!(delta <= 1.0, "circle: {fast} against the solid's {solid}, off by {delta}");
        // A curve the term of which is integrated is declined, so its caller keeps the solid.
        let with_curve = Loop2 {
            segs: vec![
                Seg2::Line { a: Vec2::new(0.0, 0.0), b: Vec2::new(500.0, 0.0) },
                Seg2::Cubic {
                    p0: Vec2::new(500.0, 0.0),
                    p1: Vec2::new(600.0, 300.0),
                    p2: Vec2::new(300.0, 600.0),
                    p3: Vec2::new(0.0, 0.0),
                },
            ],
        };
        let refused = Region2 { outer: with_curve, holes: Vec::new() };
        assert_eq!(swept_volume(&refused, 100.0), None, "a Bézier loop must be declined");
        println!("MEASURED SWEPT: {}", deltas.join(" | "));
    }
}
