//! A fuzzer: random pairs of primitives under all three booleans, each result tested against its recipe.
//!
//!     cargo run --release --example fuzz [pairs] [seed] [grid | chain | sloppy]
//!
//! With `grid`, sizes, positions and turns are round numbers, so that faces coincide, edges cross edges and
//! surfaces touch. With `chain`, each trial folds four primitives together with random operations, so that
//! booleans work on the results of booleans, as they do in real parts. With `sloppy`, every vertex of the first
//! solid is moved by up to 1e-5, as in a model from another system, and the kernel is left to fit tolerances to
//! it. A boolean may be refused (the kernel says it cannot do it); it must never be wrong.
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

    fn shape(&mut self, grid: bool) -> (String, Shape) {
        let snap = |x: f64| if grid { (2.0 * x).round() / 2.0 } else { x };
        let [a, b, c] = [0, 1, 2].map(|_| snap(self.between(0.6, 2.5)).max(0.5));
        let (name, shape) = match (self.next() * 6.0) as usize {
            0 => (format!("(box {a} {b} {c})"), Shape::cuboid(a, b, c)),
            1 => (format!("(cylinder {a} {b})"), Shape::cylinder(a, b)),
            2 => (format!("(sphere {a})"), Shape::sphere(a)),
            3 => (format!("(cone {a} 0 {b})"), Shape::cone(a, 0.0, b)),
            4 => (format!("(cone {} {a} {c})", a + b), Shape::cone(a + b, a, c)),
            _ => (format!("(torus {} {})", a + b, 0.5 * a), Shape::torus(a + b, 0.5 * a)),
        };
        let axis = if grid {
            [V3::X, V3::Y, V3::Z][(self.next() * 3.0) as usize % 3]
        } else {
            v3(self.between(-1.0, 1.0), self.between(-1.0, 1.0), self.between(-1.0, 1.0))
        };
        let turn = if grid { 90.0 * (self.next() * 4.0).floor() } else { self.between(0.0, 360.0) };
        let reach = if grid { 2.0 } else { 1.5 };
        let [x, y, z] = [0, 1, 2].map(|_| snap(self.between(-reach, reach)));
        (format!("(move {x} {y} {z} (rotate {} {} {} {turn} {name}))", axis.x, axis.y, axis.z), shape.rotate(axis, turn).translate(x, y, z))
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let pairs: usize = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(100);
    let seed: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(1);
    let grid = args.get(3).is_some_and(|m| m == "grid");
    let (mut rng, mut done, mut refused, mut wrong) = (Rng(seed), 0, 0, 0);
    if args.get(3).is_some_and(|m| m == "sloppy") {
        for _ in 0..pairs {
            let ((name_a, a), (name_b, b)) = (rng.shape(false), rng.shape(false));
            let (Ok(mut solid), Ok(other)) = (a.realize(), b.realize()) else { continue };
            for p in &mut solid.verts {
                *p = *p + v3(rng.between(-1.0, 1.0), rng.between(-1.0, 1.0), rng.between(-1.0, 1.0)) * 1e-5;
            }
            solid.fit_tolerances();
            for (op, kind, recipe) in [("+", BoolOp::Union, &a + &b), ("-", BoolOp::Difference, &a - &b), ("&", BoolOp::Intersection, &a & &b)] {
                match boolean(&solid, &other, kind) {
                    Ok(out) if recipe.differs(&out, 300) == 0 => done += 1,
                    Ok(out) => {
                        wrong += 1;
                        println!("WRONG at {} of 300 points: sloppy ({op} {name_a} {name_b})", recipe.differs(&out, 300));
                    }
                    Err(e) => {
                        refused += 1;
                        println!("refused ({e}): sloppy ({op} {name_a} {name_b})");
                    }
                }
            }
        }
        return println!("{} booleans: {done} right, {refused} refused, {wrong} wrong", 3 * pairs);
    }
    if args.get(3).is_some_and(|m| m == "chain") {
        for _ in 0..pairs {
            let (mut name, mut shape) = rng.shape(false);
            for _ in 0..3 {
                let ((next_name, next), pick) = (rng.shape(false), (rng.next() * 3.0) as usize);
                let op = ["+", "-", "&"][pick.min(2)];
                shape = match op {
                    "+" => &shape + &next,
                    "-" => &shape - &next,
                    _ => &shape & &next,
                };
                name = format!("({op} {name} {next_name})");
            }
            match shape.verify(300) {
                Ok(0) => done += 1,
                Ok(n) => {
                    wrong += 1;
                    println!("WRONG at {n} of 300 points: {name}");
                }
                Err(e) => {
                    refused += 1;
                    println!("refused ({e}): {name}");
                }
            }
        }
        return println!("{pairs} chains: {done} right, {refused} refused, {wrong} wrong");
    }
    for _ in 0..pairs {
        let ((name_a, a), (name_b, b)) = (rng.shape(grid), rng.shape(grid));
        for (op, shape) in [("+", &a + &b), ("-", &a - &b), ("&", &a & &b)] {
            match shape.verify(300) {
                Ok(0) => done += 1,
                Ok(n) => {
                    wrong += 1;
                    println!("WRONG at {n} of 300 points: ({op} {name_a} {name_b})");
                }
                Err(e) => {
                    refused += 1;
                    println!("refused ({e}): ({op} {name_a} {name_b})");
                }
            }
        }
    }
    println!("{} booleans: {done} right, {refused} refused, {wrong} wrong", 3 * pairs);
}
