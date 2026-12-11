//! Vectors and frames: all the linear algebra the kernel needs.
use std::ops::{Add, Mul, Neg, Sub};

/// Two points closer than this are the same point, and a point this close to a surface lies on it.
pub const TOL: f64 = 1e-7;

/// A point in a sketch, or in the (u, v) parameter plane of a surface.
pub type P2 = [f64; 2];

/// A point or a direction in space.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct V3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

pub const fn v3(x: f64, y: f64, z: f64) -> V3 {
    V3 { x, y, z }
}

impl Add for V3 {
    type Output = V3;
    fn add(self, o: V3) -> V3 {
        v3(self.x + o.x, self.y + o.y, self.z + o.z)
    }
}

impl Sub for V3 {
    type Output = V3;
    fn sub(self, o: V3) -> V3 {
        v3(self.x - o.x, self.y - o.y, self.z - o.z)
    }
}

impl Mul<f64> for V3 {
    type Output = V3;
    fn mul(self, k: f64) -> V3 {
        v3(self.x * k, self.y * k, self.z * k)
    }
}

impl Neg for V3 {
    type Output = V3;
    fn neg(self) -> V3 {
        self * -1.0
    }
}

impl V3 {
    pub const ZERO: V3 = v3(0.0, 0.0, 0.0);
    pub const X: V3 = v3(1.0, 0.0, 0.0);
    pub const Y: V3 = v3(0.0, 1.0, 0.0);
    pub const Z: V3 = v3(0.0, 0.0, 1.0);

    pub fn dot(self, o: V3) -> f64 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }

    pub fn cross(self, o: V3) -> V3 {
        v3(self.y * o.z - self.z * o.y, self.z * o.x - self.x * o.z, self.x * o.y - self.y * o.x)
    }

    pub fn len(self) -> f64 {
        self.dot(self).sqrt()
    }

    pub fn dist(self, o: V3) -> f64 {
        (self - o).len()
    }

    /// The same direction at length one. The zero vector stays zero.
    pub fn unit(self) -> V3 {
        if self.len() > 0.0 { self * (1.0 / self.len()) } else { self }
    }

    pub fn lerp(self, o: V3, t: f64) -> V3 {
        self + (o - self) * t
    }

    /// The smallest and the largest of each coordinate: the corners of a bounding box.
    pub fn min(self, o: V3) -> V3 {
        v3(self.x.min(o.x), self.y.min(o.y), self.z.min(o.z))
    }

    pub fn max(self, o: V3) -> V3 {
        v3(self.x.max(o.x), self.y.max(o.y), self.z.max(o.z))
    }
}

/// Three perpendicular unit axes at a point. A frame places geometry (a circle lies in the xy plane of its frame),
/// and it is also how things move: `frame.point(p)` carries p from the frame's coordinates into the world's, so a
/// frame is a rigid motion.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub o: V3,
    pub x: V3,
    pub y: V3,
    pub z: V3,
}

impl Frame {
    pub const WORLD: Frame = Frame { o: V3::ZERO, x: V3::X, y: V3::Y, z: V3::Z };

    /// The frame at `o` with the given z axis, and its x axis leaning toward `toward` as far as z allows.
    pub fn new(o: V3, z: V3, toward: V3) -> Frame {
        let z = z.unit();
        let mut x = toward - z * toward.dot(z);
        if x.len() < 1e-9 * toward.len().max(1.0) {
            x = z.cross(if z.x.abs() < 0.9 { V3::X } else { V3::Y }); // `toward` is no help: any perpendicular will do
        }
        Frame { o, x: x.unit(), y: z.cross(x.unit()), z }
    }

    /// The motion that slides everything by d.
    pub fn shift(d: V3) -> Frame {
        Frame { o: d, ..Frame::WORLD }
    }

    /// The motion that turns everything by `angle` radians around an axis through the origin (Rodrigues' formula).
    pub fn turn(axis: V3, angle: f64) -> Frame {
        let (k, (s, c)) = (axis.unit(), angle.sin_cos());
        let rot = |v: V3| v * c + k.cross(v) * s + k * (k.dot(v) * (1.0 - c));
        Frame { o: V3::ZERO, x: rot(V3::X), y: rot(V3::Y), z: rot(V3::Z) }
    }

    /// A direction given in this frame's coordinates, in world coordinates.
    pub fn vec(&self, v: V3) -> V3 {
        self.x * v.x + self.y * v.y + self.z * v.z
    }

    /// A point given in this frame's coordinates, in world coordinates.
    pub fn point(&self, p: V3) -> V3 {
        self.o + self.vec(p)
    }

    /// A world point in this frame's coordinates: the inverse of `point`.
    pub fn local(&self, p: V3) -> V3 {
        v3((p - self.o).dot(self.x), (p - self.o).dot(self.y), (p - self.o).dot(self.z))
    }

    /// Frame `f` carried along by this motion. Applying the result is the same as applying f, then this.
    pub fn frame(&self, f: &Frame) -> Frame {
        Frame { o: self.point(f.o), x: self.vec(f.x), y: self.vec(f.y), z: self.vec(f.z) }
    }
}

/// Signed area of a polygon: positive when it runs counter-clockwise.
pub fn area(poly: &[P2]) -> f64 {
    (0..poly.len()).map(|i| (poly[i], poly[(i + 1) % poly.len()])).map(|(a, b)| 0.5 * (a[0] * b[1] - b[0] * a[1])).sum()
}

/// The even-odd rule: p is inside a polygon when a ray from p to the right crosses the outline an odd number of times.
pub fn inside(poly: &[P2], p: P2) -> bool {
    let mut odd = false;
    for (i, a) in poly.iter().enumerate() {
        let b = poly[(i + 1) % poly.len()];
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]) {
            odd = !odd;
        }
    }
    odd
}
