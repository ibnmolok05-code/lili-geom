//! Profiles from 2D drawings, swept by the kernel: the CAD 2D to `Region2` bridge, then extrude
//! and revolve, with the volume each shape must have, its face count, a watertight mesh and a
//! STEP file for the hardest one.
//!
//! Every profile here is drawn the way a drawing draws it: lines, a circle, an ellipse, a
//! polyline. None of them is a `Loop2` built by hand, so the numbers cover the bridge as well as
//! the sweep.
//!
//! Units are millimetres. Run with `cargo test -p lili-geom --test profile_bridge -- --nocapture`.

use std::f64::consts::PI;

use lili_geom::{
    Body, Curve2, ExportBody, MeshTolerance, StepHeader, extrude, loop_from_polyline, measure_mass,
    region_from_loops, revolve, step_export_bodies,
};
use sketcore_record::{Plane, Vec2, Vec3};

fn open_edges(body: &Body) -> (usize, usize) {
    let mesh = body.mesh(&MeshTolerance { chord: 0.05, angle: None }).expect("meshed");
    let key = |p: &Vec3| ((p.x * 1e9).round() as i64, (p.y * 1e9).round() as i64, (p.z * 1e9).round() as i64);
    let mut edges = std::collections::HashMap::new();
    for t in &mesh.triangles {
        for i in 0..3 {
            let a = key(&mesh.positions[t[i] as usize]);
            let b = key(&mesh.positions[t[(i + 1) % 3] as usize]);
            let e = if a <= b { (a, b) } else { (b, a) };
            *edges.entry(e).or_insert(0usize) += 1;
        }
    }
    (mesh.triangles.len(), edges.values().filter(|c| **c != 2).count())
}

fn check(name: &str, body: &Body, expected_volume: f64, expected_faces: Option<usize>) {
    let v = measure_mass(body).expect("measured").volume;
    let faces = body.face_count();
    let (tris, open) = open_edges(body);
    let err = (v - expected_volume).abs() / expected_volume;
    println!("{name}: volume={v:.4} expected={expected_volume:.4} err={err:.2e} faces={faces} triangles={tris} open_edges={open}");
    assert!(err < 1e-9, "{name}: volume {v:.6} != {expected_volume:.6}");
    assert_eq!(open, 0, "{name}: the mesh has open edges");
    if let Some(n) = expected_faces {
        assert_eq!(faces, n, "{name}: face count (got {faces})");
    }
}

fn rectangle(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<Curve2> {
    loop_from_polyline(&[
        Vec2::new(x0, y0),
        Vec2::new(x1, y0),
        Vec2::new(x1, y1),
        Vec2::new(x0, y1),
    ])
    .expect("a rectangle")
}

fn circle(center: Vec2, r: f64) -> Vec<Curve2> {
    vec![Curve2::Arc { center, radius: r, start: 0.0, sweep: std::f64::consts::TAU }]
}

fn one(bodies: Vec<Body>) -> Body {
    assert_eq!(bodies.len(), 1, "one region must give one body");
    bodies.into_iter().next().expect("one body")
}

#[test]
fn a_rectangle_extruded() {
    let region = region_from_loops(&[rectangle(0.0, 0.0, 100.0, 60.0)]).expect("one region");
    let body = one(extrude(&Plane::XY, &[region], 0.0, 25.0).expect("extruded"));
    check("rectangle 100x60x25", &body, 100.0 * 60.0 * 25.0, Some(6));
}

#[test]
fn a_rectangle_with_a_round_hole_extruded() {
    // The island is drawn as a circle of its own, so the bridge has to make it a hole.
    let region = region_from_loops(&[rectangle(0.0, 0.0, 100.0, 60.0), circle(Vec2::new(50.0, 30.0), 10.0)])
        .expect("one region");
    let body = one(extrude(&Plane::XY, &[region], 0.0, 20.0).expect("extruded"));
    let expected = (100.0 * 60.0 - PI * 10.0 * 10.0) * 20.0;
    // Four outer walls, the hole's wall, two caps.
    check("plate 100x60x20 with a r10 hole", &body, expected, Some(7));

    let step = step_export_bodies(
        &[ExportBody { name: "plate-with-hole".to_string(), body: &body, color: None }],
        &StepHeader {
            file_name: "lili-geom-plate.step".to_string(),
            time_stamp: String::new(),
            author: "Lili Apps".to_string(),
            organization: "Lili Apps".to_string(),
            description: "a plate from a 2D drawing, one hole".to_string(),
        },
    )
    .expect("STEP written");
    let faces = step.matches("ADVANCED_FACE").count();
    let cyls = step.matches("CYLINDRICAL_SURFACE").count();
    println!("step: bytes={} ADVANCED_FACE={faces} CYLINDRICAL_SURFACE={cyls}", step.len());
    assert_eq!(faces, body.face_count(), "every face must be written");
    assert_eq!(cyls, 1, "the hole's wall must be written as a cylinder");
}

#[test]
fn a_circle_extruded_is_a_cylinder() {
    let region = region_from_loops(&[circle(Vec2::ZERO, 30.0)]).expect("one region");
    let body = one(extrude(&Plane::XY, &[region], 0.0, 50.0).expect("extruded"));
    // One wall, two caps: the full circle stays a single arc through the bridge.
    check("cylinder r30 h50", &body, PI * 30.0 * 30.0 * 50.0, Some(3));
}

#[test]
fn an_ellipse_extruded() {
    let ellipse = vec![Curve2::EllipseArc {
        center: Vec2::new(50.0, 50.0),
        x_axis: Vec2::new(40.0, 0.0),
        y_axis: Vec2::new(0.0, 20.0),
        start: 0.0,
        sweep: std::f64::consts::TAU,
    }];
    let region = region_from_loops(&[ellipse]).expect("one region");
    let body = one(extrude(&Plane::XY, &[region], 0.0, 30.0).expect("extruded"));
    // Four 90° conic pieces, so four walls and two caps.
    check("ellipse 40x20 x30", &body, PI * 40.0 * 20.0 * 30.0, Some(6));
}

#[test]
fn a_profile_on_another_plane() {
    let plane = Plane { origin: Vec3::new(10.0, 20.0, 100.0), x: Vec3::X, y: Vec3::Z };
    let region = region_from_loops(&[rectangle(0.0, 0.0, 40.0, 30.0)]).expect("one region");
    let body = one(extrude(&plane, &[region], 0.0, 12.0).expect("extruded"));
    check("rectangle on the XZ plane", &body, 40.0 * 30.0 * 12.0, Some(6));
}

#[test]
fn a_rectangle_revolved_into_a_ring() {
    // Drawn in the sketch plane with the revolve axis along the sketch's y axis.
    let region = region_from_loops(&[rectangle(40.0, 0.0, 50.0, 10.0)]).expect("one region");
    let body = one(
        revolve(&Plane::XY, &[region], Vec2::ZERO, Vec2::Y, std::f64::consts::TAU).expect("revolved"),
    );
    let expected = PI * (50.0 * 50.0 - 40.0 * 40.0) * 10.0;
    check("ring r40..r50 x10", &body, expected, Some(4));
}

#[test]
fn a_half_disc_revolved_into_a_sphere() {
    // The right half of a disc of radius 20, revolved about its diameter.
    let half = vec![
        Curve2::Arc { center: Vec2::ZERO, radius: 20.0, start: -PI / 2.0, sweep: PI },
        Curve2::Line { a: Vec2::new(0.0, 20.0), b: Vec2::new(0.0, -20.0) },
    ];
    let region = region_from_loops(&[half]).expect("one region");
    let body = one(
        revolve(&Plane::XY, &[region], Vec2::ZERO, Vec2::Y, std::f64::consts::TAU).expect("revolved"),
    );
    check("sphere r20 from a half disc", &body, 4.0 / 3.0 * PI * 20.0f64.powi(3), Some(1));
}

/// Eight-point Gauss-Legendre nodes and weights on [0, 1]: exact for the degree-5 integrand
/// of a cubic Bezier's `x dy - y dx`, so the area of a Bezier loop comes out to rounding.
const GAUSS_X: [f64; 8] = [
    0.019_855_071_751_231_9,
    0.101_666_761_293_186_6,
    0.237_233_795_041_835_5,
    0.408_282_678_752_175_1,
    0.591_717_321_247_824_8,
    0.762_766_204_958_164_5,
    0.898_333_238_706_813_4,
    0.980_144_928_248_768_2,
];
const GAUSS_W: [f64; 8] = [
    0.050_614_268_145_188_1,
    0.111_190_517_226_687_2,
    0.156_853_322_938_943_6,
    0.181_341_891_689_181_0,
    0.181_341_891_689_181_0,
    0.156_853_322_938_943_6,
    0.111_190_517_226_687_2,
    0.050_614_268_145_188_1,
];

fn bez(p: [Vec2; 4], t: f64) -> Vec2 {
    let v = 1.0 - t;
    p[0] * (v * v * v) + p[1] * (3.0 * v * v * t) + p[2] * (3.0 * v * t * t) + p[3] * (t * t * t)
}

fn bez_d(p: [Vec2; 4], t: f64) -> Vec2 {
    let v = 1.0 - t;
    (p[1] - p[0]) * (3.0 * v * v) + (p[2] - p[1]) * (6.0 * v * t) + (p[3] - p[2]) * (3.0 * t * t)
}

/// The area enclosed by a closed loop of cubic Beziers (Green's theorem, exact by quadrature).
fn bezier_loop_area(segs: &[[Vec2; 4]]) -> f64 {
    let mut a = 0.0;
    for s in segs {
        for (x, w) in GAUSS_X.iter().zip(GAUSS_W.iter()) {
            let p = bez(*s, *x);
            let d = bez_d(*s, *x);
            a += 0.5 * w * (p.x * d.y - p.y * d.x);
        }
    }
    a
}

/// A circle of radius `r` at the origin as four cubic Beziers, the standard construction.
fn circle_of_cubics(r: f64) -> Vec<[Vec2; 4]> {
    let k = 4.0 / 3.0 * (PI / 8.0).tan();
    (0..4)
        .map(|q| {
            let a = q as f64 * PI / 2.0;
            let (ca, sa) = (a.cos(), a.sin());
            let rot = |x: f64, y: f64| Vec2::new(x * ca - y * sa, x * sa + y * ca);
            [
                rot(r, 0.0),
                rot(r, r * k),
                rot(r * k, r),
                rot(0.0, r),
            ]
        })
        .collect()
}

#[test]
fn a_circle_drawn_as_four_cubics_extruded() {
    // The bridge already carries cubic Beziers, which is what any NURBS to Bezier converter
    // produces. This is the measurement that the door is open: the sweep is exact against the
    // area the Bezier loop actually encloses, and the loop is the standard four-cubic circle,
    // which is itself 2.8e-4 larger in area than a true circle. That 2.8e-4 is the drawing's
    // error, not the kernel's, so it is measured and printed, not asserted away.
    let r = 20.0;
    let h = 30.0;
    let cubics = circle_of_cubics(r);
    let loop_curves: Vec<Curve2> = cubics
        .iter()
        .map(|p| Curve2::Cubic { p0: p[0], p1: p[1], p2: p[2], p3: p[3] })
        .collect();
    let region = region_from_loops(&[loop_curves]).expect("one region");
    let body = one(extrude(&Plane::XY, &[region], 0.0, h).expect("extruded"));

    let enclosed = bezier_loop_area(&cubics);
    let exact = enclosed * h;
    let v = measure_mass(&body).expect("measured").volume;
    let err = (v - exact).abs() / exact;
    let (tris, open) = open_edges(&body);
    let round = PI * r * r * h;
    println!(
        "four-cubic circle r{r} x{h}: volume={v:.6} bezier_loop_area*h={exact:.6} err={err:.2e} \
         vs pi*r^2*h={round:.6} rel={:+.3e} faces={} triangles={tris} open_edges={open}",
        (v - round) / round,
        body.face_count()
    );
    assert_eq!(open, 0, "the mesh has open edges");
    assert!(err < 1e-9, "the cubic sweep must be exact against the loop's own area: {err:.2e}");
    let dev = (v - round).abs() / round;
    assert!(dev < 5e-4, "a four-cubic circle must stay within 5e-4 of pi*r^2*h: {dev:.2e}");
}

#[test]
fn a_drawing_that_cannot_be_a_region_is_refused() {
    let mut open = rectangle(0.0, 0.0, 10.0, 10.0);
    open.pop();
    let err = region_from_loops(&[open]).expect_err("an open drawing must be refused");
    println!("open drawing: {err}");
    assert!(format!("{err}").contains("open"), "{err}");
}
