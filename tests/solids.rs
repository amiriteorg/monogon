//! The rest of what a solid can be asked for: its check, its box, its mesh, its STEP file.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use monogon::*;
use std::collections::BTreeMap;
use std::f64::consts::PI;

fn part() -> Solid {
    let plate = Shape::cuboid(60.0, 40.0, 10.0);
    let hole = Shape::cylinder(8.0, 10.0).translate(30.0, 20.0, 0.0);
    let knob = Shape::sphere(6.0).translate(10.0, 10.0, 12.0);
    (plate - hole + knob).realize().unwrap()
}

#[test]
fn check_counts_and_catches() {
    let solid = part();
    let t = solid.check().unwrap();
    assert_eq!((t.shells, t.genus), (1, 1));
    assert_eq!((t.verts + t.faces) as i64 - (t.edges + t.rings) as i64, 2 * (t.shells as i64 - t.genus as i64), "Euler-Poincare");
    // a missing face leaves edges used only once
    let mut open = solid.clone();
    open.faces.pop();
    assert!(open.check().unwrap_err().contains("not closed"));
    // every face turned over: closed, but inside out
    let mut inverted = solid.clone();
    inverted.faces = solid.faces.iter().map(|f| f.reversed()).collect();
    assert!(inverted.check().unwrap_err().contains("inside out"));
    // a vertex out of place
    let mut bent = solid.clone();
    bent.verts[0] = bent.verts[0] + v3(0.0, 0.0, 0.01);
    assert!(bent.check().unwrap_err().contains("vertices"));
}

#[test]
fn bounding_box_is_exact() {
    let (lo, hi) = part().bbox();
    assert!(lo.dist(v3(0.0, 0.0, 0.0)) < 1e-9 && hi.dist(v3(60.0, 40.0, 18.0)) < 1e-9, "{lo:?} {hi:?}");
    // a torus in no special position: compare with a fine mesh, which can only fall a little short
    let solid = Shape::torus(3.0, 1.0).rotate(v3(1.0, 2.0, 3.0), 40.0).translate(5.0, -2.0, 1.0).realize().unwrap();
    let ((lo, hi), mesh) = (solid.bbox(), solid.mesh(1e-4));
    let far = v3(f64::MAX, f64::MAX, f64::MAX);
    let (mlo, mhi) = mesh.pos.iter().fold((far, -far), |(a, b), &p| (a.min(p), b.max(p)));
    assert!(lo.dist(mlo) < 1e-3 && hi.dist(mhi) < 1e-3, "{lo:?} {mlo:?} {hi:?} {mhi:?}");
    assert!(lo.min(mlo) == lo && hi.max(mhi) == hi, "the mesh lies inside the exact box");
}

#[test]
fn mesh_is_watertight_and_converges() {
    let solid = part();
    let exact = solid.mass().volume;
    let mut last = f64::MAX;
    for tol in [0.5, 0.05, 0.005] {
        let mesh = solid.mesh(tol);
        // every side of every triangle is matched by the same side, the other way round, of exactly one other triangle
        let key = |p: V3| [p.x.to_bits(), p.y.to_bits(), p.z.to_bits()];
        let mut sides: BTreeMap<_, i32> = BTreeMap::new();
        for t in &mesh.tris {
            for k in 0..3 {
                let (a, b) = (key(mesh.pos[t[k]]), key(mesh.pos[t[(k + 1) % 3]]));
                if a != b {
                    *sides.entry((a.min(b), a.max(b))).or_default() += if a < b { 1 } else { -1 };
                }
            }
        }
        assert!(sides.values().all(|&n| n == 0), "mesh at tolerance {tol} has an open side");
        // the volume enclosed by the triangles approaches the exact one as the tolerance shrinks
        let volume: f64 = mesh.tris.iter().map(|t| mesh.pos[t[0]].dot(mesh.pos[t[1]].cross(mesh.pos[t[2]])) / 6.0).sum();
        let error = (volume - exact).abs();
        assert!(error < last && error < 400.0 * tol, "tolerance {tol}: volume {volume} against {exact}");
        last = error;
        assert!(mesh.stl().matches("facet normal").count() == mesh.tris.len());
    }
    assert!(last / exact < 1e-4);
}

#[test]
fn triangulation_covers_a_polygon_with_holes() {
    // a plate with two round holes, one of them in the way of the shortest bridge to the other
    let round = |cx: f64, cy: f64, r: f64, n: usize| -> Vec<P2> {
        (0..n).map(|i| -std::f64::consts::TAU * i as f64 / n as f64).map(|a| [cx + r * a.cos(), cy + r * a.sin()]).collect()
    };
    for n in [3, 6, 17, 64] {
        let polys = vec![vec![[0.0, 0.0], [60.0, 0.0], [60.0, 40.0], [0.0, 40.0]], round(30.0, 20.0, 8.0, n), round(10.0, 10.0, 5.6, n)];
        let (pts, tris) = (polys.concat(), mesh::triangulate(&polys));
        let size = |t: &[usize; 3]| math::area(&[pts[t[0]], pts[t[1]], pts[t[2]]]);
        assert_eq!(tris.len(), pts.len() + 2, "a polygon of n corners with two holes makes n + 2 triangles");
        assert!(tris.iter().all(|t| size(t) > 0.0), "every triangle turns the same way");
        let (covered, wanted) = (tris.iter().map(size).sum::<f64>(), polys.iter().map(|p| math::area(p)).sum::<f64>());
        assert!((covered - wanted).abs() < 1e-9, "the triangles cover the outline less the holes: {covered} {wanted}");
    }
}

#[test]
fn mass_properties_are_exact() {
    // a sphere counted from its edges alone: no triangles, ten digits
    let m = Shape::sphere(2.0).translate(1.0, 2.0, 3.0).realize().unwrap().mass();
    assert!((m.volume - 32.0 / 3.0 * PI).abs() < 1e-9 && (m.area - 16.0 * PI).abs() < 1e-9);
    assert!(m.centroid.dist(v3(1.0, 2.0, 3.0)) < 1e-9);
    // the centroid of a half ball is three eighths of the radius from the flat side
    let half = (Shape::sphere(2.0) - Shape::cuboid(10.0, 10.0, 10.0).translate(-5.0, -5.0, -10.0)).realize().unwrap().mass();
    assert!(half.centroid.dist(v3(0.0, 0.0, 0.75)) < 1e-9, "{:?}", half.centroid);
}

#[test]
fn step_file_says_what_the_solid_is() {
    let solid = part();
    let step = solid.step("part");
    let count = |word: &str| step.matches(&format!("= {word}(")).count();
    assert!(step.starts_with("ISO-10303-21;") && step.trim_end().ends_with("END-ISO-10303-21;"));
    assert_eq!(count("ADVANCED_FACE"), solid.faces.len());
    assert_eq!(count("EDGE_CURVE"), solid.edges.len());
    assert_eq!(count("VERTEX_POINT"), solid.verts.len());
    assert_eq!(count("ORIENTED_EDGE"), 2 * solid.edges.len(), "every edge is used once each way");
    assert_eq!(count("CYLINDRICAL_SURFACE"), 2);
    assert_eq!(count("SPHERICAL_SURFACE"), solid.faces.iter().filter(|f| f.surf.name() == "sphere").count());
    assert_eq!(count("MANIFOLD_SOLID_BREP"), 1);
    assert_eq!(step, solid.step("part"), "the same solid always gives the same file");
    // every reference points at a record that exists
    let records = step.lines().filter(|l| l.starts_with('#')).count();
    for reference in step.split('#').skip(1).filter_map(|s| s.split(|c: char| !c.is_ascii_digit()).next()?.parse::<usize>().ok()) {
        assert!(reference >= 1 && reference <= records);
    }
    // a cavity is written as a void of its solid, and two lumps as two solids
    let hollow = (Shape::cuboid(4.0, 4.0, 4.0) - Shape::sphere(1.0).translate(2.0, 2.0, 2.0)).realize().unwrap().step("hollow");
    assert!(hollow.contains("BREP_WITH_VOIDS") && hollow.contains("ORIENTED_CLOSED_SHELL"));
    let two = (Shape::cuboid(1.0, 1.0, 1.0) + Shape::sphere(0.7).translate(3.0, 0.0, 0.0)).realize().unwrap().step("two");
    assert_eq!(two.matches("= MANIFOLD_SOLID_BREP(").count(), 2);
}

#[test]
fn recipes_are_lazy_and_remembered() {
    // building a recipe computes nothing, so even an impossible one can be built
    let impossible = Shape::cuboid(1.0, 1.0, 1.0) - Shape::extrude(Profile::rect(1.0, 1.0), -5.0);
    assert!(impossible.realize().is_err());
    // moving twice is moving once
    let a = Shape::cylinder(1.0, 2.0).translate(1.0, 0.0, 0.0).rotate(V3::Z, 90.0).translate(0.0, 0.0, 5.0);
    assert!(a.realize().unwrap().mass().centroid.dist(v3(0.0, 1.0, 6.0)) < 1e-9);
    assert!(a.contains(v3(0.0, 1.0, 6.0)) && !a.contains(v3(1.0, 0.0, 6.0)));
}

/// The referee must notice a solid that is not the recipe's, whichever way it is wrong: too little as well as too much.
#[test]
fn the_referee_sees_what_is_missing() {
    let (block, ball) = (Shape::cuboid(2.0, 2.0, 2.0), Shape::sphere(1.0).translate(4.0, 1.0, 1.0));
    let (both, apart) = (&block + &ball, (&block + &ball).realize().unwrap());
    assert_eq!(both.differs(&apart, 2000), 0, "the right solid");
    assert!(both.differs(&Solid::default(), 2000) > 0, "nothing at all");
    assert!(both.differs(&block.realize().unwrap(), 2000) > 0, "one part of two is missing");
    assert!(block.differs(&apart, 2000) > 0, "a part that should not be there");
    let lens = &block & Shape::sphere(1.0).translate(2.0, 1.0, 1.0);
    assert_eq!(lens.verify(2000), Ok(0));
    assert!(lens.differs(&Solid::default(), 2000) > 0, "an intersection that came out empty");
}

/// A plane cuts a cap off a sphere, in forty directions. Where the circle it cuts passes close to a pole, the face's
/// angle around the axis changes fast along the edge, and quadrature at fixed points loses digits there.
#[test]
fn volume_is_exact_near_a_pole() {
    let mut x = 7u64;
    let mut r = || {
        x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (x >> 11) as f64 / (1u64 << 53) as f64
    };
    for h in [0.3, 0.05, 0.01] {
        for _ in 0..40 {
            let (axis, turn) = (v3(r() - 0.5, r() - 0.5, r() - 0.5), 360.0 * r());
            let beyond = Shape::cuboid(4.0, 4.0, 4.0).translate(-2.0, -2.0, 1.0 - h).rotate(axis, turn);
            let want = 4.0 / 3.0 * PI - PI * h * h * (3.0 - h) / 3.0;
            let got = (Shape::sphere(1.0) - beyond).realize().unwrap().mass().volume;
            assert!((got - want).abs() < 1e-10 * want, "cap {h} cut along {axis:?} by {turn}: volume {got}, want {want}");
        }
    }
}
