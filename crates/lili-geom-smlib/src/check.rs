//! SMLib's own validity check: `SmBrep::ValidatePointers`, then `AssertValid` over the whole
//! topology graph. Tests run it on every SMLib result and every import.

use crate::{Brep, Result, core};

/// How many of SMLib's tests to run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckLevel {
    /// The fewest: topology and pointers, no geometry.
    Basic = 0,
    /// Adds the geometry checks (gaps between vertices, edges and faces against tolerances).
    Geometry = 1,
    /// Every test, the slow ones too.
    All = 2,
}

/// What SMLib's check found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckReport {
    /// Failed tests; 0 means SMLib finds the body valid.
    pub failures: usize,
    /// One line per failed test, such as
    /// `SmBrep::Test #82 Tolerance: Vertex tolerance relative to brep tolerance (offset=2, tolerance=0.01) [owner SmVertex]`.
    pub text: String,
}

impl CheckReport {
    pub fn is_valid(&self) -> bool {
        self.failures == 0
    }

    /// The number of each failed test, line by line (`SmBrep::Test #82 …` is 82); a line without
    /// one is left out.
    pub fn failed_tests(&self) -> Vec<u32> {
        self.text
            .lines()
            .filter_map(|l| {
                let rest = l.split_once("Test #")?.1;
                let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
                digits.parse().ok()
            })
            .collect()
    }
}

impl std::fmt::Display for CheckReport {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.is_valid() { f.write_str("valid") } else { write!(f, "{} failed tests:\n{}", self.failures, self.text) }
    }
}

impl Brep {
    /// Runs SMLib's validity check at `level`. A body that fails it is still `Ok`, with the
    /// failures in the report; `Err` means the check could not run.
    pub fn check(&self, level: CheckLevel) -> Result<CheckReport> {
        core::check(self.core(), level)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_box_is_valid_at_every_level() {
        let b = Brep::make_box([1.0, 2.0, 3.0], [10.0, 20.0, 30.0]).unwrap();
        for level in [CheckLevel::Basic, CheckLevel::Geometry, CheckLevel::All] {
            let r = b.check(level).unwrap();
            assert!(r.is_valid(), "{level:?}: {r}");
            assert_eq!(r.text, "");
        }
    }

    #[test]
    fn every_primitive_is_valid_at_every_level() {
        let o = [1.0, 2.0, 3.0];
        let bodies = [
            ("cylinder", Brep::make_cylinder(o, 15.0, 50.0).unwrap()),
            ("sphere", Brep::make_sphere(o, 12.0).unwrap()),
            ("frustum", Brep::make_cone(o, 10.0, 4.0, 20.0).unwrap()),
            ("cone", Brep::make_cone(o, 10.0, 0.0, 20.0).unwrap()),
            ("torus", Brep::make_torus(o, 22.0, 4.0).unwrap()),
        ];
        for (name, b) in &bodies {
            for level in [CheckLevel::Basic, CheckLevel::Geometry, CheckLevel::All] {
                let r = b.check(level).unwrap();
                assert!(r.is_valid(), "{name}, {level:?}: {r}");
            }
        }
    }

    #[test]
    fn a_copy_and_a_native_file_round_trip_stay_valid() {
        let b = Brep::make_box([0.0; 3], [2.0, 3.0, 4.0]).unwrap();
        assert!(b.try_clone().unwrap().check(CheckLevel::All).unwrap().is_valid());
        let dir = std::env::temp_dir().join(format!("lili-geom-smlib-check-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("box.smb");
        b.write(&path, false).unwrap();
        let back = Brep::read(&path, false).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        let r = back.check(CheckLevel::All).unwrap();
        assert!(r.is_valid(), "{r}");
    }

    /// What a sphere face carries in the record, and whether SMLib takes it with the NURBS form
    /// dropped. The record keeps both the analytic sphere and the net SMLib held it as, and
    /// importing that net back is what fails away from the origin ("flat arrays: a NURBS form that
    /// is not its analytic surface"). This measures the alternative: the analytic surface alone,
    /// trims and all. A measurement, so it prints and does not gate.
    #[test]
    fn a_sphere_face_with_and_without_its_nurbs_form() {
        for centre in [[0.0, 0.0, 0.0], [100000.0, -70000.0, 30000.0]] {
            let r = 2.5;
            let exact = 4.0 / 3.0 * std::f64::consts::PI * r * r * r;
            let ball = Brep::make_sphere(centre, r).unwrap();
            let (rec, _) = ball.to_native_ordered().unwrap();
            let forms = rec.faces.iter().filter(|f| f.nurbs.is_some()).count();
            println!("centre={centre:?}: faces={} with_form={forms} analytic_volume={exact:.6}", rec.faces.len());
            match Brep::from_record(&rec, true) {
                Ok(b) => println!("  as recorded: imported, valid={:?}, volume={:?}", b.check(CheckLevel::All).map(|r| r.is_valid()), b.volume(1e-9)),
                Err(e) => println!("  as recorded: refused: {e}"),
            }
            let mut bare = rec.clone();
            for f in &mut bare.faces {
                f.nurbs = None;
            }
            match Brep::from_record(&bare, true) {
                Ok(b) => println!("  form dropped: imported, valid={:?}, volume={:?}", b.check(CheckLevel::All).map(|r| r.is_valid()), b.volume(1e-9)),
                Err(e) => println!("  form dropped: refused: {e}"),
            }
        }
    }

    /// `centre`'s sphere with every face's NURBS form replaced by the canonical sphere's form at
    /// the origin, translated by `centre` in homogeneous coordinates: the body, the largest
    /// deviation (mm) of a rebuilt control point from the one it replaced, and how many faces it
    /// rebuilt.
    fn net_rebuilt_at_the_origin(centre: [f64; 3], r: f64) -> (sketcore_record::brep::Brep, f64, usize) {
        use sketcore_record::brep::Surface as S;
        let canonical = Brep::make_sphere([0.0; 3], r).unwrap().to_native_ordered().unwrap().0;
        let net = canonical.faces[0].nurbs.clone();
        let mut far = Brep::make_sphere(centre, r).unwrap().to_native_ordered().unwrap().0;
        let mut replaced = 0;
        let mut worst: f64 = 0.0;
        for f in &mut far.faces {
            match (&net, &mut f.nurbs) {
                (Some(S::RationalSpline { homogeneous: src, .. }), Some(S::RationalSpline { homogeneous: dst, .. })) => {
                    for (srow, drow) in src.iter().zip(dst.iter()) {
                        for (s, d) in srow.iter().zip(drow.iter()) {
                            let want = [s[0] + s[3] * centre[0], s[1] + s[3] * centre[1], s[2] + s[3] * centre[2]];
                            let dev = ((want[0] - d[0]).powi(2) + (want[1] - d[1]).powi(2) + (want[2] - d[2]).powi(2)).sqrt();
                            worst = worst.max(dev);
                        }
                    }
                    *dst = src
                        .iter()
                        .map(|row| {
                            row.iter()
                                .map(|h| [h[0] + h[3] * centre[0], h[1] + h[3] * centre[1], h[2] + h[3] * centre[2], h[3]])
                                .collect()
                        })
                        .collect();
                    replaced += 1;
                }
                (Some(S::Spline { points: src, .. }), Some(S::Spline { points: dst, .. })) => {
                    for (srow, drow) in src.iter().zip(dst.iter()) {
                        for (s, d) in srow.iter().zip(drow.iter()) {
                            let want = [s[0] + centre[0], s[1] + centre[1], s[2] + centre[2]];
                            let dev = ((want[0] - d[0]).powi(2) + (want[1] - d[1]).powi(2) + (want[2] - d[2]).powi(2)).sqrt();
                            worst = worst.max(dev);
                        }
                    }
                    *dst = src.iter().map(|row| row.iter().map(|p| [p[0] + centre[0], p[1] + centre[1], p[2] + centre[2]]).collect()).collect();
                    replaced += 1;
                }
                _ => {}
            }
        }
        (far, worst, replaced)
    }

    /// The same far sphere, with its NURBS form rebuilt from a sphere at the origin and moved to the
    /// face's centre. The record insists on a form for a curved analytic face, so the question is
    /// whether the form can be made exact instead of dropped: this prints how far the exported net
    /// is from the rebuilt one, and whether SMLib then takes the body at 100000.
    #[test]
    fn a_far_sphere_with_a_net_built_at_the_origin() {
        let r = 2.5;
        let centre = [100000.0, -70000.0, 30000.0];
        let (far, worst, replaced) = net_rebuilt_at_the_origin(centre, r);
        println!("far sphere r={r} at {centre:?}: faces={} replaced={replaced} exported_vs_rebuilt_mm={worst:.3e}", far.faces.len());
        match Brep::from_record(&far, true) {
            Ok(b) => println!("  origin net: imported, valid={:?}, volume={:?}", b.check(CheckLevel::All).map(|r| r.is_valid()), b.volume(1e-9)),
            Err(e) => println!("  origin net: refused: {e}"),
        }
    }

    /// How far from the origin a sphere can be and still be read back, rebuilding the net at the
    /// origin at every distance. The rebuild itself is right to about 1e-12 mm everywhere (measured
    /// above), so what the rows below report is the engine's verdict at each distance, not ours.
    #[test]
    fn how_far_a_sphere_can_be_and_still_be_read() {
        let r = 2.5;
        for d in [0.0, 100.0, 1_000.0, 10_000.0, 100_000.0] {
            let centre = [d, 0.0, 0.0];
            let (far, worst, replaced) = net_rebuilt_at_the_origin(centre, r);
            let verdict = match Brep::from_record(&far, true) {
                Ok(b) => format!("imported valid={:?} volume={:?}", b.check(CheckLevel::All).map(|r| r.is_valid()), b.volume(1e-9)),
                Err(e) => format!("refused: {e}"),
            };
            println!("distance={d}: faces={} replaced={replaced} exported_vs_rebuilt_mm={worst:.3e} {verdict}", far.faces.len());
        }
    }
}
