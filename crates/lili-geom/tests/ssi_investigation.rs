//! How much volume a curved-curved cut loses, and whether the loss scales.
//!
//! The drilled sphere in `boolean_robustness` comes out 0.36% under the analytic volume while
//! everything else is exact to 1e-12. This measures the same kind of cut at several sizes to
//! say whether the error is a fixed geometric tolerance or something proportional.
//!
//! These are measurements, not gates: they print and assert only what must always hold (a
//! watertight mesh and a positive volume). The conclusions live in docs/boolean-robustness.md.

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
        "{name}: volume={v:.4} analytic={analytic:.4} rel_err={err:+.3e} abs_err={:+.4} faces={} open_edges={open}",
        v - analytic,
        body.face_count()
    );
    assert!(v > 0.0, "{name}: volume must be positive");
    assert_eq!(open, 0, "{name}: the mesh has open edges");
}

fn drilled_sphere(r: f64) -> (Body, f64) {
    let big = 50.0;
    let ball = sphere(Vec3::new(50.0, 50.0, 50.0), big).expect("sphere");
    let tool = cylinder(Vec3::new(50.0, 50.0, -10.0), Vec3::Z, r, 120.0).expect("cylinder");
    let chord = 2.0 * (big * big - r * r).sqrt();
    let analytic = 4.0 / 3.0 * PI * big * big * big - PI * r * r * chord;
    (cut(&ball, &tool), analytic)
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

#[test]
fn a_cylinder_cut_off_centre() {
    let big = 50.0;
    let r = 15.0;
    let offset = 20.0;
    let ball = sphere(Vec3::new(50.0, 50.0, 50.0), big).expect("sphere");
    let tool = cylinder(Vec3::new(50.0 + offset, 50.0, -10.0), Vec3::Z, r, 120.0).expect("cylinder");
    let chord = 2.0 * (big * big - offset * offset - r * r).sqrt();
    let analytic = 4.0 / 3.0 * PI * big * big * big - PI * r * r * chord;
    report("off_centre_hole", &cut(&ball, &tool), analytic);
}
