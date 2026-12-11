//! The front end: a shape is a recipe, built lazily and evaluated two ways.
use crate::{boolean::*, math::*, sweep::*, topo::Solid};
use std::borrow::Borrow;
use std::cell::OnceCell;
use std::f64::consts::TAU;
use std::ops::{Add, BitAnd, Sub};
use std::rc::Rc;

/// The steps a recipe is made of: two ways to make a solid, one to move it, one to combine two.
pub enum Op {
    Extrude(Profile, f64),
    Revolve(Profile, f64),
    Move(Frame, Shape),
    Bool(BoolOp, Shape, Shape),
}

/// A shape is a recipe, not a result: a small tree of sweeps, moves and booleans. Building one computes nothing.
/// `realize` evaluates it into an exact boundary representation, once, and remembers the answer.
#[derive(Clone)]
pub struct Shape(Rc<(Op, OnceCell<Result<Solid, String>>)>);

impl Shape {
    fn new(op: Op) -> Shape {
        Shape(Rc::new((op, OnceCell::new())))
    }

    /// A profile in the xy plane pushed up the z axis.
    pub fn extrude(profile: Profile, height: f64) -> Shape {
        Shape::new(Op::Extrude(profile, height))
    }

    /// A profile of (radius, height) points spun around the z axis by an angle in radians.
    pub fn revolve(profile: Profile, angle: f64) -> Shape {
        Shape::new(Op::Revolve(profile, angle))
    }

    // The usual primitives are all sweeps.

    pub fn cuboid(x: f64, y: f64, z: f64) -> Shape {
        Shape::extrude(Profile::rect(x, y), z)
    }

    pub fn cylinder(r: f64, h: f64) -> Shape {
        Shape::extrude(Profile::circle(r), h)
    }

    /// A cone from radius r0 at the bottom to r1 at height h (r1 = 0 gives it a point).
    pub fn cone(r0: f64, r1: f64, h: f64) -> Shape {
        let top: &[P2] = if r1 > TOL { &[[r1, h], [0.0, h]] } else { &[[0.0, h]] };
        Shape::revolve(Profile::polygon(&[&[[0.0, 0.0], [r0, 0.0]], top].concat()), TAU)
    }

    pub fn sphere(r: f64) -> Shape {
        Shape::revolve(Profile(vec![([0.0, -r], 1.0), ([0.0, r], 0.0)]), TAU)
    }

    /// A ring of radius `big` with a tube of radius `small`.
    pub fn torus(big: f64, small: f64) -> Shape {
        Shape::revolve(Profile(vec![([big + small, 0.0], 1.0), ([big - small, 0.0], 1.0)]), TAU)
    }

    /// The shape carried along by a motion. Two moves in a row fold into one.
    pub fn moved(&self, m: Frame) -> Shape {
        match &self.0.0 {
            Op::Move(inner, shape) => Shape::new(Op::Move(m.frame(inner), shape.clone())),
            _ => Shape::new(Op::Move(m, self.clone())),
        }
    }

    pub fn translate(&self, x: f64, y: f64, z: f64) -> Shape {
        self.moved(Frame::shift(v3(x, y, z)))
    }

    /// Turned by an angle in degrees around an axis through the origin.
    pub fn rotate(&self, axis: V3, degrees: f64) -> Shape {
        self.moved(Frame::turn(axis, degrees.to_radians()))
    }

    /// Follow the recipe: the exact boundary of the shape.
    pub fn realize(&self) -> Result<Solid, String> {
        let build = || match &self.0.0 {
            Op::Extrude(profile, h) => extrude(profile, &Frame::WORLD, *h),
            Op::Revolve(profile, angle) => revolve(profile, &Frame::WORLD, *angle),
            Op::Move(m, shape) => Ok(shape.realize()?.moved(m)),
            Op::Bool(op, a, b) => boolean(&a.realize()?, &b.realize()?, *op),
        };
        self.0.1.get_or_init(build).clone()
    }

    /// Is p inside the shape? Answered straight from the recipe, with no boundary in sight. It is a few obviously
    /// correct lines, which makes it the reference the rest of the kernel is tested against.
    pub fn contains(&self, p: V3) -> bool {
        match &self.0.0 {
            Op::Extrude(profile, h) => (0.0..=*h).contains(&p.z) && profile.contains([p.x, p.y]),
            Op::Revolve(profile, angle) => p.y.atan2(p.x).rem_euclid(TAU) <= *angle && profile.contains([p.x.hypot(p.y), p.z]),
            Op::Move(m, shape) => shape.contains(m.local(p)),
            Op::Bool(BoolOp::Union, a, b) => a.contains(p) || b.contains(p),
            Op::Bool(BoolOp::Difference, a, b) => a.contains(p) && !b.contains(p),
            Op::Bool(BoolOp::Intersection, a, b) => a.contains(p) && b.contains(p),
        }
    }

    /// A box that holds the whole shape, read off the recipe like `contains`: a sweep reaches as far as its outline,
    /// a move carries the corners of the box along, and a boolean is within what its two parts allow.
    pub fn bounds(&self) -> (V3, V3) {
        match &self.0.0 {
            Op::Extrude(profile, h) => {
                let (lo, hi) = profile.bounds();
                (v3(lo[0], lo[1], 0.0), v3(hi[0], hi[1], *h))
            }
            Op::Revolve(profile, _) => {
                let (lo, hi) = profile.bounds();
                (v3(-hi[0], -hi[0], lo[1]), v3(hi[0], hi[0], hi[1]))
            }
            Op::Move(m, shape) => {
                let (lo, hi) = shape.bounds();
                let corner = |i: usize| m.point(v3([lo.x, hi.x][i & 1], [lo.y, hi.y][i >> 1 & 1], [lo.z, hi.z][i >> 2]));
                (1..8).map(corner).fold((corner(0), corner(0)), |(lo, hi), p| (lo.min(p), hi.max(p)))
            }
            Op::Bool(op, a, b) => {
                let ((la, ha), (lb, hb)) = (a.bounds(), b.bounds());
                match op {
                    BoolOp::Union => (la.min(lb), ha.max(hb)),
                    BoolOp::Difference => (la, ha),
                    BoolOp::Intersection => (la.max(lb), ha.min(hb)),
                }
            }
        }
    }

    /// Realize the shape and test the result against the recipe at n random points. Returns how many disagree:
    /// anything but zero means the kernel got it wrong.
    pub fn verify(&self, n: usize) -> Result<usize, String> {
        Ok(self.differs(&self.realize()?, n))
    }

    /// At how many of n random points does a solid disagree with the recipe about what is inside?
    ///
    /// The points are spread over a box that holds both. The recipe's box, so that nothing it asks for can be
    /// missing unseen: a solid that came out empty has no box of its own to look in. And the solid's box, so that
    /// nothing can be there that should not be. The box gets a margin, because two solids that only touch share
    /// a box with no thickness, and a point exactly on a boundary belongs to both sides.
    pub fn differs(&self, solid: &Solid, n: usize) -> usize {
        let (regs, (in_lo, in_hi), (at_lo, at_hi)) = (solid.regions(), self.bounds(), solid.bbox());
        let (lo, hi, mut seed) = (in_lo.min(at_lo), in_hi.max(at_hi), 0x9E37_79B9_7F4A_7C15_u64);
        let margin = v3(1.0, 1.0, 1.0) * (0.05 * lo.dist(hi) + 1e-3);
        let (lo, hi) = (lo - margin, hi + margin);
        let mut random = || {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (seed >> 11) as f64 / (1u64 << 53) as f64
        };
        let mut wrong = 0;
        for _ in 0..n {
            let p = v3(lo.x + (hi.x - lo.x) * random(), lo.y + (hi.y - lo.y) * random(), lo.z + (hi.z - lo.z) * random());
            // (a point within tolerance of a surface is on it, and the two sides may each call that their own way)
            let clear = solid.faces.iter().all(|f| f.surf.sdf(p).abs() > TOL);
            wrong += (clear && solid.inside(&regs, p) != self.contains(p)) as usize;
        }
        wrong
    }
}

// `a + b` is the union, `a - b` the difference and `a & b` the intersection, for shapes or references to shapes.
macro_rules! operator {
    ($($trait:ident $method:ident $op:ident),*) => {$(
        impl<T: Borrow<Shape>> $trait<T> for Shape {
            type Output = Shape;
            fn $method(self, other: T) -> Shape {
                Shape::new(Op::Bool(BoolOp::$op, self, other.borrow().clone()))
            }
        }
        impl<T: Borrow<Shape>> $trait<T> for &Shape {
            type Output = Shape;
            fn $method(self, other: T) -> Shape {
                Shape::new(Op::Bool(BoolOp::$op, self.clone(), other.borrow().clone()))
            }
        }
    )*};
}
operator!(Add add Union, Sub sub Difference, BitAnd bitand Intersection);
