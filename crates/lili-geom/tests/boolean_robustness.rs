//! Boolean robustness on shapes a real modelling session produces: more than one hole, a
//! hole on an edge, a cut flush with a face, a cut that touches nothing, a curved tool, a
//! curved target, and the same cuts in a different order.
//!
//! Every case asserts the volume the kernel must integrate (exact surfaces, not triangles)
//! and, where the topology is unambiguous, the face count; every result is tessellated and
//! checked watertight, and the hardest one is exported to STEP.
//!
//! Run with `cargo test -p lili-geom --test boolean_robustness -- --nocapture`.

use std::f64::consts::PI;
use lili_geom::{
    Body, BoolOp, ExportBody, MeshTolerance, StepHeader, boolean, box_solid, cylinder,
    measure_mass, sphere, step_export_bodies,
};
use sketcore_record::Vec3;

const S: f64 = 100.0;

fn cube() -> Body {
    box_solid(Vec3::ZERO, Vec3::new(S, S, S)).expect("cube")
}

/// A vertical cylinder long enough to pass through the cube.
fn through(x: f64, y: f64, r: f64) -> Body {
    cylinder(Vec3::new(x, y, -10.0), Vec3::Z, r, S + 20.0).expect("cylinder")
}

fn cut(a: &Body, b: &Body) -> Body {
    boolean(a, b, BoolOp::Cut).expect("boolean ran").expect("not empty")
}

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

/// Volume within 1e-9 relative (the kernel integrates exact surfaces), faces exactly when
/// the case fixes them, and a watertight mesh.
fn check(name: &str, body: &Body, expected_volume: f64, expected_faces: Option<usize>) {
    let v = measure_mass(body).expect("measured").volume;
    let faces = body.face_count();
    let (tris, open) = open_edges(body);
    let err = (v - expected_volume).abs() / expected_volume;
    println!("{name}: volume={v:.3} expected={expected_volume:.3} err={err:.2e} faces={faces} triangles={tris} open_edges={open}");
    assert!(err < 1e-9, "{name}: volume {v:.6} != {expected_volume:.6}");
    assert_eq!(open, 0, "{name}: the mesh has open edges");
    if let Some(n) = expected_faces {
        assert_eq!(faces, n, "{name}: face count");
    }
}

#[test]
fn two_holes_in_one_face() {
    let r = 15.0;
    let body = cut(&cut(&cube(), &through(25.0, 50.0, r)), &through(75.0, 50.0, r));
    // 6 walls + 2 cylindrical walls.
    check("two_holes", &body, S * S * S - 2.0 * PI * r * r * S, Some(8));
}

#[test]
fn hole_on_a_vertical_edge() {
    let r = 25.0;
    let body = cut(&cube(), &through(0.0, 0.0, r));
    // A quarter of the cylinder is inside the cube. Eight faces: the two walls that met at
    // the corner keep their faces (now notched), the other four are untouched, and the
    // quarter cylinder adds its own wall.
    check("hole_on_edge", &body, S * S * S - PI * r * r * S / 4.0, Some(8));
}

#[test]
fn cut_flush_with_a_face() {
    let half = box_solid(Vec3::new(50.0, 0.0, 0.0), Vec3::new(150.0, 100.0, 100.0)).expect("half");
    let body = cut(&cube(), &half);
    // A 50 x 100 x 100 box: six faces, and the cut plane becomes one of them.
    check("cut_flush", &body, 50.0 * 100.0 * 100.0, Some(6));
}

#[test]
fn cut_that_touches_nothing() {
    let body = boolean(&cube(), &through(300.0, 300.0, 10.0), BoolOp::Cut)
        .expect("boolean ran")
        .expect("a cut that removes nothing still returns the body");
    check("cut_disjoint", &body, S * S * S, Some(6));
}

#[test]
fn curved_tool_in_a_flat_body() {
    let r = 30.0;
    let ball = sphere(Vec3::new(50.0, 50.0, 50.0), r).expect("sphere");
    let body = cut(&cube(), &ball);
    check("cube_minus_sphere", &body, S * S * S - 4.0 / 3.0 * PI * r * r * r, Some(7));
}

#[test]
fn a_sphere_alone_measures_exactly() {
    let r = 50.0;
    let ball = sphere(Vec3::new(50.0, 50.0, 50.0), r).expect("sphere");
    check("sphere_alone", &ball, 4.0 / 3.0 * PI * r * r * r, Some(1));
}

#[test]
fn curved_tool_in_a_curved_body() {
    let big = 50.0;
    let r = 15.0;
    let ball = sphere(Vec3::new(50.0, 50.0, 50.0), big).expect("sphere");
    let body = cut(&ball, &through(50.0, 50.0, r));

    // What a drill removes is the part of the ball inside the cylinder, not a straight
    // cylinder of height 2*sqrt(R^2 - r^2): integrating 2*sqrt(R^2 - rho^2) over the disc gives
    // (4/3)*PI*(R^3 - (R^2 - r^2)^1.5). The earlier chord formula was too small, which is what
    // made this case look 0.36% off; see docs/boolean-robustness.md.
    let removed = 4.0 / 3.0 * PI * (big.powi(3) - (big * big - r * r).powf(1.5));
    let expected = 4.0 / 3.0 * PI * big * big * big - removed;
    let v = measure_mass(&body).expect("measured").volume;
    let (tris, open) = open_edges(&body);
    let err = (v - expected).abs() / expected;
    println!(
        "drilled_sphere: volume={v:.3} analytic={expected:.3} err={err:.2e} faces={} triangles={tris} open_edges={open}",
        body.face_count()
    );
    assert_eq!(open, 0, "the mesh has open edges");

    // Curved tool through a curved body, measured against the right reference: it matches like
    // every other case. Pinned so a change shows up.
    assert!(err < 1e-9, "drilled sphere is {:.2e} off the analytic volume", err);
    assert!((v - 454528.072).abs() < 1e-2, "drilled sphere volume moved: {v:.3}");
}

#[test]
fn the_order_of_the_cuts_does_not_matter() {
    let (a, b) = (through(25.0, 50.0, 15.0), through(75.0, 50.0, 15.0));
    let first = cut(&cut(&cube(), &a), &b);
    let second = cut(&cut(&cube(), &b), &a);
    let (v1, v2) = (
        measure_mass(&first).expect("measured").volume,
        measure_mass(&second).expect("measured").volume,
    );
    println!("order: a-then-b={v1:.3} b-then-a={v2:.3} faces={}/{}", first.face_count(), second.face_count());
    assert!((v1 - v2).abs() / v1 < 1e-12, "the two orders must give the same volume");
    assert_eq!(first.face_count(), second.face_count(), "and the same face count");
}

#[test]
fn the_hardest_result_survives_step() {
    let body = cut(&cut(&cube(), &through(25.0, 50.0, 15.0)), &through(75.0, 50.0, 15.0));
    let step = step_export_bodies(
        &[ExportBody { name: "two-holes".to_string(), body: &body, color: None }],
        &StepHeader {
            file_name: "lili-geom-two-holes.step".to_string(),
            time_stamp: String::new(),
            author: "Lili Apps".to_string(),
            organization: "Lili Apps".to_string(),
            description: "two holes, boolean robustness".to_string(),
        },
    )
    .expect("STEP written");
    let faces = step.matches("ADVANCED_FACE").count();
    let cyls = step.matches("CYLINDRICAL_SURFACE").count();
    println!("step: bytes={} ADVANCED_FACE={faces} CYLINDRICAL_SURFACE={cyls}", step.len());
    assert!(faces >= body.face_count(), "every face must be written");
    assert!(cyls >= 2, "both hole walls must be written");
}

#[test]
fn a_cut_far_from_the_origin() {
    // 100 m and 1 km out: the engine's absolute tolerances are no longer small beside the
    // coordinates, so the kernel runs the boolean in the operands' own frame. A cylinder is the
    // tool here because a sphere cannot even be read back at this distance (the next test).
    for off in [100_000.0, 1_000_000.0] {
        let block = box_solid(
            Vec3::new(off - 5.0, off - 5.0, off - 5.0),
            Vec3::new(off + 5.0, off + 5.0, off + 5.0),
        )
        .expect("box");
        let bore = cylinder(Vec3::new(off, off, off - 10.0), Vec3::Z, 2.0, 20.0).expect("cylinder");
        let expected = 1000.0 - PI * 2.0 * 2.0 * 10.0;
        check(&format!("cut_at_{off:.0}"), &cut(&block, &bore), expected, None);
    }
}

/// A sphere 100 m from the origin is refused by the engine before any boolean starts: reading it
/// back gives a NURBS form that is not its analytic surface. Recorded as it stands, so a fix
/// shows up here as a change, and the local frame above cannot help a body that cannot be read.
#[test]
fn a_sphere_far_from_the_origin_is_refused_by_the_engine() {
    let off = 100_000.0;
    let ball = sphere(Vec3::new(off, off, off + 2.5), 2.5).expect("sphere built");
    let block = box_solid(
        Vec3::new(off - 2.5, off - 2.5, off - 2.5),
        Vec3::new(off + 2.5, off + 2.5, off + 2.5),
    )
    .expect("box");
    let err = boolean(&block, &ball, BoolOp::Cut).expect_err("the engine cannot read the sphere here");
    let text = err.to_string();
    println!("sphere at {off:.0}: {text}");
    assert!(text.contains("NURBS form that is not its analytic surface"), "{text}");
}
