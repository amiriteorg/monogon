//! Intersections: where a curve pierces a surface, and the curve along which two surfaces cross.
use crate::{geom::*, math::*, topo::*};

/// The parameters in [t0, t1] at which a curve crosses a surface, or None if it runs along the surface.
///
/// A surface knows its distance from any point, and a curve travels at most `speed` per unit of parameter. So from
/// a point at distance d the curve cannot be more than TOL past the surface sooner than (d + TOL) / speed away:
/// step exactly that far, and no crossing can be jumped over, not even a dip in and out shallower than a step.
/// This is sphere tracing. Unlike a formula it is the same code for every curve and surface. (The steps are never
/// shorter than a millionth of the range, so that a curve that runs alongside a surface does not take forever; a
/// dip that fits in a millionth of an edge is shallower than TOL on any surface that is not far smaller than it.)
///
/// Within TOL of the surface a point counts as on it. A crossing is a passage from one side to the other; a curve
/// that only touches the surface and turns back does not cross. Starting or ending on the surface counts.
pub fn pierce(c: &Curve, t0: f64, t1: f64, s: &Surface) -> Option<Vec<f64>> {
    let f = |t: f64| s.sdf(c.eval(t));
    if (0..=4).all(|i| f(t0 + (t1 - t0) * i as f64 / 4.0).abs() < TOL) {
        return None;
    }
    let (speed, least) = (c.speed(), (t1 - t0) * 1e-6);
    let (mut roots, mut t, mut ft) = (vec![], t0, f(t0));
    let mut clear = None; // the last parameter at which the curve was clear of the surface, and on which side
    if ft.abs() < TOL {
        roots.push(t0);
    }
    loop {
        if ft.abs() >= TOL {
            if let Some((mut lo, below)) = clear.filter(|&(_, below)| below != (ft < 0.0)) {
                // the curve has changed sides since then: close in on the crossing by bisection
                let mut hi = t;
                for _ in 0..60 {
                    let mid = 0.5 * (lo + hi);
                    if (f(mid) < 0.0) == below { lo = mid } else { hi = mid }
                }
                roots.push(0.5 * (lo + hi));
            }
            clear = Some((t, ft < 0.0));
        } else if t >= t1 && t1 > t0 {
            roots.push(t1);
        }
        if t >= t1 {
            break;
        }
        t = (t + ((ft.abs() + TOL) / speed).max(least)).min(t1);
        ft = f(t);
    }
    roots.dedup_by(|b, a| (*b - *a) * speed < TOL);
    Some(roots)
}

/// The parameters at which edge a meets edge b, that is, comes within TOL of it.
///
/// Marching once more: at distance d from b, edge a cannot reach b in less than d / speed of parameter. A crossing
/// shows up as a dip of the distance to zero. Where the edges run along each other there is no dip, but the shared
/// stretch ends at an end of one of the edges, so the ends are tried as well. A mere touch does not count: where
/// the two edges are tangent, they must also share a stretch to one side.
pub fn meet(a: &Edge, b: &Edge) -> Vec<f64> {
    let d = |t: f64| b.dist(a.curve.eval(t));
    let mut found = vec![a.t0, a.t1, a.param(b.curve.eval(b.t0)), a.param(b.curve.eval(b.t1))];
    let (speed, least, near) = (a.curve.speed(), (a.t1 - a.t0) / 2000.0, 0.01 * (a.t1 - a.t0));
    let mut last = [(a.t0, d(a.t0)); 3]; // the three latest (parameter, distance) samples
    while last[2].0 < a.t1 {
        let t = (last[2].0 + (last[2].1 / speed).max(least)).min(a.t1);
        last = [last[1], last[2], (t, d(t))];
        if last[1].1 < last[0].1 && last[1].1 <= last[2].1 && last[0].1 > TOL && last[2].1 > TOL {
            // a dip between the first and the last of the three: find its bottom by ternary search
            let (mut lo, mut hi) = (last[0].0, last[2].0);
            for _ in 0..80 {
                let (m1, m2) = (lo + (hi - lo) / 3.0, hi - (hi - lo) / 3.0);
                if d(m1) < d(m2) { hi = m2 } else { lo = m1 }
            }
            found.push(0.5 * (lo + hi));
        }
    }
    found.retain(|&t| {
        let tangents = a.curve.deriv(t).unit().cross(b.curve.deriv(b.param(a.curve.eval(t))).unit());
        let shared = |s: f64| (a.t0..=a.t1).contains(&s) && d(s) < TOL;
        d(t) < TOL && (tangents.len() > 1e-6 || shared(t - near) || shared(t + near))
    });
    found
}

/// Trace the curve where surfaces a and b cross, both ways from a seed point, as far as the box lo..hi reaches.
/// Returns its points, and the points on it where the two surfaces touch.
///
/// Marching: the curve runs along the cross product of the two normals, so step that way, then pull the guess back
/// onto both surfaces. The steps shrink until the curve turns only a few degrees in each.
///
/// Where the surfaces touch, the normals are parallel and the curve has no direction: two branches of it cross
/// there, as the two ellipses in which equal pipes meet do. The marching stalls at such a point. Step over it, the
/// way the curve was going: beyond it the same branch goes on in the same line. The cross product of the normals
/// turns over as the branch passes through, so from there on the curve is followed the other way round it.
pub fn trace(a: &Surface, b: &Surface, seed: V3, lo: V3, hi: V3) -> Option<(Vec<V3>, Vec<V3>)> {
    let along = |p: V3| Some(a.normal(p).cross(b.normal(p))).filter(|t| t.len() > 1e-6).map(V3::unit);
    let start = refine(seed, along(seed)?, a, b)?;
    let (reach, mut pts, mut nodes) = (lo.dist(hi) / 8.0, vec![start], vec![]);
    // the point a little way beyond p in direction t, and the point between where the surfaces touch
    let over = |p: V3, t: V3| {
        (0..12).map(|k| reach * 1e-5 * f64::powi(2.0, k)).find_map(|d| {
            let q = refine(p + t * d, t, a, b).filter(|&q| (q - p).dot(t) > 0.5 * d && q.dist(p) < 2.0 * d)?;
            along(q).filter(|tq| tq.dot(t).abs() > 0.997)?;
            touch(p.lerp(q, 0.5), a, b).filter(|n| n.dist(p).max(n.dist(q)) < q.dist(p)).map(|n| (q, n))
        })
    };
    for way in [1.0, -1.0] {
        let (mut p, mut h, mut sense, mut last) = (start, reach, way, None);
        while pts.len() < 100_000 && nodes.len() < 64 && p.max(lo) == p && p.min(hi) == p {
            let dir = along(p).map(|t| t * sense);
            let next = dir.and_then(|t| refine(p + t * h, t, a, b).filter(|&q| along(q).is_some_and(|tq| tq.dot(t) * sense > 0.997)));
            let Some(q) = next else {
                if dir.is_some() && h >= 1e-9 {
                    h *= 0.5;
                    continue;
                }
                // stalled: where the surfaces touch, or where the curve ends
                let Some(t) = dir.or(last) else { break };
                let Some((q, node)) = over(p, t) else { break };
                sense = if along(q).is_some_and(|tq| tq.dot(t) > 0.0) { 1.0 } else { -1.0 };
                (p, h) = (q, q.dist(node));
                pts.extend([node, q]);
                nodes.push(node);
                continue;
            };
            // If this step passes over the starting point, the curve is a closed loop: end it there.
            let (step, back) = (q - p, start - p);
            let s = back.dot(step) / step.dot(step);
            if way > 0.0 && pts.len() > 2 && s > 0.0 && s <= 1.0 && back.dist(step * s) < 0.05 * step.len() {
                if s < 0.3 {
                    pts.pop(); // rather than leave a very short last chord, stretch the one before
                }
                pts.push(start);
                return Some((pts, nodes));
            }
            (p, h, last) = (q, (1.5 * h).min(reach), dir);
            pts.push(q);
        }
        pts.reverse(); // after both passes the points run from the far end of the backward pass to the forward one
    }
    (pts.len() > 1).then_some((pts, nodes))
}

/// The point near q at which surfaces a and b touch: on both, with their normals parallel. There five numbers
/// vanish, the two signed distances and the three components of the cross product of the normals, and
/// Gauss-Newton finds where. None if they do not touch near q, or touch all along a curve rather than at a point.
pub fn touch(mut q: V3, a: &Surface, b: &Surface) -> Option<V3> {
    let r = |p: V3| {
        let c = a.normal(p).cross(b.normal(p));
        [a.sdf(p), b.sdf(p), c.x, c.y, c.z]
    };
    let dot = |x: &[f64; 5], y: &[f64; 5]| (0..5).map(|m| x[m] * y[m]).sum::<f64>();
    for _ in 0..40 {
        let (r0, h) = (r(q), 1e-6 * (1.0 + q.len()));
        // the columns of the Jacobian, by central differences
        let cols = [V3::X, V3::Y, V3::Z].map(|e| {
            let (up, down) = (r(q + e * h), r(q - e * h));
            [0, 1, 2, 3, 4].map(|m| (up[m] - down[m]) / (2.0 * h))
        });
        // the normal equations J^T J d = J^T r, by Cramer's rule (J^T J is symmetric, so its rows are its columns)
        let m = cols.map(|c| v3(dot(&c, &cols[0]), dot(&c, &cols[1]), dot(&c, &cols[2])));
        let g = v3(dot(&cols[0], &r0), dot(&cols[1], &r0), dot(&cols[2], &r0));
        let det = m[0].dot(m[1].cross(m[2]));
        if det.abs() < 1e-24 {
            return None;
        }
        let d = v3(g.dot(m[1].cross(m[2])), m[0].dot(g.cross(m[2])), m[0].dot(m[1].cross(g))) * (1.0 / det);
        q = q - d;
        if d.len() < 1e-15 * (1.0 + q.len()) {
            break;
        }
    }
    let end = r(q);
    (end[0].abs().max(end[1].abs()) < 1e-9 * (1.0 + q.len()) && v3(end[2], end[3], end[4]).len() < 1e-6).then_some(q)
}

/// Name a traced curve. If the points lie on a line or a circle that both surfaces contain, say so: lines and
/// circles are exact and cheap, and they are what most intersections in mechanical parts turn out to be.
pub fn recognize(pts: Vec<V3>, a: &Surface, b: &Surface) -> Curve {
    let n = pts.len() - 1;
    let eps = 1e-9 * (1.0 + pts.iter().map(|p| p.dist(pts[0])).fold(0.0, f64::max));
    let on_both = |p: V3| a.sdf(p).abs() < eps && b.sdf(p).abs() < eps;
    if pts.windows(2).all(|w| on_both(w[0].lerp(w[1], 0.5))) {
        return Curve::Line(pts[0], (pts[n] - pts[0]).unit());
    }
    // the circle through three of the points, running the way they do
    let (u, v) = (pts[0] - pts[2 * n / 3], pts[n / 3] - pts[2 * n / 3]);
    let w = u.cross(v);
    if w.len() > eps {
        let centre = pts[2 * n / 3] + (v * u.dot(u) - u * v.dot(v)).cross(w) * (0.5 / w.dot(w));
        let circle = Curve::Circle(Frame::new(centre, w, pts[0] - centre), centre.dist(pts[0]));
        if pts.iter().all(|&p| circle.eval(circle.param(p)).dist(p) < eps) && (0..16).all(|i| on_both(circle.eval(0.4 * i as f64))) {
            return circle;
        }
    }
    Curve::Isect(pts, *a, *b)
}

/// Points where the surface of `other` passes between neighbouring grid points of a face: seeds for intersection
/// loops that cross no edge of either face, which nothing else would find.
pub fn probe(face: &Surface, reg: &Region, other: &Surface) -> Vec<V3> {
    let n = (reg.grid.len() as f64).sqrt() as usize;
    let below = |p: V3| other.sdf(p) < 0.0;
    let mut seeds = vec![];
    for i in 0..reg.grid.len() {
        for j in [i + 1, i + n] {
            if j >= reg.grid.len() || (j == i + 1 && j % n == 0) || below(reg.grid[i].1) == below(reg.grid[j].1) {
                continue;
            }
            let (mut p, mut q) = (reg.grid[i].0, reg.grid[j].0);
            for _ in 0..50 {
                let mid = [0.5 * (p[0] + q[0]), 0.5 * (p[1] + q[1])];
                if below(face.eval(mid[0], mid[1])) == below(reg.grid[i].1) { p = mid } else { q = mid }
            }
            seeds.push(face.eval(p[0], p[1]));
        }
    }
    seeds
}
