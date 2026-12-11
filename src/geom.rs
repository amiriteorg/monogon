//! Geometry: the curves that edges lie on and the surfaces that faces lie on.
use crate::math::*;
use std::f64::consts::TAU;

/// A curve p(t).
#[derive(Clone, Debug)]
pub enum Curve {
    /// p(t) = origin + t * direction. The direction has length one, so t measures distance.
    Line(V3, V3),
    /// p(t) = centre + r (cos t * x + sin t * y) in the xy plane of a frame, t in radians.
    Circle(Frame, f64),
    /// The curve where two surfaces cross, when it is neither a line nor a circle (two cylinders meet in a quartic).
    /// The points are only a ruler for the parameter: t = 3.25 is a quarter of the way from point 3 to point 4.
    /// The curve itself is exact, because every evaluation is pulled back onto both surfaces.
    Isect(Vec<V3>, Surface, Surface),
}

/// A surface p(u, v). Three formulas give the five surfaces that sweeping lines and arcs can produce.
#[derive(Clone, Copy, Debug)]
pub enum Surface {
    /// p(u, v) = origin + u * x + v * y: the xy plane of a frame. Its normal is the frame's z.
    Plane(Frame),
    /// A line spun around the frame's z axis: radius r at height 0, widening by tan(a) per unit of height.
    /// p(u, v) = origin + (r + v tan a)(cos u * x + sin u * y) + v * z. With a = 0 this is a cylinder.
    Cone(Frame, f64, f64),
    /// A circle of radius r spun around the frame's z axis at distance R from it.
    /// p(u, v) = origin + (R + r cos v)(cos u * x + sin u * y) + r sin v * z. With R = 0 this is a sphere.
    Torus(Frame, f64, f64),
}

impl Curve {
    /// The chord of an intersection curve that parameter t falls on: its start, its vector, and how far along it.
    fn chord(pts: &[V3], t: f64) -> (V3, V3, f64) {
        let n = pts.len() - 1;
        let t = if pts[0] == pts[n] { t.rem_euclid(n as f64) } else { t.clamp(0.0, n as f64) };
        let i = (t as usize).min(n - 1);
        (pts[i], pts[i + 1] - pts[i], t - i as f64)
    }

    pub fn eval(&self, t: f64) -> V3 {
        match self {
            Curve::Line(o, d) => *o + *d * t,
            Curve::Circle(f, r) => f.point(v3(r * t.cos(), r * t.sin(), 0.0)),
            Curve::Isect(pts, a, b) => {
                let (p, c, s) = Curve::chord(pts, t);
                refine(p + c * s, c.unit(), a, b).unwrap_or(p + c * s)
            }
        }
    }

    /// The velocity dp/dt.
    pub fn deriv(&self, t: f64) -> V3 {
        match self {
            Curve::Line(_, d) => *d,
            Curve::Circle(f, r) => f.vec(v3(-r * t.sin(), r * t.cos(), 0.0)),
            Curve::Isect(pts, a, b) => {
                // The curve runs along the cross product of the two normals, fast enough to keep up with its chord.
                let (p, c) = (self.eval(t), Curve::chord(pts, t).1);
                let along = a.normal(p).cross(b.normal(p));
                along * (c.dot(c) / along.dot(c))
            }
        }
    }

    /// The parameter of the point of the curve nearest to p.
    pub fn param(&self, p: V3) -> f64 {
        match self {
            Curve::Line(o, d) => (p - *o).dot(*d),
            Curve::Circle(f, _) => f.local(p).y.atan2(f.local(p).x),
            Curve::Isect(pts, ..) => {
                let mut best = (f64::MAX, 0.0);
                for (i, w) in pts.windows(2).enumerate() {
                    let c = w[1] - w[0];
                    let s = ((p - w[0]).dot(c) / c.dot(c)).clamp(0.0, 1.0);
                    if p.dist(w[0] + c * s) < best.0 {
                        best = (p.dist(w[0] + c * s), i as f64 + s);
                    }
                }
                best.1
            }
        }
    }

    /// How much parameter it takes for the curve to come back to where it started, if it ever does.
    pub fn period(&self) -> Option<f64> {
        match self {
            Curve::Line(..) => None,
            Curve::Circle(..) => Some(TAU),
            Curve::Isect(pts, ..) => (pts[0] == pts[pts.len() - 1]).then_some((pts.len() - 1) as f64),
        }
    }

    /// An upper bound on the speed |dp/dt|: the curve cannot travel further than this per unit of parameter.
    pub fn speed(&self) -> f64 {
        match self {
            Curve::Line(..) => 1.0,
            Curve::Circle(_, r) => *r,
            Curve::Isect(pts, ..) => 1.5 * pts.windows(2).map(|w| w[0].dist(w[1])).fold(0.0, f64::max),
        }
    }

    pub fn moved(&self, m: &Frame) -> Curve {
        match self {
            Curve::Line(o, d) => Curve::Line(m.point(*o), m.vec(*d)),
            Curve::Circle(f, r) => Curve::Circle(m.frame(f), *r),
            Curve::Isect(pts, a, b) => Curve::Isect(pts.iter().map(|&p| m.point(p)).collect(), a.moved(m), b.moved(m)),
        }
    }
}

/// Pull q onto the curve where surfaces a and b cross, moving only within the plane through q with normal d.
/// Newton's method on three linear equations (land on a, land on b, stay in the plane), solved by Cramer's rule.
pub fn refine(mut q: V3, d: V3, a: &Surface, b: &Surface) -> Option<V3> {
    for _ in 0..30 {
        let (fa, fb, na, nb) = (a.sdf(q), b.sdf(q), a.normal(q), b.normal(q));
        if fa.abs() + fb.abs() < 1e-13 * (1.0 + q.len()) {
            return Some(q);
        }
        let det = na.dot(nb.cross(d));
        if det.abs() < 1e-9 {
            return None; // the surfaces are tangent here: there is no single curve to land on
        }
        q = q - (nb.cross(d) * fa + d.cross(na) * fb) * (1.0 / det);
    }
    None
}

impl Surface {
    pub fn frame(&self) -> &Frame {
        match self {
            Surface::Plane(f) | Surface::Cone(f, ..) | Surface::Torus(f, ..) => f,
        }
    }

    /// p in the surface's own frame, its distance from the axis, and the unit direction away from the axis
    /// (zero on the axis itself, where there is no such direction).
    fn polar(&self, p: V3) -> (V3, f64, V3) {
        let q = self.frame().local(p);
        let rho = q.x.hypot(q.y);
        (q, rho, if rho > 1e-12 { v3(q.x / rho, q.y / rho, 0.0) } else { V3::ZERO })
    }

    pub fn eval(&self, u: f64, v: f64) -> V3 {
        match *self {
            Surface::Plane(f) => f.point(v3(u, v, 0.0)),
            Surface::Cone(f, r, a) => f.point(v3((r + v * a.tan()) * u.cos(), (r + v * a.tan()) * u.sin(), v)),
            Surface::Torus(f, big, r) => f.point(v3((big + r * v.cos()) * u.cos(), (big + r * v.cos()) * u.sin(), r * v.sin())),
        }
    }

    /// The (u, v) of a point on the surface: the inverse of `eval`. Angles come back between -pi and pi.
    pub fn uv(&self, p: V3) -> P2 {
        let (q, rho, _) = self.polar(p);
        match *self {
            Surface::Plane(_) => [q.x, q.y],
            Surface::Cone(..) => [q.y.atan2(q.x), q.z],
            Surface::Torus(_, big, _) => [q.y.atan2(q.x), q.z.atan2(rho - big)],
        }
    }

    /// Signed distance from p to the surface: zero on it, positive on the side its normal points to.
    /// This is the implicit form of the surface, the counterpart of the parametric form `eval`.
    pub fn sdf(&self, p: V3) -> f64 {
        let (q, rho, _) = self.polar(p);
        match *self {
            Surface::Plane(_) => q.z,
            Surface::Cone(_, r, a) => (rho - r) * a.cos() - q.z * a.sin(),
            Surface::Torus(_, big, r) => (rho - big).hypot(q.z) - r,
        }
    }

    /// The unit normal at the point of the surface nearest to p: the gradient of `sdf`.
    /// It points along z for a plane, away from the axis for a cone, and out of the tube for a torus. At the apex
    /// of a cone, where every direction has its own normal, it is their average: straight along the axis.
    pub fn normal(&self, p: V3) -> V3 {
        let (q, rho, out) = self.polar(p);
        match *self {
            Surface::Plane(f) => f.z,
            Surface::Cone(f, _, a) => f.vec(out * a.cos() - V3::Z * a.sin()).unit(),
            Surface::Torus(f, big, _) => f.vec(out * (rho - big) + V3::Z * q.z).unit(),
        }
    }

    /// The area of surface covered per unit of du dv.
    pub fn jac(&self, v: f64) -> f64 {
        match *self {
            Surface::Plane(_) => 1.0,
            Surface::Cone(_, r, a) => ((r + v * a.tan()) / a.cos()).abs(),
            Surface::Torus(_, big, r) => (r * (big + r * v.cos())).abs(),
        }
    }

    /// The gradient of the v coordinate: how fast v changes as a point slides over the surface.
    pub fn grad_v(&self, p: V3) -> V3 {
        let (q, rho, out) = self.polar(p);
        match *self {
            Surface::Plane(f) => f.y,
            Surface::Cone(f, ..) => f.z,
            Surface::Torus(f, big, _) => f.vec(V3::Z * (rho - big) - out * q.z) * (1.0 / ((rho - big).powi(2) + q.z * q.z)),
        }
    }

    /// How far u and v go before the surface repeats (0: never).
    pub fn periods(&self) -> P2 {
        match *self {
            Surface::Plane(_) => [0.0, 0.0],
            Surface::Cone(..) => [TAU, 0.0],
            Surface::Torus(_, big, _) => [TAU, if big > 0.0 { TAU } else { 0.0 }],
        }
    }

    /// Is p on the axis, where u means nothing? True at the apex of a cone and at the poles of a sphere.
    pub fn singular(&self, p: V3) -> bool {
        !matches!(self, Surface::Plane(_)) && self.polar(p).1 < TOL
    }

    pub fn name(&self) -> &'static str {
        match *self {
            Surface::Plane(_) => "plane",
            Surface::Cone(_, _, a) => {
                if a == 0.0 {
                    "cylinder"
                } else {
                    "cone"
                }
            }
            Surface::Torus(_, big, _) => {
                if big == 0.0 {
                    "sphere"
                } else {
                    "torus"
                }
            }
        }
    }

    pub fn moved(&self, m: &Frame) -> Surface {
        match *self {
            Surface::Plane(f) => Surface::Plane(m.frame(&f)),
            Surface::Cone(f, r, a) => Surface::Cone(m.frame(&f), r, a),
            Surface::Torus(f, big, r) => Surface::Torus(m.frame(&f), big, r),
        }
    }
}
