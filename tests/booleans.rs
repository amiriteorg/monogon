//! Booleans: every result must be a valid solid, have the volume geometry says it should, and agree with its
//! recipe (the trivially correct point-membership test in `Shape::contains`) at a few thousand random points.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use monogon::*;
use std::f64::consts::PI;

fn cube(s: f64) -> Shape {
    Shape::cuboid(s, s, s)
}

/// The half-space beyond x = x0 (near enough: a big box), and the one above z = z0.
fn beyond(x0: f64) -> Shape {
    Shape::cuboid(10.0, 10.0, 10.0).translate(x0, -5.0, -5.0)
}

fn above(z0: f64) -> Shape {
    Shape::cuboid(10.0, 10.0, 10.0).translate(-5.0, -5.0, z0)
}

/// Realize, check, compare the volume (if one is given) and the genus (if one is given), and verify against the recipe.
fn expect(name: &str, shape: Shape, volume: Option<f64>, genus: Option<usize>) -> Solid {
    let solid = shape.realize().unwrap_or_else(|e| panic!("{name}: {e}"));
    let t = solid.check().unwrap_or_else(|e| panic!("{name}: {e}"));
    let got = solid.mass().volume;
    if let Some(want) = volume {
        assert!((got - want).abs() < 1e-7 * (1.0 + want.abs()), "{name}: volume {got} should be {want}");
    }
    if let Some(want) = genus {
        assert_eq!(t.genus, want, "{name}: genus");
    }
    assert_eq!(shape.verify(2000), Ok(0), "{name}: disagrees with its recipe");
    solid
}

#[test]
fn boxes() {
    let other = cube(2.0).translate(1.0, 1.0, 1.0);
    expect("corner union", cube(2.0) + &other, Some(15.0), Some(0));
    expect("corner difference", cube(2.0) - &other, Some(7.0), Some(0));
    expect("corner intersection", cube(2.0) & &other, Some(1.0), Some(0));
    let apart = expect("apart", cube(1.0) + cube(1.0).translate(3.0, 0.0, 0.0), Some(2.0), Some(0));
    assert_eq!(apart.shells().len(), 2);
    let hollow = expect("box inside box", cube(4.0) - cube(1.0).translate(1.5, 1.5, 1.5), Some(63.0), Some(0));
    assert_eq!(hollow.shells().len(), 2, "a cavity is a second shell");
    assert!((cube(1.0) & cube(1.0).translate(3.0, 0.0, 0.0)).realize().unwrap().faces.is_empty(), "nothing in common");
}

#[test]
fn faces_that_coincide() {
    // Stacked, side by side, overlapping in a common plane: the shared faces must merge or vanish.
    let stacked = expect("stacked", cube(2.0) + cube(2.0).translate(0.0, 0.0, 2.0), Some(16.0), Some(0));
    assert_eq!(stacked.faces.len(), 6, "two stacked cubes are one box");
    expect("side by side", cube(2.0) + cube(2.0).translate(2.0, 1.0, 0.0), Some(16.0), Some(0));
    expect("coplanar tops", cube(2.0) + cube(2.0).translate(1.0, 1.0, 0.0), Some(14.0), Some(0));
    expect("identical boxes", Shape::cuboid(1.0, 2.0, 3.0) & Shape::cuboid(1.0, 2.0, 3.0), Some(6.0), Some(0));
    expect("identical cylinders", Shape::cylinder(1.0, 2.0) + Shape::cylinder(1.0, 2.0), Some(2.0 * PI), Some(0));
    expect("stacked cylinders", Shape::cylinder(1.0, 2.0) + Shape::cylinder(1.0, 2.0).translate(0.0, 0.0, 2.0), Some(4.0 * PI), Some(0));
    expect("boss", Shape::cuboid(6.0, 4.0, 1.0) + Shape::cylinder(1.0, 2.0).translate(3.0, 2.0, 1.0), Some(24.0 + 2.0 * PI), Some(0));
    expect("stepped shaft", Shape::cylinder(2.0, 1.0) + Shape::cylinder(1.0, 2.0).translate(0.0, 0.0, 1.0), Some(6.0 * PI), Some(0));
    expect("washer", Shape::cylinder(2.0, 1.0) + Shape::cylinder(1.0, 3.0), Some(6.0 * PI), Some(0));
}

#[test]
fn holes() {
    let plate = Shape::cuboid(6.0, 4.0, 1.0);
    expect("through hole", &plate - Shape::cylinder(1.0, 3.0).translate(3.0, 2.0, -1.0), Some(24.0 - PI), Some(1));
    expect("flush hole", &plate - Shape::cylinder(1.0, 1.0).translate(3.0, 2.0, 0.0), Some(24.0 - PI), Some(1));
    expect("blind hole", Shape::cuboid(6.0, 4.0, 2.0) - Shape::cylinder(1.0, 3.0).translate(3.0, 2.0, 1.0), Some(48.0 - PI), Some(0));
    expect("tube", Shape::cylinder(2.0, 5.0) - Shape::cylinder(1.0, 5.0), Some(15.0 * PI), Some(1));
    expect("tube, tool turned", Shape::cylinder(2.0, 5.0) - Shape::cylinder(1.0, 5.0).rotate(V3::Z, 37.0), Some(15.0 * PI), Some(1));
    let bore = Shape::cylinder(0.5, 2.0).translate(2.0, 2.0, 0.0);
    let counterbore = Shape::cylinder(1.0, 1.0).translate(2.0, 2.0, 1.0);
    expect("counterbore", Shape::cuboid(4.0, 4.0, 2.0) - bore - counterbore, Some(32.0 - 0.25 * PI - PI), Some(1));
    // a slot: two cylinders joined by a box that is tangent to both
    let slot = Shape::cylinder(0.5, 1.0).translate(2.0, 2.0, 0.0)
        + Shape::cuboid(2.0, 1.0, 1.0).translate(2.0, 1.5, 0.0)
        + Shape::cylinder(0.5, 1.0).translate(4.0, 2.0, 0.0);
    expect("slot", &plate - slot, Some(24.0 - 2.0 - 0.25 * PI), Some(1));
    let skew = Shape::cylinder(0.5, 6.0).translate(0.3, 0.0, -3.0).rotate(v3(1.0, 0.3, 0.0), 70.0).translate(0.0, 0.0, 2.0);
    expect("skew hole through a cylinder", Shape::cylinder(1.0, 4.0) - skew, None, Some(1));
}

#[test]
fn cuts_through_the_middle() {
    // Planes through axes, poles and the apex: the places where a parametrization is at its worst.
    expect("half sphere, cut through the poles", Shape::sphere(1.0) - beyond(0.0), Some(2.0 / 3.0 * PI), Some(0));
    expect("half sphere, cut at the equator", Shape::sphere(1.0) - above(0.0), Some(2.0 / 3.0 * PI), Some(0));
    expect("sphere cap", Shape::sphere(1.0) - above(0.5), Some(PI * 9.0 / 8.0), Some(0));
    expect("half cylinder", Shape::cylinder(1.0, 2.0) - beyond(0.0), Some(PI), Some(0));
    expect("half cylinder, the other way", Shape::cylinder(1.0, 2.0) - beyond(0.0).rotate(V3::Z, 90.0), Some(PI), Some(0));
    expect("half cone, cut through the apex", Shape::cone(1.0, 0.0, 2.0) - beyond(0.0), Some(PI / 3.0), Some(0));
    expect("half cone, the other way", Shape::cone(1.0, 0.0, 2.0) - beyond(0.0).rotate(V3::Z, 90.0), Some(PI / 3.0), Some(0));
    expect("cone with its tip off", Shape::cone(1.0, 0.0, 2.0) - above(1.0), Some(2.0 * PI / 3.0 * 7.0 / 8.0), Some(0));
    expect("half torus, cut through the axis", Shape::torus(3.0, 1.0) - beyond(0.0), Some(3.0 * PI * PI), Some(0));
    expect("half torus, cut at the equator", Shape::torus(3.0, 1.0) - above(0.0), Some(3.0 * PI * PI), Some(1));
    expect("quarter torus", Shape::torus(3.0, 1.0) & Shape::cuboid(5.0, 5.0, 4.0).translate(0.0, 0.0, -2.0), Some(1.5 * PI * PI), Some(0));
    expect("three quarters of a torus", Shape::torus(3.0, 1.0) - cube(4.0).translate(0.0, 0.0, -2.0), Some(4.5 * PI * PI), Some(0));
    // a tilted plane through the axis of a cylinder takes off exactly as much as a level one
    let tilted = cube(4.0).translate(-2.0, -2.0, 0.0).rotate(V3::Y, 30.0).translate(0.0, 0.0, 2.5);
    expect("cylinder cut at a slant", Shape::cylinder(1.0, 4.0) - tilted, Some(2.5 * PI), Some(0));
}

#[test]
fn curved_against_curved() {
    expect("sphere minus box", Shape::sphere(1.0) - cube(2.0), Some(4.0 / 3.0 * PI * 7.0 / 8.0), Some(0));
    expect("sphere in a corner", cube(2.0) - Shape::sphere(1.0), Some(8.0 - PI / 6.0), Some(0));
    expect("cylinder on an edge", cube(2.0) - Shape::cylinder(1.0, 2.0), Some(8.0 - PI / 2.0), Some(0));
    expect("dimple", cube(2.0).translate(-1.0, -1.0, -2.0) - Shape::sphere(0.5), Some(8.0 - PI / 12.0), Some(0));
    expect("dome", Shape::cuboid(2.0, 2.0, 1.0).translate(-1.0, -1.0, -1.0) + Shape::sphere(1.0), Some(4.0 + 2.0 / 3.0 * PI), Some(0));
    expect(
        "cone on a box",
        Shape::cuboid(2.0, 2.0, 1.0).translate(-1.0, -1.0, -1.0) + Shape::cone(1.0, 0.0, 2.0),
        Some(4.0 + 2.0 * PI / 3.0),
        Some(0),
    );
    expect("cone out of a cylinder", Shape::cylinder(1.0, 2.0) - Shape::cone(1.0, 0.0, 2.0), Some(4.0 * PI / 3.0), Some(0));
    expect("sphere out of a cylinder", Shape::cylinder(1.0, 2.0).translate(0.0, 0.0, -1.0) - Shape::sphere(1.0), Some(2.0 * PI / 3.0), Some(0));
    // two unit spheres one radius apart meet in a lens of volume 5 pi / 12
    expect("lens", Shape::sphere(1.0) & Shape::sphere(1.0).translate(1.0, 0.0, 0.0), Some(5.0 * PI / 12.0), Some(0));
    expect("lens, turned", Shape::sphere(1.0).rotate(v3(1.0, 2.0, 3.0), 37.0) & Shape::sphere(1.0).translate(0.3, 0.9, 0.2), None, Some(0));
    expect(
        "sphere through a wall",
        cube(4.0).translate(-2.0, -2.0, -2.0) + Shape::sphere(1.0).rotate(V3::Z, 20.0).translate(2.3, 0.4, 0.3),
        None,
        Some(0),
    );
    expect("cone and sphere", Shape::cone(2.0, 0.0, 3.0) & Shape::sphere(1.5).translate(0.2, 0.1, 1.0), None, Some(0));
    let pipe = Shape::cylinder(1.0, 6.0).translate(0.0, 0.0, -3.0);
    expect("crossing pipes", &pipe + Shape::cylinder(0.6, 6.0).translate(0.0, 0.0, -3.0).rotate(V3::Y, 90.0), None, Some(0));
    expect("tee", &pipe + Shape::cylinder(0.7, 3.0).rotate(V3::X, 90.0), None, Some(0));
}

#[test]
fn volumes_add_up() {
    // |A or B| + |A and B| = |A| + |B|, and |A minus B| + |A and B| = |A|, for shapes in no special position.
    let a = Shape::torus(2.0, 0.6).rotate(v3(0.3, 1.0, 0.2), 50.0);
    let b = Shape::cone(1.8, 0.4, 2.5).rotate(v3(1.0, 0.1, 0.4), 20.0).translate(0.8, 0.3, -1.0);
    let volume = |s: Shape| s.realize().unwrap().mass().volume;
    let (va, vb) = (volume(a.clone()), volume(b.clone()));
    let (both, either, minus) = (volume(&a & &b), volume(&a + &b), volume(&a - &b));
    assert!(both > 0.01, "the shapes should overlap");
    assert!((either + both - va - vb).abs() < 1e-7, "union {either} + intersection {both} should be {va} + {vb}");
    assert!((minus + both - va).abs() < 1e-7, "difference {minus} + intersection {both} should be {va}");
}

#[test]
fn surfaces_that_touch_at_a_point() {
    // Two equal pipes crossing at right angles touch where their walls meet side by side, and there the curves
    // they cross in (two ellipses) cross each other. What they have in common is a Steinmetz solid, 16 r^3 / 3.
    let (r, h) = (1.0, 6.0);
    let pipe = Shape::cylinder(r, h).translate(0.0, 0.0, -h / 2.0);
    let both = 16.0 * r * r * r / 3.0;
    let one = PI * r * r * h;
    for axis in [V3::X, V3::Y] {
        let across = pipe.rotate(axis, 90.0);
        let common = expect("equal pipes, intersection", &pipe & &across, Some(both), None);
        // its box is a cube of side 2r, touched by the intersection curves at the ends of two of its axes
        let (lo, hi) = common.bbox();
        assert!(lo.dist(v3(-r, -r, -r)) < 1e-9 && hi.dist(v3(r, r, r)) < 1e-9, "box of the Steinmetz solid: {lo:?} to {hi:?}");
        expect("equal pipes, union", &pipe + &across, Some(2.0 * one - both), None);
        expect("equal pipes, difference", &pipe - &across, Some(one - both), None);
    }
    // A plane that touches the inside of a ring's tube cuts it in a figure of eight (a lemniscate of Bernoulli),
    // which crosses itself where the plane touches.
    let ring = Shape::torus(3.0, 1.0);
    let beyond = Shape::cuboid(10.0, 10.0, 10.0).translate(-5.0, 2.0, -5.0);
    let volume = |s: Shape| s.realize().unwrap().mass().volume;
    let (whole, cut, rest) = (volume(ring.clone()), volume(&ring & &beyond), volume(&ring - &beyond));
    expect("ring cut where a plane touches it, kept", &ring & &beyond, None, None);
    expect("ring cut where a plane touches it, left", &ring - &beyond, None, None);
    assert!((cut + rest - whole).abs() < 1e-7 * whole, "the two parts of the ring should make it whole");
}

#[test]
fn thin_pieces_are_classified_by_their_edges() {
    // A cone that cuts through the rim of a frustum leaves pieces about 3e-4 wide on either side of the rim, about
    // as wide as the gap between the rim and the chords it is flattened into. A point picked inside the flattened
    // outline of such a piece can lie outside the piece itself, and the boolean came out open.
    let frustum = Shape::cone(1.6702551593392752, 0.8256359755839429, 1.3993945101304244)
        .rotate(v3(0.02887428538563297, -0.6967428438032, -0.22120894719044482), 74.54893478650993)
        .translate(0.2084357594499402, 0.08458344816276009, -0.024439610283065072);
    let cone = Shape::cone(1.3169117226735358, 0.0, 1.852075859391043)
        .rotate(v3(-0.5198772592752383, -0.9112823834964143, 0.7839368106345452), 338.90181969044187)
        .translate(0.23795929025743323, -0.015253876865542804, 0.7230707702128285);
    let volume = |s: Shape| s.realize().unwrap().mass().volume;
    let (va, vb) = (volume(frustum.clone()), volume(cone.clone()));
    let (u, d, i) = (&frustum + &cone, &frustum - &cone, &frustum & &cone);
    let (vu, vd, vi) = (
        expect("union", u, None, None).mass().volume,
        expect("difference", d, None, None).mass().volume,
        expect("intersection", i, None, None).mass().volume,
    );
    assert!((vu + vi - va - vb).abs() < 1e-7 && (vd + vi - va).abs() < 1e-7, "volumes do not add up");
}

#[test]
fn what_it_cannot_do_it_says() {
    // A pipe as wide as the tube of a ring, its axis laid along the ring's centre circle where it touches it: there
    // the two surfaces agree more closely than in a tangent plane, and the curves they meet in cannot be followed
    // through. The kernel must say so rather than return a broken solid.
    let pipe = Shape::cylinder(0.5, 2.5).rotate(V3::Y, 270.0).translate(0.5, -1.0, 1.5);
    let ring = Shape::torus(3.0, 0.5).rotate(V3::Z, 270.0).translate(0.0, 2.0, 1.5);
    for (name, shape) in [("union", &pipe + &ring), ("difference", &pipe - &ring), ("intersection", &pipe & &ring)] {
        assert!(shape.realize().is_err(), "the {name} of a pipe lying along a ring's tube should be refused");
    }
}

/// Solids that touch without crossing are where a kernel goes wrong. Any of these may be refused. None may come
/// out wrong, and a solid that is closed is not thereby right, so each is put to the referee.
#[test]
fn touching_solids_are_refused_or_right() {
    let pipe = |r: f64, h: f64| Shape::cylinder(r, h).translate(0.0, 0.0, -h / 2.0);
    let block = |x: f64, y: f64, z: f64| Shape::cuboid(x, y, z);
    let pairs = [
        ("equal pipes crossing", pipe(1.0, 6.0), pipe(1.0, 6.0).rotate(V3::Y, 90.0)),
        ("equal pipes crossing at a slant", pipe(1.0, 6.0), pipe(1.0, 6.0).rotate(V3::Y, 60.0)),
        ("equal pipes crossing, one turned on its axis", pipe(1.0, 6.0), pipe(1.0, 6.0).rotate(V3::Y, 90.0).rotate(V3::Z, 30.0)),
        ("an equal tee", pipe(1.0, 6.0), Shape::cylinder(1.0, 3.0).rotate(V3::Y, 90.0)),
        ("an equal elbow", Shape::cylinder(1.0, 3.0), Shape::cylinder(1.0, 3.0).rotate(V3::Y, 90.0)),
        ("pipes of almost the same size", pipe(1.0, 6.0), pipe(0.999, 6.0).rotate(V3::Y, 90.0)),
        ("a ball that fills a pipe", pipe(1.0, 4.0), Shape::sphere(1.0)),
        ("a ball on the wall of a pipe", pipe(1.0, 6.0), Shape::sphere(1.0).translate(1.0, 0.0, 0.0)),
        ("two balls kissing", Shape::sphere(1.0), Shape::sphere(1.0).translate(2.0, 0.0, 0.0)),
        ("a ball inside a ball", Shape::sphere(2.0), Shape::sphere(1.0).translate(1.0, 0.0, 0.0)),
        ("a pipe lying on a block", block(4.0, 4.0, 1.0), Shape::cylinder(1.0, 4.0).rotate(V3::X, -90.0).translate(2.0, 0.0, 2.0)),
        ("a cone standing in a pipe", Shape::cylinder(1.0, 2.0), Shape::cone(1.0, 0.0, 2.0)),
        ("a ring lying on a block", block(10.0, 10.0, 1.0).translate(-5.0, -5.0, -1.0), Shape::torus(3.0, 1.0).translate(0.0, 0.0, 1.0)),
        ("a pipe that fills a ring", Shape::torus(3.0, 1.0), pipe(2.0, 4.0)),
        ("a ball in a cube", block(2.0, 2.0, 2.0), Shape::sphere(1.0).translate(1.0, 1.0, 1.0)),
        ("a pipe in a cube", block(2.0, 2.0, 2.0), Shape::cylinder(1.0, 2.0).translate(1.0, 1.0, 0.0)),
        // a plane through the middle of a ring, tilted until it touches the ring above and below: it cuts two
        // circles that cross each other at the two points where it touches
        (
            "a ring cut by a plane that touches it twice",
            Shape::torus(3.0, 1.0),
            block(12.0, 12.0, 6.0).translate(-6.0, -6.0, 0.0).rotate(V3::Y, (1.0f64 / 3.0).asin().to_degrees()),
        ),
    ];
    for (name, a, b) in pairs {
        for (op, shape) in [("union", &a + &b), ("difference", &a - &b), ("intersection", &a & &b)] {
            assert!(matches!(shape.verify(1000), Ok(0) | Err(_)), "the {op} of {name} came out wrong: {:?}", shape.verify(1000));
        }
    }
}
