//! What a building-scale model costs to tessellate.
//!
//! lili-bim's own notes put a ten-storey tower at 9,300,000 triangles. This measures the two
//! numbers that decide whether the kernel's tessellation can be the display path at that scale:
//! how many triangles a typical element comes out at for a display tolerance, and what a batch of
//! them costs in time and memory when they are all kept.
//!
//! A measurement, not a gate: it asserts only what must always hold (a mesh with triangles, and a
//! batch that costs the same per element as one), and prints the rest.
//!
//! `cargo test -p lili-geom --test bim_scale -- --nocapture`

use std::time::Instant;

use lili_geom::{Body, MeshTolerance, box_solid, cylinder, transform};
use sketcore_record::Vec3;

/// Resident memory of this process in bytes, from `/proc/self/statm` (pages times 4 KiB).
fn rss_bytes() -> u64 {
    std::fs::read_to_string("/proc/self/statm")
        .ok()
        .and_then(|s| s.split_whitespace().nth(1).and_then(|v| v.parse::<u64>().ok()))
        .map(|pages| pages * 4096)
        .unwrap_or(0)
}

/// A rectangular column, the commonest element in a building: 400 mm square, 3 m tall.
fn rectangular_column() -> Body {
    box_solid(Vec3::new(0.0, 0.0, 0.0), Vec3::new(400.0, 400.0, 3000.0)).expect("rectangular column")
}

/// A round column of the same height, where the chord tolerance is what decides the triangle count.
fn round_column() -> Body {
    cylinder(Vec3::new(0.0, 0.0, 0.0), Vec3::Z, 200.0, 3000.0).expect("round column")
}

fn mesh_bytes(positions: usize, triangles: usize) -> usize {
    positions * 24 + triangles * 12
}

#[test]
fn one_element_at_a_display_tolerance() {
    for (name, body) in [("rectangular column 400x400x3000", rectangular_column()), ("round column r200 h3000", round_column())] {
        for chord in [0.5, 0.1] {
            let tolerance = MeshTolerance { chord, angle: None };
            let start = Instant::now();
            let mesh = body.mesh(&tolerance).expect("meshed");
            let ms = start.elapsed().as_secs_f64() * 1e3;
            let (positions, triangles) = (mesh.positions.len(), mesh.triangles.len());
            println!(
                "{name} chord={chord}: triangles={triangles} positions={positions} mesh_ms={ms:.2} mesh_bytes={}",
                mesh_bytes(positions, triangles)
            );
            assert!(triangles > 0, "{name} at chord {chord} has no triangles");
        }
    }
}

/// 200 rectangular columns placed, meshed and all kept: what a display path holds for that many
/// elements, and the time it takes. The triangle count is linear in the number of elements, so the
/// count a whole building reaches follows from the single element above.
#[test]
fn a_batch_of_columns_kept() {
    const N: usize = 200;
    let one = rectangular_column();
    let tolerance = MeshTolerance { chord: 0.5, angle: None };
    let before = rss_bytes();
    let start = Instant::now();
    let mut kept = Vec::with_capacity(N);
    for i in 0..N {
        let at = Vec3::new((i % 20) as f64 * 6000.0, ((i / 20) % 10) as f64 * 6000.0, 0.0);
        let placed = transform(&one, at, Vec3::ZERO, Vec3::Z, 0.0).expect("placed");
        kept.push(placed.mesh(&tolerance).expect("meshed"));
    }
    let ms = start.elapsed().as_secs_f64() * 1e3;
    let after = rss_bytes();
    let triangles: usize = kept.iter().map(|m| m.triangles.len()).sum();
    let bytes: usize = kept.iter().map(|m| mesh_bytes(m.positions.len(), m.triangles.len())).sum();
    println!(
        "{N} columns: triangles={triangles} mesh_bytes={bytes} total_ms={ms:.1} per_column_ms={:.2} rss_delta_mb={:.1}",
        ms / N as f64,
        (after.saturating_sub(before)) as f64 / 1e6
    );
    assert_eq!(triangles, N * kept[0].triangles.len(), "a batch must cost the same per element as one");
    assert!(bytes > 0);
}
