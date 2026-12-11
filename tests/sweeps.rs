//! Sweeps: profiles of lines and arcs, extruded and revolved.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use nanogon::*;
use std::f64::consts::{PI, TAU};

fn solid(shape: &Shape) -> Solid {
    let solid = shape.realize().unwrap();
    solid.check().unwrap();
    assert_eq!(shape.verify(2000), Ok(0));
    solid
}

fn close(got: f64, want: f64) -> bool {
    (got - want).abs() <= 1e-9 * (1.0 + want.abs())
}

#[test]
fn profiles_with_arcs() {
    // A bulge belongs to the segment that leaves its corner: here the short sides of a 10 by 6 rectangle bulge out.
    let stadium = Profile(vec![([0.0, 0.0], 0.0), ([10.0, 0.0], 1.0), ([10.0, 6.0], 0.0), ([0.0, 6.0], 1.0)]);
    assert!(close(stadium.area(), 60.0 + 9.0 * PI));
    let s = solid(&Shape::extrude(stadium, 5.0));
    assert!(close(s.mass().volume, 5.0 * (60.0 + 9.0 * PI)));
    assert!(close(s.mass().area, 2.0 * (60.0 + 9.0 * PI) + 5.0 * (20.0 + 6.0 * PI)));
    assert_eq!(s.faces.iter().filter(|f| f.surf.name() == "cylinder").count(), 2);
    // drawn clockwise, the same outline gives the same solid
    let clockwise = Profile(vec![([0.0, 6.0], 0.0), ([10.0, 6.0], -1.0), ([10.0, 0.0], 0.0), ([0.0, 0.0], -1.0)]);
    assert!(close(clockwise.area(), -(60.0 + 9.0 * PI)));
    assert!(close(solid(&Shape::extrude(clockwise, 5.0)).mass().volume, 5.0 * (60.0 + 9.0 * PI)));
    // an arc that bulges inward makes a face whose outside is the inside of its cylinder
    let bitten = Profile(vec![([0.0, 0.0], 0.0), ([10.0, 0.0], 0.0), ([10.0, 6.0], -1.0), ([0.0, 6.0], 0.0)]);
    let s = solid(&Shape::extrude(bitten, 1.0));
    assert!(close(s.mass().volume, 60.0 - 12.5 * PI));
    assert!(s.faces.iter().any(|f| f.surf.name() == "cylinder" && f.flip));
    // two corners are enough when a side is an arc
    assert!(close(solid(&Shape::extrude(Profile(vec![([0.0, -1.0], 1.0), ([0.0, 1.0], 0.0)]), 2.0)).mass().volume, PI));
}

#[test]
fn revolved_volumes_obey_pappus() {
    // The volume swept by a profile is its area times the distance its centroid travels.
    let ring = Shape::revolve(Profile::polygon(&[[1.0, 0.0], [3.0, 0.0], [3.0, 2.0], [1.0, 2.0]]), 100f64.to_radians());
    let s = solid(&ring);
    assert!(close(s.mass().volume, 4.0 * 2.0 * 100f64.to_radians()));
    assert_eq!(s.faces.len(), 6, "inside, outside, top, bottom and two ends");
    let groove = Profile(vec![([2.0, 0.0], 0.0), ([4.0, 0.0], 0.0), ([4.0, 3.0], 0.0), ([2.0, 3.0], 0.0), ([2.0, 2.0], -1.0), ([2.0, 1.0], 0.0)]);
    // a 2 by 3 rectangle with half a disk of radius 1/2 taken out of its inner side
    let (area, at) = (6.0 - PI / 8.0, (6.0 * 3.0 - PI / 8.0 * (2.0 + 2.0 / (3.0 * PI))) / (6.0 - PI / 8.0));
    assert!(close(groove.area(), area));
    let s = solid(&Shape::revolve(groove, TAU));
    assert!(close(s.mass().volume, area * at * TAU));
    assert_eq!(s.check().unwrap().genus, 1);
    assert!(s.faces.iter().any(|f| f.surf.name() == "torus"), "an arc off the axis sweeps a torus");
}

#[test]
fn a_bottle() {
    let profile = Profile(vec![([0.0, 0.0], 0.0), ([3.0, 0.0], 0.0), ([3.0, 5.0], 0.0), ([1.0, 8.0], -0.4), ([1.0, 10.0], 0.0), ([0.0, 10.0], 0.0)]);
    let s = solid(&Shape::revolve(profile, TAU));
    let kinds: Vec<&str> = s.faces.iter().map(|f| f.surf.name()).collect();
    for kind in ["plane", "cylinder", "cone", "torus"] {
        assert!(kinds.contains(&kind), "a bottle has a {kind}");
    }
    assert_eq!(s.faces.iter().filter(|f| f.surf.name() == "plane").count(), 2, "the bottom and the top are one disk each");
}

#[test]
fn hollow_ball() {
    // An outline that touches the axis twice on the outside and twice on the inside: a ball with a cavity.
    let profile = Profile(vec![([0.0, -3.0], 1.0), ([0.0, 3.0], 0.0), ([0.0, 2.0], -1.0), ([0.0, -2.0], 0.0)]);
    let s = solid(&Shape::revolve(profile, TAU));
    assert_eq!(s.shells().len(), 2);
    assert!(close(s.mass().volume, 4.0 / 3.0 * PI * 19.0));
    assert!(close(s.mass().area, 4.0 * PI * 13.0));
}

#[test]
fn bad_profiles_are_refused() {
    let square = Profile::rect(1.0, 1.0);
    assert!(Shape::extrude(square.clone(), 0.0).realize().is_err(), "no height");
    assert!(Shape::extrude(Profile::polygon(&[[0.0, 0.0], [1.0, 0.0]]), 1.0).realize().is_err(), "no area");
    assert!(Shape::extrude(Profile(vec![([0.0, 0.0], 2.0), ([1.0, 0.0], 0.0)]), 1.0).realize().is_err(), "an arc of more than half a turn");
    assert!(Shape::revolve(Profile::polygon(&[[-1.0, 0.0], [1.0, 0.0], [1.0, 1.0]]), TAU).realize().is_err(), "across the axis");
    assert!(Shape::revolve(square, 7.0).realize().is_err(), "more than once round");
    // an error anywhere in a recipe is the error of the whole recipe
    assert!((Shape::sphere(1.0) + Shape::cuboid(1.0, 1.0, -1.0)).realize().is_err());
}
