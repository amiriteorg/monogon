//! Every primitive is a valid solid with the topology and the measurements geometry says it should have.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use nanogon::*;
use std::f64::consts::PI;

fn close(got: f64, want: f64) -> bool {
    (got - want).abs() <= 1e-9 * (1.0 + want.abs())
}

/// Realize a shape and check its counts (V, E, F, genus), volume and area.
fn expect(name: &str, shape: Shape, counts: (usize, usize, usize, usize), volume: f64, area: f64) -> Solid {
    let solid = shape.realize().unwrap_or_else(|e| panic!("{name}: {e}"));
    let t = solid.check().unwrap_or_else(|e| panic!("{name}: {e}"));
    let m = solid.mass();
    println!("{name}: {t:?} volume {} area {} centroid {:?}", m.volume, m.area, m.centroid);
    assert_eq!((t.verts, t.edges, t.faces, t.genus), counts, "{name}: topology");
    assert_eq!(t.shells, 1, "{name}: shells");
    assert!(close(m.volume, volume), "{name}: volume {} should be {volume}", m.volume);
    assert!(close(m.area, area), "{name}: area {} should be {area}", m.area);
    assert_eq!(shape.verify(2000), Ok(0), "{name}: disagrees with its recipe");
    solid
}

#[test]
fn cuboid() {
    let s = expect("cuboid", Shape::cuboid(2.0, 3.0, 4.0), (8, 12, 6, 0), 24.0, 52.0);
    assert!(s.mass().centroid.dist(v3(1.0, 1.5, 2.0)) < 1e-9);
}

#[test]
fn cylinder() {
    let s = expect("cylinder", Shape::cylinder(1.5, 4.0), (4, 6, 4, 0), PI * 2.25 * 4.0, 2.0 * PI * 2.25 + 2.0 * PI * 1.5 * 4.0);
    assert!(s.mass().centroid.dist(v3(0.0, 0.0, 2.0)) < 1e-9);
}

#[test]
fn cone() {
    let slant = (4.0f64 + 9.0).sqrt();
    let s = expect("cone", Shape::cone(2.0, 0.0, 3.0), (4, 6, 4, 0), PI * 4.0, PI * 4.0 + PI * 2.0 * slant);
    assert!(s.mass().centroid.dist(v3(0.0, 0.0, 0.75)) < 1e-9);
}

#[test]
fn frustum() {
    let (r0, r1, h) = (2.0f64, 1.0f64, 3.0f64);
    let slant = ((r0 - r1).powi(2) + h * h).sqrt();
    expect(
        "frustum",
        Shape::cone(r0, r1, h),
        (6, 9, 5, 0),
        PI * h / 3.0 * (r0 * r0 + r0 * r1 + r1 * r1),
        PI * (r0 * r0 + r1 * r1) + PI * (r0 + r1) * slant,
    );
}

#[test]
fn sphere() {
    let s = expect("sphere", Shape::sphere(1.5), (2, 3, 3, 0), 4.0 / 3.0 * PI * 3.375, 4.0 * PI * 2.25);
    assert!(s.mass().centroid.len() < 1e-9);
}

#[test]
fn torus() {
    expect("torus", Shape::torus(3.0, 1.0), (6, 12, 6, 1), 2.0 * PI * PI * 3.0, 4.0 * PI * PI * 3.0);
}

#[test]
fn moved_solids_keep_their_measure() {
    let shape = Shape::torus(3.0, 1.0).rotate(v3(1.0, 2.0, 3.0), 40.0).translate(5.0, -2.0, 1.0);
    let s = expect("moved torus", shape, (6, 12, 6, 1), 2.0 * PI * PI * 3.0, 4.0 * PI * PI * 3.0);
    assert!(s.mass().centroid.dist(v3(5.0, -2.0, 1.0)) < 1e-9);
}
