//! Topology: how faces, edges and vertices connect into the boundary of a solid.
use crate::{geom::*, math::*, tree::*};
use std::f64::consts::PI;

/// A piece of a curve between two vertices: it runs from vertex v0 at parameter t0 to vertex v1 at t1 > t0.
/// The curve lies within `tol` of the surfaces of the faces on either side: TOL, unless the edge came from a model
/// that was not that exact (see `Solid::fit_tolerances`).
#[derive(Clone, Debug)]
pub struct Edge {
    pub curve: Curve,
    pub t0: f64,
    pub t1: f64,
    pub v0: usize,
    pub v1: usize,
    pub tol: f64,
}

/// A piece of a surface, bounded by loops of edges. A loop lists (edge, forward?) pairs head to tail.
/// Seen from outside the solid, the first loop runs counter-clockwise around the face and any others run clockwise
/// around its holes, so the face is always on the left of the direction of travel. `flip` is set when "outside" is
/// the opposite of the surface's own normal, as it is on the wall of a drilled hole.
#[derive(Clone, Debug)]
pub struct Face {
    pub surf: Surface,
    pub flip: bool,
    pub loops: Vec<Vec<(usize, bool)>>,
}

/// A solid, described by its boundary: faces that share edges that share vertices.
/// Faces name their edges, and edges their vertices, by position in these lists.
#[derive(Clone, Debug, Default)]
pub struct Solid {
    pub verts: Vec<V3>,
    pub edges: Vec<Edge>,
    pub faces: Vec<Face>,
    /// How far each vertex may be from the ends of its edges and the surfaces of its faces: a vertex is a small
    /// ball rather than a point. A vertex with no entry here has the tolerance TOL.
    pub vtols: Vec<f64>,
}

/// What `Solid::check` counts. Rings are loops beyond the first on a face; genus is the number of handles.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Topology {
    pub verts: usize,
    pub edges: usize,
    pub faces: usize,
    pub rings: usize,
    pub shells: usize,
    pub genus: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Where {
    In,
    On,
    Out,
}

/// A face flattened into the (u, v) plane of its surface, one polygon per loop.
/// Questions about a face ("is this point of the surface inside it?") are answered here, in two dimensions.
pub struct Region {
    /// Angles are taken in the turn nearest to this (u, v).
    pub base: P2,
    pub polys: Vec<Vec<P2>>,
    /// The corners of `polys` in space.
    pub pts: Vec<Vec<V3>>,
    /// Sample points spread over the face's rectangle of (u, v), and a box that contains them. Empty, until `sample`.
    pub grid: Vec<(P2, V3)>,
    pub lo: V3,
    pub hi: V3,
}

/// Every face of a solid flattened and sampled, and a tree of the faces' boxes to find the ones a question concerns.
pub struct Regions {
    regs: Vec<Region>,
    pub tree: Tree,
}

impl std::ops::Deref for Regions {
    type Target = [Region];
    fn deref(&self) -> &[Region] {
        &self.regs
    }
}

/// Edges are flattened in steps of this many radians of arc.
const FINE: f64 = PI / 64.0;
/// A region's grid has this many cells each way.
const GRID: usize = 24;

impl Region {
    /// Flatten the loops of a face, each given as the points of its edges in order.
    pub fn new(surf: &Surface, base: Option<P2>, loops: &[Vec<Vec<V3>>]) -> Region {
        // An angle is only known up to whole turns. No face reaches more than half a turn around its surface, so
        // all of it is within a quarter turn of its mean direction: take every angle in the turn nearest to that.
        let mean = |k: usize| {
            let regular = loops[0].iter().flatten().filter(|p| !surf.singular(**p));
            let (s, c) = regular.map(|&p| surf.uv(p)[k].sin_cos()).fold((0.0, 0.0), |a, b| (a.0 + b.0, a.1 + b.1));
            s.atan2(c)
        };
        let base = base.unwrap_or_else(|| [mean(0), mean(1)]);
        let mut reg = Region { base, polys: vec![], pts: vec![], grid: vec![], lo: V3::ZERO, hi: V3::ZERO };
        for lp in loops {
            let (mut poly, mut corners) = (vec![], vec![]);
            for pts in lp {
                let mut uv: Vec<P2> = pts.iter().map(|&p| reg.uv(surf, p)).collect();
                // At a pole or an apex u means nothing: borrow it from the nearest ordinary point of the same edge.
                let odd: Vec<bool> = pts.iter().map(|&p| surf.singular(p)).collect();
                for i in (0..uv.len()).filter(|&i| odd[i]) {
                    if let Some(j) = (0..uv.len()).filter(|&j| !odd[j]).min_by_key(|&j| j.abs_diff(i)) {
                        uv[i][0] = uv[j][0];
                    }
                }
                // An edge gives all its points but the last, which the next edge starts with. Except at a pole:
                // the two edges arrive there with different u, and both are corners of the polygon.
                let n = if odd[uv.len() - 1] { uv.len() } else { uv.len() - 1 };
                poly.extend_from_slice(&uv[..n]);
                corners.extend_from_slice(&pts[..n]);
            }
            reg.polys.push(poly);
            reg.pts.push(corners);
        }
        reg
    }

    /// Spread the grid of sample points over the face's rectangle of (u, v), and put a box around them. Flattening
    /// alone is enough to ask what is inside a face; the grid is for finding where it meets another.
    pub fn sample(mut self, surf: &Surface) -> Region {
        let reg = &mut self;
        let all = reg.polys.concat();
        let span = |k: usize| all.iter().fold((f64::MAX, f64::MIN), |(lo, hi), q| (lo.min(q[k]), hi.max(q[k])));
        let ((u0, u1), (v0, v1), step) = (span(0), span(1), 1.0 / GRID as f64);
        for i in 0..=GRID {
            for j in 0..=GRID {
                let q = [u0 + (u1 - u0) * i as f64 * step, v0 + (v1 - v0) * j as f64 * step];
                reg.grid.push((q, surf.eval(q[0], q[1])));
            }
        }
        let far = v3(f64::MAX, f64::MAX, f64::MAX);
        let (lo, hi) = reg.grid.iter().fold((far, -far), |(lo, hi), &(_, p)| (lo.min(p), hi.max(p)));
        let pad = (hi - lo) * 0.02 + v3(TOL, TOL, TOL); // a curved face bulges a little between grid points
        (reg.lo, reg.hi) = (lo - pad, hi + pad);
        self
    }

    /// The (u, v) of a point on the surface, in the same turn as the rest of the face.
    pub fn uv(&self, surf: &Surface, p: V3) -> P2 {
        let (q, per) = (surf.uv(p), surf.periods());
        [0, 1].map(|k| if per[k] > 0.0 { q[k] - per[k] * ((q[k] - self.base[k]) / per[k]).round() } else { q[k] })
    }

    /// Is (u, v) inside the face? Inside an odd number of loops: inside the outline and not in a hole.
    pub fn contains(&self, q: P2) -> bool {
        self.polys.iter().filter(|poly| inside(poly, q)).count() % 2 == 1
    }

    /// A (u, v) well inside the face: the middle of its widest stretch along a few lines of constant v.
    pub fn interior(&self) -> Option<P2> {
        let edges = || self.polys.iter().flat_map(|poly| (0..poly.len()).map(move |i| (poly[i], poly[(i + 1) % poly.len()])));
        let (v0, v1) = edges().fold((f64::MAX, f64::MIN), |(lo, hi), (a, _)| (lo.min(a[1]), hi.max(a[1])));
        let mut best = (0.0, None);
        for k in 1..10 {
            // The lines sit at golden-ratio fractions of the height: unlike halves and thirds, those are never
            // where a designer put a corner. The face lies between a line's 1st and 2nd crossing of the loops,
            // its 3rd and 4th, and so on.
            let v = v0 + (v1 - v0) * (k as f64 * 0.618_033_988_75).fract();
            let crossing = |(a, b): (P2, P2)| ((a[1] > v) != (b[1] > v)).then(|| a[0] + (v - a[1]) / (b[1] - a[1]) * (b[0] - a[0]));
            let mut us: Vec<f64> = edges().filter_map(crossing).collect();
            us.sort_by(f64::total_cmp);
            for pair in us.chunks_exact(2) {
                if pair[1] - pair[0] > best.0 {
                    best = (pair[1] - pair[0], Some([0.5 * (pair[0] + pair[1]), v]));
                }
            }
        }
        best.1
    }
}

impl Edge {
    pub fn mid(&self) -> V3 {
        self.curve.eval(0.5 * (self.t0 + self.t1))
    }

    /// The parameter, within the edge, of its point nearest to p.
    pub fn param(&self, p: V3) -> f64 {
        let mut t = self.curve.param(p);
        if let Some(period) = self.curve.period() {
            t += period * ((self.t0 - t) / period).ceil(); // the first time round at or after t0
            if t > self.t1 && t - self.t1 > self.t0 + period - t {
                t = self.t0; // beyond the end of the edge, and nearer to its start
            }
        }
        t.clamp(self.t0, self.t1)
    }

    pub fn dist(&self, p: V3) -> f64 {
        self.curve.eval(self.param(p)).dist(p)
    }

    /// Parameters from one end of the edge to the other, at most `step` apart. An intersection curve breaks at its
    /// own points instead, since its parameter changes pace there; a line is a single piece.
    pub fn stops(&self, step: f64) -> Vec<f64> {
        let step = match self.curve {
            Curve::Line(..) => f64::INFINITY,
            Curve::Circle(..) => step,
            Curve::Isect(..) => 1.0,
        };
        let (mut ts, mut k) = (vec![self.t0], (self.t0 / step).floor() + 1.0);
        while k * step < self.t1 - 1e-9 {
            if k * step > self.t0 + 1e-9 {
                ts.push(k * step);
            }
            k += 1.0;
        }
        ts.push(self.t1);
        ts
    }

    /// A box around the edge, on the generous side: around points along it, grown by as much as the curve can
    /// stray from the chords between them.
    pub fn bounds(&self) -> Bounds {
        let ts = self.stops(PI / 8.0);
        let pts: Vec<V3> = ts.iter().map(|&t| self.curve.eval(t)).collect();
        let far = v3(f64::MAX, f64::MAX, f64::MAX);
        let (lo, hi) = pts.iter().fold((far, -far), |(lo, hi), &p| (lo.min(p), hi.max(p)));
        let bulge = match self.curve {
            Curve::Line(..) => 0.0,
            Curve::Circle(_, r) => r * (1.0 - (PI / 16.0).cos()),
            Curve::Isect(..) => 0.25 * pts.windows(2).map(|w| w[0].dist(w[1])).fold(0.0, f64::max),
        };
        pad((lo, hi), bulge + 10.0 * TOL)
    }

    /// The length of the longest straight piece the edge is flattened into.
    pub fn grain(&self) -> f64 {
        match self.curve {
            Curve::Line(..) => self.t1 - self.t0,
            Curve::Circle(_, r) => r * FINE,
            Curve::Isect(..) => self.curve.speed() / 1.5,
        }
    }
}

impl Face {
    /// The outward normal at a point of the face.
    pub fn normal(&self, p: V3) -> V3 {
        if self.flip { -self.surf.normal(p) } else { self.surf.normal(p) }
    }

    /// The same piece of surface seen from the other side: loops run backwards and the normal turns over.
    pub fn reversed(&self) -> Face {
        let loops = self.loops.iter().map(|l| l.iter().rev().map(|&(e, fwd)| (e, !fwd)).collect()).collect();
        Face { surf: self.surf, flip: !self.flip, loops }
    }
}

impl Solid {
    /// The tolerance of vertex v.
    pub fn vtol(&self, v: usize) -> f64 {
        self.vtols.get(v).copied().unwrap_or(TOL)
    }

    /// Give every edge and vertex the tolerance its geometry needs, and return the largest.
    ///
    /// A model made by another system is slightly wrong in its own way: a vertex a little off the curves it ends,
    /// a curve a little off the surfaces it bounds. An edge's tolerance is how far its curve strays from the
    /// surfaces of its faces; a vertex's is how far it is from the ends of its edges and from the surfaces of its
    /// faces, and no less than its edges'. Each is half as much again as measured, since it is measured at points
    /// and must cover what lies between them, and never less than TOL. Exact geometry keeps TOL throughout.
    pub fn fit_tolerances(&mut self) -> f64 {
        let (uses, fit) = (self.uses(), |gap: f64| TOL.max(1.5 * gap));
        for (e, edge) in self.edges.iter_mut().enumerate() {
            let off = |t: f64| uses[e].iter().map(|&(f, _)| self.faces[f].surf.sdf(edge.curve.eval(t)).abs()).fold(0.0, f64::max);
            edge.tol = fit(edge.stops(PI / 16.0).into_iter().map(off).fold(0.0, f64::max));
        }
        self.vtols = vec![TOL; self.verts.len()];
        for (e, edge) in self.edges.iter().enumerate() {
            for (t, v) in [(edge.t0, edge.v0), (edge.t1, edge.v1)] {
                let p = self.verts[v];
                let off = uses[e].iter().map(|&(f, _)| self.faces[f].surf.sdf(p).abs()).fold(edge.curve.eval(t).dist(p), f64::max);
                self.vtols[v] = self.vtols[v].max(fit(off)).max(edge.tol);
            }
        }
        self.vtols.iter().copied().fold(TOL, f64::max)
    }

    /// The vertices an edge use starts and ends at, in its direction of travel.
    pub fn ends(&self, (e, fwd): (usize, bool)) -> (usize, usize) {
        if fwd { (self.edges[e].v0, self.edges[e].v1) } else { (self.edges[e].v1, self.edges[e].v0) }
    }

    /// Points along one edge use, in its direction of travel: no more than `da` radians of arc apart, and close
    /// enough that between two of them the edge is nearly straight in the (u, v) plane of each surface in `on` as
    /// well as in space. (Near a pole a short edge can sweep through a large range of u.) The end points are the
    /// vertices themselves, so that the edges and faces that meet at a vertex see exactly the same point there;
    /// unless the vertex is further off the curve than TOL, as in a model with tolerances, and then the curve's own
    /// end is taken. A point off the axis of a cone, however little, has a direction around it that the apex lacks.
    pub fn coedge(&self, (e, fwd): (usize, bool), da: f64, on: &[Surface]) -> Vec<V3> {
        let edge = &self.edges[e];
        let mut ts = edge.stops(da);
        // Only a curved edge on a surface of revolution can be more bent in (u, v) than it is in space.
        let curved: Vec<&Surface> = on.iter().filter(|s| !matches!(edge.curve, Curve::Line(..)) && !matches!(s, Surface::Plane(_))).collect();
        let mut i = 0;
        while i + 1 < ts.len() && ts.len() < 4096 && !curved.is_empty() {
            let (mid, [a, b, m]) = (0.5 * (ts[i] + ts[i + 1]), [ts[i], ts[i + 1], 0.5 * (ts[i] + ts[i + 1])].map(|t| edge.curve.eval(t)));
            // bent: the middle of the straight (u, v) segment from a to b is not where the middle of the edge is
            let bent = |s: &&Surface| {
                let (per, mut qa, mut qb) = (s.periods(), s.uv(a), s.uv(b));
                (0..2).filter(|&k| per[k] > 0.0).for_each(|k| qb[k] -= per[k] * ((qb[k] - qa[k]) / per[k]).round());
                (qa[0], qb[0]) = (if s.singular(a) { qb[0] } else { qa[0] }, if s.singular(b) { qa[0] } else { qb[0] });
                s.eval(0.5 * (qa[0] + qb[0]), 0.5 * (qa[1] + qb[1])).dist(m) > 0.008 * a.dist(b)
            };
            if curved.iter().any(bent) { ts.insert(i + 1, mid) } else { i += 1 }
        }
        let mut pts: Vec<V3> = ts.iter().map(|&t| edge.curve.eval(t)).collect();
        for (k, v) in [(0, edge.v0), (ts.len() - 1, edge.v1)] {
            if pts[k].dist(self.verts[v]) < TOL {
                pts[k] = self.verts[v];
            }
        }
        if !fwd {
            pts.reverse();
        }
        pts
    }

    pub fn region(&self, face: &Face, base: Option<P2>) -> Region {
        let flat = |l: &Vec<(usize, bool)>| l.iter().map(|&c| self.coedge(c, FINE, &[face.surf])).collect();
        Region::new(&face.surf, base, &face.loops.iter().map(flat).collect::<Vec<Vec<Vec<V3>>>>())
    }

    /// The face flattened only as finely as it takes to know which turn its angles are in, and no finer: a region
    /// good for `uv` and `base`, and for nothing that needs the outline.
    pub fn sketch(&self, face: &Face) -> Region {
        let flat = |l: &Vec<(usize, bool)>| l.iter().map(|&c| self.coedge(c, PI / 4.0, &[])).collect();
        Region::new(&face.surf, None, &face.loops.iter().map(flat).collect::<Vec<Vec<Vec<V3>>>>())
    }

    /// Every face flattened and sampled: what it takes to find where the solid meets something else.
    pub fn regions(&self) -> Regions {
        let regs: Vec<Region> = self.faces.iter().map(|f| self.region(f, None).sample(&f.surf)).collect();
        Regions { tree: Tree::new(regs.iter().map(|r| (r.lo, r.hi)).collect()), regs }
    }

    /// Is p, a point on the face's surface, inside the face, on its boundary, or outside it?
    pub fn locate(&self, face: &Face, reg: &Region, p: V3) -> Where {
        // the point of the boundary nearest to p: how far, on which edge, and which way the loop runs along it
        let uses = face.loops.iter().flatten().map(|&(e, fwd)| (self.edges[e].dist(p), e, fwd));
        let Some((d, e, fwd)) = uses.min_by(|a, b| a.0.total_cmp(&b.0)) else { return Where::Out };
        let (edge, t) = (&self.edges[e], self.edges[e].param(p));
        if d < edge.tol {
            return Where::On;
        }
        // Far from the boundary the flattened outline answers. Close to an edge it is not exact enough (a chord cuts
        // the corner of an arc), but there the edge itself answers: the face is on the left of its direction of travel.
        if d < 0.02 * edge.grain() && t > edge.t0 && t < edge.t1 {
            let (c, along) = (edge.curve.eval(t), edge.curve.deriv(t) * if fwd { 1.0 } else { -1.0 });
            return if face.normal(c).cross(along).dot(p - c) > 0.0 { Where::In } else { Where::Out };
        }
        if reg.contains(reg.uv(&face.surf, p)) { Where::In } else { Where::Out }
    }

    /// For every edge, the faces that use it and in which direction.
    pub fn uses(&self) -> Vec<Vec<(usize, bool)>> {
        let mut uses = vec![vec![]; self.edges.len()];
        for (fi, face) in self.faces.iter().enumerate() {
            for &(e, fwd) in face.loops.iter().flatten() {
                uses[e].push((fi, fwd));
            }
        }
        uses
    }

    /// The faces grouped into shells: the connected pieces of the boundary.
    pub fn shells(&self) -> Vec<Vec<usize>> {
        // label every face with the lowest-numbered face it can reach across edges
        let (uses, mut label) = (self.uses(), (0..self.faces.len()).collect::<Vec<usize>>());
        while uses.iter().any(|u| u.windows(2).any(|w| label[w[0].0] != label[w[1].0])) {
            for u in &uses {
                let low = u.iter().map(|&(f, _)| label[f]).min().unwrap_or(0);
                u.iter().for_each(|&(f, _)| label[f] = low);
            }
        }
        let roots = (0..label.len()).filter(|&f| label[f] == f);
        roots.map(|r| (0..label.len()).filter(|&f| label[f] == r).collect()).collect()
    }

    /// Is this the boundary of a solid? Every edge must be shared by exactly two faces that run along it in
    /// opposite directions (so the surface is closed and has a consistent outside), every loop must close, the
    /// geometry must agree with the connections, and the Euler-Poincare formula V - E + F - R = 2 (S - G) must
    /// give a whole number of handles G.
    pub fn check(&self) -> Result<Topology, String> {
        for (e, u) in self.uses().iter().enumerate() {
            let edge = &self.edges[e];
            if u.len() != 2 || u[0].1 == u[1].1 {
                return Err(format!("edge {e} is used {} times, not once each way: the boundary is not closed", u.len()));
            }
            let ends = [(edge.t0, edge.v0), (edge.t1, edge.v1)];
            if ends.iter().any(|&(t, v)| edge.curve.eval(t).dist(self.verts[v]) > self.vtol(v).max(10.0 * TOL)) {
                return Err(format!("edge {e} does not end at its vertices"));
            }
            if u.iter().any(|&(f, _)| self.faces[f].surf.sdf(edge.mid()).abs() > edge.tol.max(10.0 * TOL)) {
                return Err(format!("edge {e} does not lie on the faces that share it"));
            }
        }
        for (fi, face) in self.faces.iter().enumerate() {
            for lp in &face.loops {
                if (0..lp.len()).any(|i| self.ends(lp[i]).1 != self.ends(lp[(i + 1) % lp.len()]).0) {
                    return Err(format!("a loop of face {fi} does not close"));
                }
            }
        }
        let rings: usize = self.faces.iter().map(|f| f.loops.len() - 1).sum();
        let (shells, chi) = (self.shells().len(), (self.verts.len() + self.faces.len()) as i64 - (self.edges.len() + rings) as i64);
        let twice_genus = 2 * shells as i64 - chi;
        if twice_genus < 0 || twice_genus % 2 != 0 {
            return Err(format!("the Euler-Poincare formula fails: V - E + F - R = {chi} with {shells} shells"));
        }
        if !self.faces.is_empty() && self.mass().volume <= 0.0 {
            return Err("the solid is inside out".into());
        }
        let (verts, edges, faces) = (self.verts.len(), self.edges.len(), self.faces.len());
        Ok(Topology { verts, edges, faces, rings, shells, genus: twice_genus as usize / 2 })
    }

    /// Forget the edges that no face uses, and give every fan of faces around a point its own vertex. Usually that is
    /// one vertex per point; but where two parts of a boundary only touch at a point, each part gets its own.
    pub fn compact(&mut self) {
        let (mut renamed, mut edges) = (vec![usize::MAX; self.edges.len()], vec![]);
        for c in self.faces.iter_mut().flat_map(|f| f.loops.iter_mut().flatten()) {
            if renamed[c.0] == usize::MAX {
                renamed[c.0] = edges.len();
                edges.push(self.edges[c.0].clone());
            }
            c.0 = renamed[c.0];
        }
        // Fans: wherever a loop turns from one edge into the next, the end of the one and the start of the other are
        // the same corner. Chains of such corners around a point make a fan. (End 2e is the start of edge e, 2e + 1 its end.)
        fn root(fan: &mut [usize], i: usize) -> usize {
            if fan[i] != i {
                fan[i] = root(fan, fan[i]);
            }
            fan[i]
        }
        let mut fan: Vec<usize> = (0..2 * edges.len()).collect();
        for lp in self.faces.iter().flat_map(|f| &f.loops) {
            for (i, &(e, fwd)) in lp.iter().enumerate() {
                let (next, next_fwd) = lp[(i + 1) % lp.len()];
                let (a, b) = (root(&mut fan, 2 * e + fwd as usize), root(&mut fan, 2 * next + !next_fwd as usize));
                fan[a] = b;
            }
        }
        let (mut ids, mut verts, mut tols) = (vec![usize::MAX; fan.len()], vec![], vec![]);
        for end in 0..fan.len() {
            let (r, old) = (root(&mut fan, end), if end % 2 == 0 { edges[end / 2].v0 } else { edges[end / 2].v1 });
            if ids[r] == usize::MAX {
                ids[r] = verts.len();
                verts.push(self.verts[old]);
                tols.push(TOL);
            }
            tols[ids[r]] = self.vtol(old).max(tols[ids[r]]);
            if end % 2 == 0 { edges[end / 2].v0 = ids[r] } else { edges[end / 2].v1 = ids[r] }
        }
        (self.edges, self.verts, self.vtols) = (edges, verts, tols);
    }

    /// Heal scars. An edge with the same plane on both sides separates nothing: take it out and let the two faces
    /// become one. Then a vertex that only joins two edges of one straight line is no corner: take it out as well.
    pub fn simplify(&mut self) {
        let flat = |f: &Face, g: &Face| matches!((f.surf, g.surf), (Surface::Plane(p), Surface::Plane(_)) if f.normal(p.o).dot(g.normal(p.o)) > 1.0 - 1e-12 && g.surf.sdf(p.o).abs() < TOL);
        loop {
            let uses = self.uses();
            let scar = |e: &usize| matches!(uses[*e][..], [(f, _), (g, _)] if flat(&self.faces[f], &self.faces[g]));
            let Some(e) = (0..self.edges.len()).find(scar) else { break };
            let (f, g) = (uses[e][0].0, uses[e][1].0);
            let mut loops = std::mem::take(&mut self.faces[f].loops);
            if g != f {
                loops.extend(self.faces.remove(g).loops);
            }
            // Take a loop that runs along the scar and open it there. If the scar's other side is in the same loop,
            // the loop falls in two; if not, the loop on the other side is spliced in where the scar was.
            let open = |loops: &mut Vec<Vec<(usize, bool)>>| {
                let mut lp = loops.remove(loops.iter().position(|l| l.iter().any(|c| c.0 == e)).unwrap_or(0));
                let after = lp.iter().position(|c| c.0 == e).map_or(0, |k| k + 1);
                lp.rotate_left(after);
                lp.pop();
                lp
            };
            let mut first = open(&mut loops);
            match first.iter().position(|c| c.0 == e) {
                Some(k) => {
                    loops.push(first.split_off(k + 1));
                    first.pop();
                }
                None => first.extend(open(&mut loops)),
            }
            loops.push(first);
            loops.retain(|l| !l.is_empty());
            let f = if g < f { f - 1 } else { f };
            self.faces[f].loops = loops;
            // the outline is the loop with the largest area, counter-clockwise: it goes first
            let size: Vec<f64> = self.region(&self.faces[f], None).polys.iter().map(|p| area(p)).collect();
            let outline = (0..size.len()).max_by(|&i, &j| size[i].total_cmp(&size[j])).unwrap_or(0);
            self.faces[f].loops.swap(0, outline);
        }
        self.compact();
        for v in 0..self.verts.len() {
            let at: Vec<usize> = (0..self.edges.len()).filter(|&e| self.edges[e].v0 == v || self.edges[e].v1 == v).collect();
            let [e1, e2] = at[..] else { continue };
            let (Curve::Line(_, d1), Curve::Line(_, d2)) = (&self.edges[e1].curve, &self.edges[e2].curve) else { continue };
            if d1.cross(*d2).len() > 1e-9 {
                continue;
            }
            // Stretch the first edge over the second, and retire the second: out of every loop, joined to nothing.
            // The first now ends where the second did, by the second's own curve: the far vertex may be off it.
            let (old, keep) = (self.edges[e2].clone(), self.edges[e1].tol);
            let (far, end) = if old.v0 == v { (old.v1, old.curve.eval(old.t1)) } else { (old.v0, old.curve.eval(old.t0)) };
            (self.edges[e2].v0, self.edges[e2].v1) = (usize::MAX, usize::MAX);
            let edge = &mut self.edges[e1];
            let t = edge.curve.param(end);
            if edge.v1 == v {
                (edge.v1, edge.t1) = (far, t)
            } else {
                (edge.v0, edge.t0) = (far, t)
            }
            edge.tol = keep.max(old.tol);
            self.faces.iter_mut().flat_map(|f| &mut f.loops).for_each(|l| l.retain(|c| c.0 != e2));
        }
        self.compact();
    }

    /// The solid made of only some of the faces (one shell of several, say).
    pub fn part(&self, faces: &[usize]) -> Solid {
        let mut s = Solid { faces: faces.iter().map(|&f| self.faces[f].clone()).collect(), ..self.clone() };
        s.compact();
        s
    }

    /// The same solid somewhere else.
    pub fn moved(&self, m: &Frame) -> Solid {
        let verts = self.verts.iter().map(|&p| m.point(p)).collect();
        let edges = self.edges.iter().map(|e| Edge { curve: e.curve.moved(m), ..e.clone() }).collect();
        let faces = self.faces.iter().map(|f| Face { surf: f.surf.moved(m), ..f.clone() }).collect();
        Solid { verts, edges, faces, vtols: self.vtols.clone() }
    }
}
