//! Random pairs of primitives under all three booleans, each result tested against its recipe.
//! (`cargo run --release --example fuzz 1000 7` runs the same thing for as long as you like.)
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use monogon::*;

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }

    fn between(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.next()
    }

    /// A random primitive, somewhere near the origin. On the grid, sizes, positions and turns are round numbers,
    /// which makes faces coincide, edges cross edges, and surfaces touch: everything a kernel finds hard.
    fn shape(&mut self, grid: bool) -> Shape {
        let snap = |x: f64| if grid { (2.0 * x).round() / 2.0 } else { x };
        let [a, b, c] = [0, 1, 2].map(|_| snap(self.between(0.6, 2.5)).max(0.5));
        let shape = match (self.next() * 6.0) as usize {
            0 => Shape::cuboid(a, b, c),
            1 => Shape::cylinder(a, b),
            2 => Shape::sphere(a),
            3 => Shape::cone(a, 0.0, b),
            4 => Shape::cone(a + b, a, c),
            _ => Shape::torus(a + b, 0.5 * a),
        };
        let axis = if grid {
            [V3::X, V3::Y, V3::Z][(self.next() * 3.0) as usize % 3]
        } else {
            v3(self.between(-1.0, 1.0), self.between(-1.0, 1.0), self.between(-1.0, 1.0))
        };
        let turn = if grid { 90.0 * (self.next() * 4.0).floor() } else { self.between(0.0, 360.0) };
        let reach = if grid { 2.0 } else { 1.5 };
        shape.rotate(axis, turn).translate(snap(self.between(-reach, reach)), snap(self.between(-reach, reach)), snap(self.between(-reach, reach)))
    }
}

/// Run `count` pairs through union, difference and intersection. Returns how many booleans were refused.
/// A boolean may be refused (the kernel says it cannot do it), but it may never return a wrong solid.
fn run(seed: u64, count: usize, grid: bool) -> usize {
    let (mut rng, mut refused) = (Rng(seed), 0);
    for i in 0..count {
        let (a, b) = (rng.shape(grid), rng.shape(grid));
        let volume = |s: &Shape| s.realize().map(|solid| solid.mass().volume);
        let (va, vb) = (volume(&a).unwrap(), volume(&b).unwrap());
        let results = [&a + &b, &a - &b, &a & &b].map(|shape| match shape.verify(300) {
            Ok(wrong) => {
                assert_eq!(wrong, 0, "pair {i} of seed {seed}: the solid disagrees with its recipe");
                volume(&shape).ok()
            }
            Err(_) => None,
        });
        refused += results.iter().filter(|r| r.is_none()).count();
        if let [Some(either), Some(minus), Some(both)] = results {
            let slack = 1e-6 * (1.0 + va + vb);
            assert!((either + both - va - vb).abs() < slack && (minus + both - va).abs() < slack, "pair {i} of seed {seed}: volumes do not add up");
        }
    }
    refused
}

#[test]
fn shapes_in_no_special_position() {
    assert_eq!(run(11, 40, false), 0, "every boolean of two shapes in general position should succeed");
}

#[test]
fn shapes_on_a_grid() {
    let refused = run(12, 60, true);
    println!("{refused} of 180 booleans refused");
    assert!(refused <= 18, "too many booleans refused: {refused} of 180");
}
