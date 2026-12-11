//! Benchmarks on drilled plates. Each is run five times and the fastest time is reported: other work on the
//! machine can only make a run slower.
//!
//!     cargo run --release --example bench drill [n...]     a plate drilled with n × n holes, one boolean at a time
//!     cargo run --release --example bench pair [n...]      the union of two drilled plates, in a single boolean
//!
//! Drilling cuts a growing solid with a small one. The pair is one boolean between two large solids, which is where
//! trying every edge of one against every face of the other costs the product of their sizes.
use monogon::*;
use std::time::Instant;

fn plate(n: usize) -> Shape {
    let mut part = Shape::cuboid(10.0 * n as f64, 10.0 * n as f64, 5.0);
    for i in 0..n {
        for j in 0..n {
            part = part - Shape::cylinder(3.0, 7.0).translate(10.0 * i as f64 + 5.0, 10.0 * j as f64 + 5.0, -1.0);
        }
    }
    part
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let pair = args.first().is_some_and(|a| a == "pair");
    let sizes: Vec<usize> = args.iter().filter_map(|s| s.parse().ok()).collect();
    for n in if sizes.is_empty() { vec![4, 8, 12] } else { sizes } {
        let (a, b) = (plate(n), plate(n).translate(5.0, 5.0, 2.5));
        if pair {
            // build both plates first, so that only the one boolean between them is timed
            let (Ok(_), Ok(_)) = (a.realize(), b.realize()) else { return println!("{n:3} x {n:<3} plates refused") };
        }
        let (mut took, mut out, mut recipe) = (f64::MAX, Err(String::new()), plate(0));
        for _ in 0..5 {
            // a new recipe each time: a shape remembers what it came to, and the plates themselves are built already
            let shape = if pair { &a + &b } else { plate(n) };
            let start = Instant::now();
            out = shape.realize();
            took = took.min(start.elapsed().as_secs_f64());
            recipe = shape;
        }
        match out {
            Ok(solid) => {
                let what = if pair { "pair" } else { "drill" };
                let (faces, genus, wrong) = (solid.faces.len(), solid.check().map(|t| t.genus), recipe.differs(&solid, 2000));
                println!("{what} {n:3} x {n:<3}: {faces:5} faces, genus {genus:?}, wrong at {wrong} of 2000 points, {took:8.3} s");
            }
            Err(e) => println!("{n:3} x {n:<3} refused: {e}"),
        }
    }
}
