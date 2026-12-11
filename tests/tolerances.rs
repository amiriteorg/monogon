//! Tolerances on vertices and edges. A model made by another system is slightly wrong in its own way: its vertices
//! sit a little off the curves they end, its curves a little off the surfaces they bound. The kernel measures how
//! far off each one is, gives it that tolerance, and from then on treats it as on what it is within reach of.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use monogon::*;
use std::f64::consts::PI;

/// The solid with every vertex moved by up to `by` along each axis, as a file from another system might have it.
fn sloppy(shape: &Shape, by: f64, seed: u64) -> Solid {
    let mut solid = shape.realize().unwrap();
    let mut x = seed;
    let mut r = || {
        x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((x >> 11) as f64 / (1u64 << 53) as f64) * 2.0 - 1.0
    };
    for p in &mut solid.verts {
        *p = *p + v3(r(), r(), r()) * by;
    }
    solid
}

#[test]
fn a_model_from_elsewhere_gets_the_tolerances_it_needs() {
    let mut cube = sloppy(&Shape::cuboid(2.0, 2.0, 2.0), 1e-5, 1);
    assert!(cube.check().is_err(), "corners 1e-5 off are not where the edges end, by the default tolerance");
    let widest = cube.fit_tolerances();
    assert!(widest > 1e-5 && widest < 1e-4, "the tolerance should be about how far the corners are off: {widest}");
    let t = cube.check().unwrap();
    assert_eq!((t.verts, t.edges, t.faces), (8, 12, 6));
    assert!((cube.mass().volume - 8.0).abs() < 1e-9, "the volume comes from the curves and surfaces, which are exact");
    assert!(cube.edges.iter().all(|e| e.tol == TOL), "the edges lie on their faces exactly");
}

#[test]
fn exact_models_keep_the_default() {
    for shape in [Shape::cuboid(1.0, 2.0, 3.0), Shape::sphere(1.0), Shape::torus(3.0, 1.0)] {
        let mut solid = shape.realize().unwrap();
        assert_eq!(solid.fit_tolerances(), TOL);
    }
    // the curves of a boolean are computed, and lie on their surfaces to far better than the default
    let pipes = Shape::cylinder(1.0, 6.0).translate(0.0, 0.0, -3.0) + Shape::cylinder(0.6, 6.0).translate(0.0, 0.0, -3.0).rotate(V3::Y, 90.0);
    assert_eq!(pipes.realize().unwrap().fit_tolerances(), TOL);
}

#[test]
fn booleans_on_sloppy_solids() {
    let cube = Shape::cuboid(2.0, 2.0, 2.0);
    let mut a = sloppy(&cube, 1e-5, 1);
    a.fit_tolerances();

    // drilled through the middle
    let hole = Shape::cylinder(0.5, 4.0).translate(1.0, 1.0, -1.0);
    let drilled = boolean(&a, &hole.realize().unwrap(), BoolOp::Difference).unwrap();
    assert_eq!(drilled.check().unwrap().genus, 1);
    assert!((drilled.mass().volume - (8.0 - 0.5 * PI)).abs() < 1e-9);
    assert_eq!((&cube - &hole).differs(&drilled, 2000), 0, "the drilled cube disagrees with what it should be");

    // another sloppy cube stacked on it: where they meet, corners within each other's tolerance are one corner
    let up = cube.translate(0.0, 0.0, 2.0);
    let mut b = sloppy(&up, 1e-5, 2);
    b.fit_tolerances();
    let tower = boolean(&a, &b, BoolOp::Union).unwrap();
    let t = tower.check().unwrap();
    assert_eq!((t.faces, t.genus), (6, 0), "two cubes stacked are one box");
    assert!((tower.mass().volume - 16.0).abs() < 1e-9);
    assert_eq!((&cube + &up).differs(&tower, 2000), 0, "the tower disagrees with what it should be");
    // the corners of the result keep the tolerances they came with
    assert!((0..tower.verts.len()).any(|v| tower.vtol(v) > 1e-5));
}
