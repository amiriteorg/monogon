//! The intersection routines on their own.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use monogon::isect::pierce;
use monogon::*;

/// A long line that dips 1e-4 into a sphere of radius 100 is inside it for about 0.28 of its length of 2,000: far
/// less than a step of a two-thousandth of the line. Both crossings must be found wherever the steps fall.
#[test]
fn pierce_finds_a_shallow_dip() {
    let sphere = Surface::Torus(Frame::WORLD, 0.0, 100.0);
    for k in 0..50 {
        let line = Curve::Line(v3(-1000.0 + k as f64 * 0.0173, 100.0 - 1e-4, 0.0), V3::X);
        let roots = pierce(&line, 0.0, 2000.0, &sphere).unwrap();
        assert_eq!(roots.len(), 2, "start shifted by {}: {roots:?}", k as f64 * 0.0173);
        for t in roots {
            assert!(sphere.sdf(line.eval(t)).abs() < TOL, "a crossing off the sphere at {t}");
        }
    }
}

/// A line that passes 1e-4 outside the same sphere does not cross it.
#[test]
fn pierce_does_not_invent_a_crossing() {
    let sphere = Surface::Torus(Frame::WORLD, 0.0, 100.0);
    let line = Curve::Line(v3(-1000.0, 100.0 + 1e-4, 0.0), V3::X);
    assert!(pierce(&line, 0.0, 2000.0, &sphere).unwrap().is_empty());
}
