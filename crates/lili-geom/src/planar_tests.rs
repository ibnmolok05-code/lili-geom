use super::planar::{curve_closest_param, loop_contains};
use sketcore_record::{Loop2, Seg2, Vec2};

fn square(h: f64) -> Loop2 {
    Loop2::polygon(&[Vec2::new(-h, -h), Vec2::new(h, -h), Vec2::new(h, h), Vec2::new(-h, h)])
}

#[test]
fn a_point_is_inside_the_loop_it_is_drawn_in() {
    let s = square(10.0);
    assert!(loop_contains(&s, Vec2::new(0.0, 0.0)), "the centre is inside");
    assert!(loop_contains(&s, Vec2::new(9.0, -9.0)), "a corner of the inside is inside");
    assert!(!loop_contains(&s, Vec2::new(11.0, 0.0)), "a point past a side is outside");
    assert!(!loop_contains(&s, Vec2::new(-40.0, 40.0)), "a point well away is outside");
}

#[test]
fn a_point_outside_a_circle_is_outside_its_loop() {
    let c = Loop2::circle(Vec2::new(5.0, 5.0), 10.0);
    assert!(loop_contains(&c, Vec2::new(5.0, 5.0)), "the centre");
    assert!(loop_contains(&c, Vec2::new(5.0, 14.0)), "inside, near the top");
    assert!(!loop_contains(&c, Vec2::new(5.0, 16.0)), "past the top");
}

#[test]
fn the_closest_parameter_is_the_projection_on_a_line() {
    let line = Seg2::Line { a: Vec2::new(0.0, 0.0), b: Vec2::new(10.0, 0.0) };
    assert!((curve_closest_param(&line, Vec2::new(5.0, 7.0)) - 0.5).abs() < 1e-12, "the middle");
    assert!((curve_closest_param(&line, Vec2::new(0.0, 5.0)) - 0.0).abs() < 1e-12, "the start");
    assert!((curve_closest_param(&line, Vec2::new(10.0, -2.0)) - 1.0).abs() < 1e-12, "the end");
}

#[test]
fn the_closest_parameter_on_an_arc_is_where_the_radius_points() {
    // A half turn from angle 0 to pi, so the point straight above the centre is the middle of it.
    let arc = Seg2::Arc { center: Vec2::new(0.0, 0.0), radius: 1.0, start: 0.0, sweep: std::f64::consts::PI };
    assert!((curve_closest_param(&arc, Vec2::new(0.0, 5.0)) - 0.5).abs() < 1e-6, "above the centre");
    assert!((curve_closest_param(&arc, Vec2::new(5.0, 0.0)) - 0.0).abs() < 1e-6, "level with the start");
}
