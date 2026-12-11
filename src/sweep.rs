//! Sweeps: every solid starts as a flat outline pushed along a line or spun around an axis.
use crate::{geom::*, math::*, topo::*};
use std::f64::consts::{PI, TAU};

/// A closed outline in a plane: its corners in order, each with the bulge of the segment that leaves it.
/// Bulge 0 is a straight line. Otherwise the segment is a circular arc that turns left by 4 atan(bulge), so +1 is
/// a half circle to the left and -1 a half circle to the right. Lines and arcs are all a sketch needs.
#[derive(Clone, Debug)]
pub struct Profile(pub Vec<(P2, f64)>);

impl Profile {
    pub fn polygon(pts: &[P2]) -> Profile {
        Profile(pts.iter().map(|&p| (p, 0.0)).collect())
    }

    pub fn rect(w: f64, h: f64) -> Profile {
        Profile::polygon(&[[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]])
    }

    pub fn circle(r: f64) -> Profile {
        Profile(vec![([r, 0.0], 1.0), ([-r, 0.0], 1.0)])
    }

    /// Segment i: where it starts, where it ends, and its bulge.
    fn seg(&self, i: usize) -> (P2, P2, f64) {
        (self.0[i].0, self.0[(i + 1) % self.0.len()].0, self.0[i].1)
    }

    /// The centre and radius of the arc from a to b.
    fn arc(a: P2, b: P2, bulge: f64) -> (P2, f64) {
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let k = (1.0 - bulge * bulge) / (4.0 * bulge); // the centre is the chord's midpoint plus k times the chord turned left
        ([(a[0] + b[0]) / 2.0 - k * dy, (a[1] + b[1]) / 2.0 + k * dx], dx.hypot(dy) * (1.0 + bulge * bulge) / (4.0 * bulge.abs()))
    }

    /// Signed area, arcs included: positive when the outline runs counter-clockwise.
    pub fn area(&self) -> f64 {
        let cap = |i: usize| {
            let (a, b, bulge) = self.seg(i);
            let (turn, r) = (4.0 * bulge.atan(), if bulge == 0.0 { 0.0 } else { Profile::arc(a, b, bulge).1 });
            0.5 * r * r * (turn - turn.sin()) // the sliver between an arc and its chord
        };
        area(&self.0.iter().map(|c| c.0).collect::<Vec<P2>>()) + (0..self.0.len()).map(cap).sum::<f64>()
    }

    /// Is p inside the outline? The corners' polygon answers, corrected for the sliver between each arc and its chord.
    pub fn contains(&self, p: P2) -> bool {
        let mut odd = inside(&self.0.iter().map(|c| c.0).collect::<Vec<P2>>(), p);
        for i in (0..self.0.len()).filter(|&i| self.0[i].1 != 0.0) {
            let (a, b, bulge) = self.seg(i);
            let (c, r) = Profile::arc(a, b, bulge);
            let side = (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
            odd ^= side * bulge < 0.0 && (p[0] - c[0]).hypot(p[1] - c[1]) < r;
        }
        odd
    }

    /// A box around the outline. A straight segment reaches as far as its ends. An arc of at most half a turn
    /// stays inside the circle that has its chord for a diameter.
    pub fn bounds(&self) -> (P2, P2) {
        let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
        for i in 0..self.0.len() {
            let (a, b, bulge) = self.seg(i);
            for k in 0..2 {
                let half = 0.5 * if bulge == 0.0 { (b[k] - a[k]).abs() } else { (b[0] - a[0]).hypot(b[1] - a[1]) };
                (lo[k], hi[k]) = (lo[k].min(0.5 * (a[k] + b[k]) - half), hi[k].max(0.5 * (a[k] + b[k]) + half));
            }
        }
        (lo, hi)
    }

    /// The same outline running counter-clockwise, or the reason it cannot be swept.
    fn ccw(&self) -> Result<Profile, String> {
        let n = self.0.len();
        let short = |i: usize| (self.seg(i).0[0] - self.seg(i).1[0]).hypot(self.seg(i).0[1] - self.seg(i).1[1]) < TOL;
        if n < 2 || (0..n).any(short) || self.0.iter().any(|c| c.1.abs() > 1.0 + 1e-12) || self.area().abs() < TOL {
            return Err("a profile needs distinct corners, arcs of at most half a turn, and some area".into());
        }
        if self.area() > 0.0 {
            return Ok(self.clone());
        }
        // backwards: the corners in reverse, each segment taking the opposite bulge of the one it retraces
        Ok(Profile((0..n).map(|j| (self.0[n - 1 - j].0, -self.0[(2 * n - 2 - j) % n].1)).collect()))
    }
}

/// The edge for one profile segment drawn in the xy plane of `sketch`, between vertices v0 and v1.
fn place(sketch: &Frame, (a, b, bulge): (P2, P2, f64), v0: usize, v1: usize) -> Edge {
    let at = |q: P2| sketch.point(v3(q[0], q[1], 0.0));
    if bulge == 0.0 {
        return Edge { curve: Curve::Line(at(a), (at(b) - at(a)).unit()), t0: 0.0, t1: at(a).dist(at(b)), v0, v1, tol: TOL };
    }
    // a circle whose frame has x toward the start of the arc and z such that the arc runs counter-clockwise
    let (c, r) = Profile::arc(a, b, bulge);
    let frame = Frame::new(at(c), sketch.z * bulge, at(a) - at(c));
    Edge { curve: Curve::Circle(frame, r), t0: 0.0, t1: 4.0 * bulge.abs().atan(), v0, v1, tol: TOL }
}

/// Push a profile, drawn in the xy plane of a frame, a distance h along the frame's z axis.
pub fn extrude(profile: &Profile, f: &Frame, h: f64) -> Result<Solid, String> {
    let (p, n, up) = (profile.ccw()?, profile.0.len(), f.z * h);
    if h < TOL {
        return Err("an extrusion needs a positive height".into());
    }
    let mut s = Solid::default();
    for lift in [V3::ZERO, up] {
        s.verts.extend(p.0.iter().map(|c| f.point(v3(c.0[0], c.0[1], 0.0)) + lift));
    }
    for i in 0..n {
        // Three edges per corner: its segment at the bottom (3i) and at the top (3i + 1), and the upright (3i + 2).
        let ((a, b, bulge), j) = (p.seg(i), (i + 1) % n);
        s.edges.push(place(f, (a, b, bulge), i, j));
        s.edges.push(place(&Frame { o: f.o + up, ..*f }, (a, b, bulge), n + i, n + j));
        s.edges.push(Edge { curve: Curve::Line(s.verts[i], f.z), t0: 0.0, t1: h, v0: i, v1: n + i, tol: TOL });
        // A line sweeps out a plane and an arc sweeps out a cylinder. Outside is to the right of the direction of travel.
        let surf = if bulge == 0.0 {
            let along = f.vec(v3(b[0] - a[0], b[1] - a[1], 0.0));
            Surface::Plane(Frame::new(s.verts[i], along.cross(f.z), along))
        } else {
            let (c, r) = Profile::arc(a, b, bulge);
            Surface::Cone(Frame { o: f.point(v3(c[0], c[1], 0.0)), ..*f }, r, 0.0)
        };
        let around = vec![(3 * i, true), (3 * j + 2, true), (3 * i + 1, false), (3 * i + 2, false)];
        s.faces.push(Face { surf, flip: bulge < 0.0, loops: vec![around] });
    }
    let (bottom, top) = ((0..n).rev().map(|i| (3 * i, false)).collect(), (0..n).map(|i| (3 * i + 1, true)).collect());
    s.faces.push(Face { surf: Surface::Plane(Frame::new(f.o, -f.z, f.x)), flip: false, loops: vec![bottom] });
    s.faces.push(Face { surf: Surface::Plane(Frame::new(f.o + up, f.z, f.x)), flip: false, loops: vec![top] });
    Ok(s)
}

/// Spin a profile around the z axis of a frame by `angle` radians.
/// The profile's coordinates are (distance from the axis, height along it).
pub fn revolve(profile: &Profile, f: &Frame, angle: f64) -> Result<Solid, String> {
    let (p, n) = (profile.ccw()?, profile.0.len());
    if p.0.iter().any(|c| c.0[0] < -TOL) || !(TOL..=TAU + 1e-9).contains(&angle) {
        return Err("a revolved profile must stay on one side of the axis, and turn by no more than once round".into());
    }
    // Stations are copies of the profile a third of a turn apart at most, so that no face wraps far around the axis.
    let (closed, steps) = (angle > TAU - 1e-9, (1.5 * angle / PI - 1e-9).ceil() as usize);
    let stations = if closed { steps } else { steps + 1 };
    let sketch = |j: usize| {
        let (sin, cos) = (angle * j as f64 / steps as f64).sin_cos();
        let out = f.vec(v3(cos, sin, 0.0));
        Frame { o: f.o, x: out, y: f.z, z: out.cross(f.z) }
    };
    // A corner on the axis is one vertex for all stations, and a straight segment along the axis is one edge.
    let on_axis = |i: usize| p.0[i % n].0[0].abs() < TOL;
    let axial = |i: usize| on_axis(i) && on_axis(i + 1) && p.0[i].1 == 0.0;
    let vert = |i: usize, j: usize| (i % n) * stations + if on_axis(i) { 0 } else { j % stations };
    let rib = |i: usize, j: usize| i * stations + if axial(i) { 0 } else { j % stations };
    let hoop = |i: usize, j: usize| n * stations + (i % n) * steps + j;
    let mut s = Solid::default();
    for i in 0..n {
        s.verts.extend((0..stations).map(|j| sketch(j).point(v3(p.0[i].0[0], p.0[i].0[1], 0.0))));
    }
    // Ribs: the profile's segments, repeated at every station.
    for i in 0..n {
        s.edges.extend((0..stations).map(|j| place(&sketch(j), p.seg(i), vert(i, j), vert(i + 1, j))));
    }
    // Hoops: the circle each corner travels, from one station to the next.
    for i in 0..n {
        let (r, ring) = (p.0[i].0[0], |j: usize| Frame::new(f.o + f.z * p.0[i].0[1], f.z, sketch(j).x));
        s.edges.extend((0..steps).map(|j| Edge {
            curve: Curve::Circle(ring(j), r),
            t0: 0.0,
            t1: angle / steps as f64,
            v0: vert(i, j),
            v1: vert(i, j + 1),
            tol: TOL,
        }));
    }
    for i in (0..n).filter(|&i| !axial(i)) {
        // A line sweeps out a plane, a cylinder or a cone; an arc sweeps out a sphere or a torus.
        let ((a, b, bulge), at) = (p.seg(i), |h: f64| Frame { o: f.o + f.z * h, ..*f });
        let (dr, dz) = (b[0] - a[0], b[1] - a[1]);
        let (surf, flip) = if bulge != 0.0 {
            let (c, r) = Profile::arc(a, b, bulge);
            (Surface::Torus(at(c[1]), if c[0].abs() < TOL { 0.0 } else { c[0] }, r), bulge < 0.0)
        } else if dz.abs() < TOL {
            (Surface::Plane(Frame::new(at(a[1]).o, f.z * -dr, f.x)), false)
        } else {
            (Surface::Cone(at(a[1]), a[0], (dr / dz).atan()), dz < 0.0)
        };
        for j in 0..steps {
            let mut around = vec![(hoop(i, j), true), (rib(i, j + 1), true), (hoop(i + 1, j), false), (rib(i, j), false)];
            around.retain(|&(e, _)| s.edges[e].v0 != s.edges[e].v1); // a corner on the axis travels no circle
            s.faces.push(Face { surf, flip, loops: vec![around] });
        }
    }
    if !closed {
        // An open sweep is capped by the profile itself, at the first station and at the last.
        let (first, last) = (sketch(0), sketch(steps));
        let (start, end) = ((0..n).map(|i| (rib(i, 0), true)).collect(), (0..n).rev().map(|i| (rib(i, steps), false)).collect());
        s.faces.push(Face { surf: Surface::Plane(Frame::new(f.o, first.z, first.x)), flip: false, loops: vec![start] });
        s.faces.push(Face { surf: Surface::Plane(Frame::new(f.o, -last.z, last.x)), flip: false, loops: vec![end] });
    }
    s.simplify(); // the flat faces were swept one station at a time: let each become one face
    Ok(s)
}
