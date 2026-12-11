//! Questions to ask a solid: is this point inside it? What are its volume, its area, its centre of mass?
use crate::{geom::*, isect::pierce, math::*, topo::*};
use std::f64::consts::FRAC_PI_4;

/// The volume, surface area and centre of mass of a solid.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mass {
    pub volume: f64,
    pub area: f64,
    pub centroid: V3,
}

/// Gauss-Legendre quadrature with 8 points: the positive nodes on [-1, 1] and their weights. The rule integrates
/// polynomials up to degree 15 exactly, and anything smooth almost exactly.
const GAUSS: [(f64, f64); 4] = [
    (0.183_434_642_495_649_8, 0.362_683_783_378_362),
    (0.525_532_409_916_329, 0.313_706_645_877_887_3),
    (0.796_666_477_413_626_7, 0.222_381_034_453_374_5),
    (0.960_289_856_497_536_3, 0.101_228_536_290_376_3),
];

/// The integral of f over [a, b], where f returns several numbers at once.
fn integrate<const N: usize>(a: f64, b: f64, mut f: impl FnMut(f64) -> [f64; N]) -> [f64; N] {
    let mut sum = [0.0; N];
    for (x, w) in GAUSS.iter().flat_map(|&(x, w)| [(x, w), (-x, w)]) {
        let y = f(0.5 * (a + b) + 0.5 * (b - a) * x);
        (0..N).for_each(|k| sum[k] += 0.5 * (b - a) * w * y[k]);
    }
    sum
}

impl Solid {
    /// Is p inside the solid?
    pub fn contains(&self, p: V3) -> bool {
        self.inside(&self.regions(), p)
    }

    /// Shoot a ray from p and count how often it passes through the boundary: an odd count means p is inside.
    pub fn inside(&self, regs: &Regions, p: V3) -> bool {
        let far = regs.iter().map(|r| 2.0 * (r.lo.dist(p) + r.hi.dist(p))).fold(1.0, f64::max);
        'ray: for k in 0..32 {
            // A ray that grazes an edge or runs along a surface cannot be counted on: try another direction.
            let d = v3((1.3 * k as f64 + 0.1).sin(), (2.1 * k as f64 + 0.2).cos(), (3.7 * k as f64 + 0.3).sin() + 0.4).unit();
            let mut crossings = 0;
            // (only faces whose box the ray passes through can be crossed by it)
            for (face, reg) in regs.tree.along(p, d, far).into_iter().map(|f| (&self.faces[f], &regs[f])) {
                let Some(ts) = pierce(&Curve::Line(p, d), 0.0, far, &face.surf) else { continue 'ray };
                for t in ts {
                    match self.locate(face, reg, p + d * t) {
                        Where::Out => {}
                        Where::In if t > TOL && face.surf.normal(p + d * t).dot(d).abs() > 1e-4 => crossings += 1,
                        _ if t <= TOL => return true, // p is on the boundary itself: call that inside
                        _ => continue 'ray,
                    }
                }
            }
            return crossings % 2 == 1;
        }
        false
    }

    /// The bounding box, exactly: the lowest and the highest corner of the smallest box around the solid.
    /// How far a solid reaches in a direction is decided at a vertex, or on an arc at the point of its circle furthest
    /// that way, or on a sphere or torus at the point whose normal points that way, or on an intersection curve where
    /// its tangent is square to that way.
    pub fn bbox(&self) -> (V3, V3) {
        let regs = self.regions();
        let reach = |d: V3| {
            let level = |f: &Frame| Some(d - f.z * d.dot(f.z)).filter(|e| e.len() > 1e-9).map_or(f.x, V3::unit);
            let mut tops: Vec<V3> = regs.iter().flat_map(|r| r.pts.concat()).collect();
            for edge in &self.edges {
                if let Curve::Circle(f, r) = &edge.curve {
                    tops.extend(Some(f.o + level(f) * *r).filter(|&p| edge.dist(p) < TOL));
                }
            }
            for edge in self.edges.iter().filter(|e| matches!(e.curve, Curve::Isect(..))) {
                // An intersection curve reaches furthest between two of its points, next to the furthest of them:
                // find where by golden-section search over the two chords either side.
                let (ts, at) = (edge.stops(1.0), |t: f64| edge.curve.eval(t).dot(d));
                let k = (0..ts.len()).max_by(|&i, &j| at(ts[i]).total_cmp(&at(ts[j]))).unwrap_or(0);
                let (mut lo, mut hi) = (ts[k.saturating_sub(1)], ts[(k + 1).min(ts.len() - 1)]);
                for _ in 0..80 {
                    let (m1, m2) = (lo + (hi - lo) * 0.382, hi - (hi - lo) * 0.382);
                    if at(m1) < at(m2) { lo = m1 } else { hi = m2 }
                }
                tops.push(edge.curve.eval(0.5 * (lo + hi)));
            }
            for (face, reg) in self.faces.iter().zip(regs.iter()) {
                if let Surface::Torus(f, big, r) = face.surf {
                    tops.extend(Some(f.o + level(&f) * big + d * r).filter(|&p| self.locate(face, reg, p) == Where::In));
                }
            }
            tops.iter().map(|p| p.dot(d)).fold(f64::MIN, f64::max)
        };
        (v3(-reach(-V3::X), -reach(-V3::Y), -reach(-V3::Z)), v3(reach(V3::X), reach(V3::Y), reach(V3::Z)))
    }

    /// Volume, area and centre of mass, good to about ten digits, with no triangles involved.
    ///
    /// By the divergence theorem all three are integrals over the boundary. By Green's theorem the integral over a
    /// face becomes an integral around its loops in the (u, v) plane. So everything comes down to one-dimensional
    /// integrals along edges, which Gauss quadrature gets almost exactly right.
    pub fn mass(&self) -> Mass {
        let mut total = [0.0; 5];
        for face in &self.faces {
            let (s, reg) = (&face.surf, self.sketch(face));
            // What to add up over the face, per unit of du dv: its area; p.n / 3, whose flux is the volume; and
            // p_k^2 n_k / 2 for each axis k, whose flux is the volume times the centroid's k coordinate.
            let density = |u: f64, v: f64| {
                let (p, j) = (s.eval(u, v), s.jac(v));
                let n = s.normal(p);
                [j, j * p.dot(n) / 3.0, j * p.x * p.x * n.x / 2.0, j * p.y * p.y * n.y / 2.0, j * p.z * p.z * n.z / 2.0]
            };
            // F(u, v): the integral of the density from the face's base u to u.
            let across = |u: f64, v: f64| {
                let (b, mid) = (reg.base[0], 0.5 * (reg.base[0] + u));
                if let Surface::Plane(_) = s {
                    // On a plane the density is a polynomial of degree two in u, which two Gauss points get exactly.
                    let h = 0.5 * (u - b) / 3f64.sqrt();
                    let (lo, hi) = (density(mid - h, v), density(mid + h, v));
                    return [0, 1, 2, 3, 4].map(|k| 0.5 * (u - b) * (lo[k] + hi[k]));
                }
                let (lower, upper) = (integrate(b, mid, |w| density(w, v)), integrate(mid, u, |w| density(w, v)));
                [0, 1, 2, 3, 4].map(|k| lower[k] + upper[k])
            };
            let mut sum = [0.0; 5];
            for &(e, fwd) in face.loops.iter().flatten() {
                // Integrate piece by piece: a line in one go, an arc an eighth of a turn at a time, an intersection
                // curve chord by chord. Near a pole or an apex the angle u turns unevenly along an edge, slowly and
                // then all at once, which Gauss points spread evenly over the edge's own parameter cannot follow: a
                // piece is halved until u at its middle is within a hundredth of a radian of halfway.
                let (edge, mut ts) = (&self.edges[e], self.edges[e].stops(FRAC_PI_4));
                let u = |t: f64| reg.uv(s, edge.curve.eval(t))[0];
                let mut i = 0;
                while i + 1 < ts.len() && ts.len() < 4096 && !matches!(s, Surface::Plane(_)) {
                    let mid = 0.5 * (ts[i] + ts[i + 1]);
                    if (u(mid) - 0.5 * (u(ts[i]) + u(ts[i + 1]))).abs() > 0.01 && ts[i + 1] - ts[i] > 1e-9 {
                        ts.insert(i + 1, mid);
                    } else {
                        i += 1;
                    }
                }
                for w in ts.windows(2) {
                    // Green: the integral of the density over the face is the integral around its boundary of F dv.
                    let part = integrate(w[0], w[1], |t| {
                        let (p, way) = (edge.curve.eval(t), if fwd { 1.0 } else { -1.0 });
                        let ([u, v], dv) = (reg.uv(s, p), way * s.grad_v(p).dot(edge.curve.deriv(t)));
                        across(u, v).map(|f| f * dv)
                    });
                    (0..5).for_each(|k| sum[k] += part[k]);
                }
            }
            // A flipped face's loops run clockwise in (u, v), which turns the sign of every integral. For the
            // fluxes that is exactly right (the outward normal is reversed too); the area must be turned back.
            total[0] += if face.flip { -sum[0] } else { sum[0] };
            (1..5).for_each(|k| total[k] += sum[k]);
        }
        Mass { area: total[0], volume: total[1], centroid: v3(total[2], total[3], total[4]) * (1.0 / total[1]) }
    }
}
