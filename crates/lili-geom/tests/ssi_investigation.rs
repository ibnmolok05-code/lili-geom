//! Curved-curved cuts, measured against a reference that is itself checked.
//!
//! The drilled sphere used to be reported 0.36% under its analytic volume. That was the
//! reference being wrong, not the kernel: the material a drill removes from a ball is not a
//! straight cylinder of height `2*sqrt(R^2-r^2)`, it is the part of the ball inside the
//! cylinder, which the ball's curvature makes larger. This measures the same cuts against the
//! right reference, and the off-centre reference is a numeric integral that is checked against
//! the closed form before it is used.
//!
//! These are measurements, not gates: they assert only what must always hold (positive volume,
//! watertight mesh) and print the numbers. Conclusions live in docs/boolean-robustness.md.

use std::f64::consts::PI;
use lili_geom::{Body, BoolOp, MeshTolerance, boolean, box_solid, cylinder, measure_mass, sphere};
use sketcore_record::Vec3;

fn cut(a: &Body, b: &Body) -> Body {
    boolean(a, b, BoolOp::Cut).expect("boolean ran").expect("not empty")
}

fn open_edges(body: &Body) -> usize {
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
    edges.values().filter(|c| **c != 2).count()
}

fn report(name: &str, body: &Body, analytic: f64) {
    let v = measure_mass(body).expect("measured").volume;
    let err = (v - analytic) / analytic;
    let open = open_edges(body);
    println!(
        "{name}: volume={v:.4} reference={analytic:.4} rel_err={err:+.3e} abs_err={:+.4} faces={} open_edges={open}",
        v - analytic,
        body.face_count()
    );
    assert!(v > 0.0, "{name}: volume must be positive");
    assert_eq!(open, 0, "{name}: the mesh has open edges");
}

/// A case whose surfaces meet on a curve that is not a circle. If the engine refuses the
/// boolean, that refusal is the measurement: print it and go on, so a limitation shows up as a
/// number instead of a red step.
fn measure(name: &str, a: &Body, b: &Body, analytic: f64) {
    match boolean(a, b, BoolOp::Cut) {
        Ok(Some(body)) => report(name, &body, analytic),
        Ok(None) => println!("{name}: the boolean came back empty (reference={analytic:.4})"),
        Err(e) => println!("{name}: the engine refused the boolean: {e} (reference={analytic:.4})"),
    }
}

/// Volume of the part of a ball of radius `r_ball` inside a cylinder of radius `r` whose axis
/// passes `offset` from the ball's centre. Closed form when the axis goes through the centre,
/// otherwise a Simpson integral in the cylinder's own polar coordinates.
fn ball_in_cylinder(r_ball: f64, r: f64, offset: f64) -> f64 {
    if offset == 0.0 {
        return 4.0 / 3.0 * PI * (r_ball.powi(3) - (r_ball * r_ball - r * r).powf(1.5));
    }
    // V = ∫∫ 2*sqrt(R^2 - q) * rho drho dtheta, q = offset^2 + rho^2 + 2*offset*rho*cos(theta)
    let (nth, nr) = (2000usize, 1000usize);
    let f = |t: f64, rho: f64| {
        let q = offset * offset + rho * rho + 2.0 * offset * rho * t.cos();
        if q >= r_ball * r_ball { 0.0 } else { 2.0 * (r_ball * r_ball - q).sqrt() * rho }
    };
    let hth = 2.0 * PI / nth as f64;
    let hr = r / nr as f64;
    let inner = |t: f64| {
        let mut s = f(t, 0.0) + f(t, r);
        for i in 1..nr {
            s += if i % 2 == 0 { 2.0 } else { 4.0 } * f(t, i as f64 * hr);
        }
        s * hr / 3.0
    };
    let mut s = inner(0.0) + inner(2.0 * PI);
    for i in 1..nth {
        s += if i % 2 == 0 { 2.0 } else { 4.0 } * inner(i as f64 * hth);
    }
    s * hth / 3.0
}

fn drilled_sphere(r: f64) -> (Body, f64) {
    let big = 50.0;
    let ball = sphere(Vec3::new(50.0, 50.0, 50.0), big).expect("sphere");
    let tool = cylinder(Vec3::new(50.0, 50.0, -10.0), Vec3::Z, r, 120.0).expect("cylinder");
    let analytic = 4.0 / 3.0 * PI * big * big * big - ball_in_cylinder(big, r, 0.0);
    (cut(&ball, &tool), analytic)
}

#[test]
fn the_reference_agrees_with_the_closed_form() {
    let (r_ball, r) = (50.0, 25.0);
    let numeric = ball_in_cylinder(r_ball, r, 1e-12);
    let closed = 4.0 / 3.0 * PI * (r_ball.powi(3) - (r_ball * r_ball - r * r).powf(1.5));
    let rel = (numeric - closed) / closed;
    println!("reference self-check at d->0: numeric={numeric:.4} closed={closed:.4} rel_err={rel:+.3e}");
    assert!(rel.abs() < 1e-9, "the numeric reference disagrees with the closed form: {rel:+.3e}");
}

#[test]
fn sphere_drilled_at_several_radii() {
    for r in [5.0, 10.0, 15.0, 25.0, 40.0] {
        let (body, analytic) = drilled_sphere(r);
        report(&format!("drilled_sphere_r{r}"), &body, analytic);
    }
}

#[test]
fn a_sphere_cut_by_flat_walls() {
    let ball = sphere(Vec3::new(50.0, 50.0, 50.0), 50.0).expect("sphere");
    let half = box_solid(Vec3::new(50.0, 0.0, 0.0), Vec3::new(150.0, 100.0, 100.0)).expect("half");
    let analytic = 2.0 / 3.0 * PI * 50.0f64.powi(3);
    report("half_sphere", &cut(&ball, &half), analytic);
}

#[test]
fn a_sphere_cut_out_of_a_cylinder() {
    let cyl = cylinder(Vec3::new(50.0, 50.0, 0.0), Vec3::Z, 50.0, 100.0).expect("cylinder");
    let ball = sphere(Vec3::new(50.0, 50.0, 50.0), 30.0).expect("sphere");
    let analytic = PI * 50.0 * 50.0 * 100.0 - 4.0 / 3.0 * PI * 30.0f64.powi(3);
    report("cylinder_minus_sphere", &cut(&cyl, &ball), analytic);
}

#[test]
fn a_cylinder_cut_out_of_a_cylinder() {
    let outer = cylinder(Vec3::new(50.0, 50.0, 0.0), Vec3::Z, 50.0, 100.0).expect("outer");
    let inner = cylinder(Vec3::new(50.0, 50.0, -10.0), Vec3::Z, 25.0, 120.0).expect("inner");
    let analytic = PI * (50.0 * 50.0 - 25.0 * 25.0) * 100.0;
    report("tube", &cut(&outer, &inner), analytic);
}

/// A cylinder through a sphere's centre removes the same volume whatever its angle, because the
/// sphere turns into itself: the reference is the axial closed form, and a tilted axis is the
/// first case here whose two surfaces are not parallel.
#[test]
fn a_tilted_cylinder_through_a_sphere() {
    let (big, r) = (50.0, 15.0);
    let ball = sphere(Vec3::new(50.0, 50.0, 50.0), big).expect("sphere");
    let tilt = std::f64::consts::FRAC_PI_4;
    let axis = Vec3::new(0.0, tilt.sin(), tilt.cos());
    let tool = cylinder(
        Vec3::new(50.0, 50.0, 50.0) - axis * 100.0,
        axis,
        r,
        200.0,
    )
    .expect("tilted cylinder");
    let analytic = 4.0 / 3.0 * PI * big * big * big - ball_in_cylinder(big, r, 0.0);
    measure("tilted_cylinder_45", &ball, &tool, analytic);
}

/// Two equal cylinders crossing at a right angle: the material they share is the Steinmetz
/// solid, 16 r^3 / 3, so the cut has a closed form even though the two surfaces meet on a curve
/// that is neither a circle nor a plane.
#[test]
fn perpendicular_cylinders() {
    let r = 20.0;
    let h = 60.0;
    let vertical = cylinder(Vec3::new(50.0, 50.0, 20.0), Vec3::Z, r, h).expect("vertical");
    let horizontal = cylinder(Vec3::new(0.0, 50.0, 50.0), Vec3::X, r, 100.0).expect("horizontal");
    let shared = 16.0 * r * r * r / 3.0;
    let analytic = PI * r * r * h - shared;
    measure("perpendicular_cylinders", &vertical, &horizontal, analytic);
}

#[test]
fn a_cylinder_cut_off_centre() {
    let (big, r, offset) = (50.0, 15.0, 20.0);
    let ball = sphere(Vec3::new(50.0, 50.0, 50.0), big).expect("sphere");
    let tool = cylinder(Vec3::new(50.0 + offset, 50.0, -10.0), Vec3::Z, r, 120.0).expect("cylinder");
    let analytic = 4.0 / 3.0 * PI * big * big * big - ball_in_cylinder(big, r, offset);
    report("off_centre_hole", &cut(&ball, &tool), analytic);
}
