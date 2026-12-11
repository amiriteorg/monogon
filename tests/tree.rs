//! The box tree must find exactly what looking at every box finds.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use monogon::tree::*;
use monogon::*;

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }

    fn point(&mut self, reach: f64) -> V3 {
        v3(reach * (2.0 * self.next() - 1.0), reach * (2.0 * self.next() - 1.0), reach * (2.0 * self.next() - 1.0))
    }

    /// A box somewhere in a cube of side 20, between nothing and 3 on a side; some are flat, as a plane face's are.
    fn bounds(&mut self) -> Bounds {
        let (lo, mut size) = (self.point(10.0), self.point(1.5) + v3(1.5, 1.5, 1.5));
        if self.next() < 0.2 {
            size.z = 0.0;
        }
        (lo, lo + size)
    }
}

/// Does the segment from p to p + d * far pass through the box? The same slab test the tree makes, so the test below
/// checks that the tree prunes nothing it should find; `rays_along_an_axis` checks the slab test itself.
fn crosses(p: V3, d: V3, far: f64, (lo, hi): Bounds) -> bool {
    let (mut t0, mut t1) = (0.0f64, far);
    for (p, d, lo, hi) in [(p.x, d.x, lo.x, hi.x), (p.y, d.y, lo.y, hi.y), (p.z, d.z, lo.z, hi.z)] {
        if d == 0.0 {
            if p < lo || p > hi {
                return false;
            }
        } else {
            let (a, b) = ((lo - p) / d, (hi - p) / d);
            (t0, t1) = (t0.max(a.min(b)), t1.min(a.max(b)));
        }
    }
    t0 <= t1
}

#[test]
fn finds_what_a_search_of_every_box_finds() {
    let mut rng = Rng(5);
    for count in [0, 1, 3, 4, 5, 17, 200, 1000] {
        let boxes: Vec<Bounds> = (0..count).map(|_| rng.bounds()).collect();
        let tree = Tree::new(boxes.clone());
        for _ in 0..200 {
            let query = rng.bounds();
            let want: Vec<usize> = (0..count).filter(|&i| overlap(boxes[i], query)).collect();
            assert_eq!(tree.overlapping(query), want, "boxes overlapping {query:?} among {count}");
            let (p, d) = (rng.point(12.0), rng.point(1.0).unit());
            let far = 30.0 * rng.next();
            let want: Vec<usize> = (0..count).filter(|&i| crosses(p, d, far, boxes[i])).collect();
            assert_eq!(tree.along(p, d, far), want, "boxes along {p:?} + t {d:?} among {count}");
        }
    }
}

#[test]
fn rays_along_an_axis() {
    // A ray with a zero component runs inside or outside a slab for its whole length.
    let boxes = vec![(v3(0.0, 0.0, 0.0), v3(1.0, 1.0, 1.0)), (v3(2.0, 0.0, 0.0), v3(3.0, 1.0, 0.0))];
    let tree = Tree::new(boxes);
    assert_eq!(tree.along(v3(-1.0, 0.5, 0.5), V3::X, 10.0), vec![0]);
    assert_eq!(tree.along(v3(-1.0, 0.5, 0.0), V3::X, 10.0), vec![0, 1], "a flat box is crossed along its plane");
    assert_eq!(tree.along(v3(-1.0, 0.5, 0.0), V3::X, 3.5), vec![0, 1], "a segment that reaches x = 2.5");
    assert_eq!(tree.along(v3(-1.0, 0.5, 0.0), V3::X, 2.5), vec![0], "a segment that stops at x = 1.5");
    assert!(tree.along(v3(-1.0, 0.5, 0.0), V3::X, 0.5).is_empty(), "a segment that stops before x = 0");
    assert!(tree.along(v3(-1.0, 2.0, 0.5), V3::X, 10.0).is_empty());
}
