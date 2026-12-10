//! The family's first kernel milestone, end to end:
//!
//! 1. a cube as a real B-rep solid (not a mesh),
//! 2. a cylinder subtracted from it (boolean difference),
//! 3. the result tessellated to triangles,
//! 4. the result exported as STEP,
//! 5. checks: face count after the cut, volume short by the cylinder, mesh watertight.
//!
//! Units are millimetres. Run with `cargo test -p lili-geom --test milestone -- --nocapture`.

use lili_geom::{
    BoolOp, ExportBody, MeshTolerance, StepHeader, boolean, box_solid, cylinder, measure_mass,
    step_export_bodies,
};
use sketcore_record::Vec3;

/// Cube edge (mm).
const S: f64 = 100.0;
/// Hole radius (mm).
const R: f64 = 25.0;
/// Cylinder length (mm): longer than the cube, so the hole goes right through.
const H: f64 = 120.0;

fn cube() -> lili_geom::Body {
    box_solid(Vec3::ZERO, Vec3::new(S, S, S)).expect("cube built")
}

fn cylinder_through_the_middle() -> lili_geom::Body {
    // Starts 10 mm under the cube so both ends of the hole are open.
    cylinder(Vec3::new(S / 2.0, S / 2.0, -10.0), Vec3::Z, R, H).expect("cylinder built")
}

fn cut() -> lili_geom::Body {
    let c = cube();
    let tool = cylinder_through_the_middle();
    boolean(&c, &tool, BoolOp::Cut)
        .expect("boolean ran")
        .expect("the cut is not empty")
}

#[test]
fn cube_is_a_brep_solid() {
    let body = cube();
    assert_eq!(body.face_count(), 6, "a box has six faces");
    assert!(!body.is_mesh(), "the cube must be a B-rep body, not a mesh");
    println!("cube: faces={} mesh={}", body.face_count(), body.is_mesh());
}

#[test]
fn cut_face_count() {
    let body = cut();
    let n = body.face_count();
    // Six planar walls, each now carrying a circular hole, plus the cylindrical wall of the
    // hole (split in two where the cylinder's own seam runs, so 7 or 8 in practice).
    println!("cut: faces={n}");
    assert!(n >= 7, "the cut must add the hole's wall to the six faces, got {n}");
    assert!(n <= 8, "no face may be duplicated by the cut, got {n}");
}

#[test]
fn volume_drops_by_the_cylinder() {
    let before = measure_mass(&cube()).expect("cube measured").volume;
    let after = measure_mass(&cut()).expect("cut measured").volume;
    let expected = std::f64::consts::PI * R * R * S;
    let lost = before - after;
    println!("volume: before={before:.3} after={after:.3} lost={lost:.3} expected={expected:.3}");
    assert!((lost - expected).abs() / expected < 1e-3, "lost {lost:.3} mm3, expected {expected:.3}");
}

#[test]
fn mesh_is_watertight() {
    let body = cut();
    let mesh = body.mesh(&MeshTolerance { chord: 0.05, angle: None }).expect("meshed");
    let tris = &mesh.triangles;
    assert!(!tris.is_empty(), "the mesh has triangles");

    let key = |p: &Vec3| {
        (
            (p.x * 1e9).round() as i64,
            (p.y * 1e9).round() as i64,
            (p.z * 1e9).round() as i64,
        )
    };
    let mut edges = std::collections::HashMap::new();
    for t in tris {
        for i in 0..3 {
            let a = key(&mesh.positions[t[i] as usize]);
            let b = key(&mesh.positions[t[(i + 1) % 3] as usize]);
            let e = if a <= b { (a, b) } else { (b, a) };
            *edges.entry(e).or_insert(0usize) += 1;
        }
    }
    let open = edges.values().filter(|c| **c != 2).count();
    println!("mesh: triangles={} edges={} not-shared-by-two={open}", tris.len(), edges.len());
    assert_eq!(open, 0, "every edge must be shared by exactly two triangles");
}

/// The display mesh as a binary STL, beside the STEP: the two files a program would hand over
/// for a cube with a hole through it.
#[test]
fn mesh_export_stl() {
    let body = cut();
    let mesh = body.mesh(&MeshTolerance { chord: 0.05, angle: None }).expect("meshed");
    let tris = &mesh.triangles;
    let mut out = Vec::with_capacity(84 + tris.len() * 50);
    out.extend_from_slice(&[0u8; 80]);
    out.extend_from_slice(&(tris.len() as u32).to_le_bytes());
    for t in tris {
        let (a, b, c) = (&mesh.positions[t[0] as usize], &mesh.positions[t[1] as usize], &mesh.positions[t[2] as usize]);
        let (ux, uy, uz) = (b.x - a.x, b.y - a.y, b.z - a.z);
        let (vx, vy, vz) = (c.x - a.x, c.y - a.y, c.z - a.z);
        let (mut nx, mut ny, mut nz) = (uy * vz - uz * vy, uz * vx - ux * vz, ux * vy - uy * vx);
        let len = (nx * nx + ny * ny + nz * nz).sqrt();
        if len > 0.0 {
            nx /= len;
            ny /= len;
            nz /= len;
        }
        for (x, y, z) in [(nx, ny, nz), (a.x, a.y, a.z), (b.x, b.y, b.z), (c.x, c.y, c.z)] {
            for v in [x, y, z] {
                out.extend_from_slice(&(v as f32).to_le_bytes());
            }
        }
        out.extend_from_slice(&0u16.to_le_bytes());
    }
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../lili-geom-milestone.stl");
    std::fs::write(&path, &out).expect("write the STL file");
    println!("stl: triangles={} bytes={} written to {}", tris.len(), out.len(), path.display());
}

#[test]
fn step_export() {
    let body = cut();
    let step = step_export_bodies(
        &[ExportBody { name: "cube-minus-cylinder".to_string(), body: &body, color: None }],
        &StepHeader {
            file_name: "lili-geom-milestone.step".to_string(),
            time_stamp: String::new(),
            author: "Lili Apps".to_string(),
            organization: "Lili Apps".to_string(),
            description: "Lili geometry kernel milestone".to_string(),
        },
    )
    .expect("STEP written");

    let faces = step.matches("ADVANCED_FACE").count();
    let cylinders = step.matches("CYLINDRICAL_SURFACE").count();
    println!("step: bytes={} ADVANCED_FACE={faces} CYLINDRICAL_SURFACE={cylinders}", step.len());
    assert!(step.starts_with("ISO-10303-21;"), "a Part 21 file");
    assert!(faces >= body.face_count(), "every B-rep face must be written, got {faces}");
    assert!(cylinders >= 1, "the hole's cylindrical surface must be written");
    // Written at the repository root, where CI uploads it as an artifact (cargo runs the
    // test with the crate directory as the working directory).
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../lili-geom-milestone.step");
    std::fs::write(&out, &step).expect("write the STEP file");
    println!("step written to {}", out.display());
}
