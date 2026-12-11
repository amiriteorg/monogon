//! Booleans: the union, difference and intersection of two solids.
//!
//! One procedure serves all three. Cut every face of each solid along the curves where it meets the other solid.
//! Each piece then lies wholly inside, wholly outside, or exactly on the other solid. Keep the pieces the operation
//! wants, and they close up into the answer.
use crate::{geom::*, isect::*, math::*, topo::*, tree::*};
use std::collections::BTreeMap;
use std::f64::consts::TAU;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BoolOp {
    Union,
    Difference,
    Intersection,
}

/// Where a piece of one solid's boundary lies relative to the other solid. A piece that lies on the other's
/// boundary faces either the same way as the face it lies on, or the opposite way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Side {
    Inside,
    Outside,
    OnSame,
    OnOpposite,
}

/// In place of a vertex, where an intersection curve stops and no vertex is.
const LOST: usize = usize::MAX;

/// The pool's vertex at p, a point good to within tol: an existing one within reach, or else a new one.
/// Both solids and every intersection draw their vertices here, which is how coincidences become identities.
///
/// A vertex is a ball as wide as its tolerance, and two vertices are one where their balls overlap: within the sum
/// of their tolerances, less the TOL by which every point is uncertain anyway, so that exact points still have to
/// be within TOL. A vertex that takes in a looser one grows to hold it.
fn vertex(pool: &mut Solid, p: V3, tol: f64) -> usize {
    match (0..pool.verts.len()).find(|&v| pool.verts[v].dist(p) < pool.vtol(v) + tol - TOL) {
        Some(v) => {
            if tol > TOL {
                pool.vtols[v] = pool.vtols[v].max(pool.verts[v].dist(p) + tol);
            }
            v
        }
        None => {
            pool.verts.push(p);
            pool.vtols.push(tol);
            pool.verts.len() - 1
        }
    }
}

/// The pool's edge along a curve from v0 to v1, and whether it is stored running that way. An edge already in the
/// pool between the same vertices and through the same midpoint is reused, so a piece of curve found twice (by two
/// pairs of faces, or as an edge of both solids) becomes one shared edge.
fn edge(pool: &mut Solid, curve: &Curve, (t0, t1): (f64, f64), (v0, v1): (usize, usize), tol: f64) -> (usize, bool) {
    let new = Edge { curve: curve.clone(), t0, t1, v0, v1, tol };
    let same = |e: &Edge| (e.v0.min(e.v1), e.v0.max(e.v1)) == (v0.min(v1), v0.max(v1)) && e.dist(new.mid()) < (10.0 * TOL).max(e.tol + tol);
    match pool.edges.iter().position(same) {
        Some(i) => {
            pool.edges[i].tol = pool.edges[i].tol.max(tol);
            (i, pool.edges[i].v0 == v0)
        }
        None => {
            pool.edges.push(new);
            (pool.edges.len() - 1, true)
        }
    }
}

/// Cut two solids along their intersection. Returns the shared pool of vertices and edges, and every piece of
/// every face with its owner (0 for a, 1 for b) and its side of the other solid.
pub fn imprint(a: &Solid, b: &Solid) -> Result<(Solid, Vec<(usize, Face, Side)>), String> {
    let (solids, regs, mut pool) = ([a, b], [a.regions(), b.regions()], Solid::default());
    let mut own = [vec![], vec![]]; // each solid's vertices, as pool vertices
    for s in 0..2 {
        own[s] = (0..solids[s].verts.len()).map(|v| vertex(&mut pool, solids[s].verts[v], solids[s].vtol(v))).collect::<Vec<usize>>();
    }

    // 1. Vertices of the intersection: the points where an edge of one solid pierces a face of the other.
    let mut cuts = [vec![vec![]; a.edges.len()], vec![vec![]; b.edges.len()]];
    let mut hits: BTreeMap<(usize, usize, usize), Vec<usize>> = BTreeMap::new(); // (solid, its edge, the other's face)
    let (mut flat, uses) = (vec![], [a.uses(), b.uses()]);
    let boxes = [a, b].map(|s| s.edges.iter().map(Edge::bounds).collect::<Vec<Bounds>>());
    for s in 0..2 {
        let other = solids[1 - s];
        for (ei, e) in solids[s].edges.iter().enumerate() {
            // only a face whose box the edge's box meets can be pierced by the edge, or hold it
            for fi in regs[1 - s].tree.overlapping(boxes[s][ei]) {
                let face = &other.faces[fi];
                let Some(crossings) = pierce(&e.curve, e.t0, e.t1, &face.surf) else {
                    // The edge lies in this face's surface. That matters, unless both of the edge's own faces only
                    // touch the surface there, the way a cylinder lying on a table touches it along a line.
                    let touches = |g: usize| {
                        let (mine, same) = (solids[s].faces[g].surf, regs[s][g].grid.iter().all(|q| face.surf.sdf(q.1).abs() < TOL));
                        !same && mine.normal(e.mid()).cross(face.surf.normal(e.mid())).len() < 1e-6
                    };
                    if !uses[s][ei].iter().all(|u| touches(u.0)) {
                        flat.push((s, ei, fi));
                    }
                    continue;
                };
                for t in crossings {
                    if other.locate(face, &regs[1 - s][fi], e.curve.eval(t)) != Where::Out {
                        let v = vertex(&mut pool, e.curve.eval(t), TOL);
                        cuts[s][ei].push((t, v));
                        hits.entry((s, ei, fi)).or_default().push(v);
                    }
                }
            }
        }
    }

    // An edge that lies in a face's surface pierces nothing, yet it may cross that face's edges: two edges can cross
    // inside a plane that holds both faces of one of them, or where a face runs smoothly into the next. So wherever
    // an edge lies in a face of the other solid, look for the points where it meets that face's edges.
    let near = boxes.clone().map(Tree::new);
    for (ea, edge_a) in a.edges.iter().enumerate() {
        for eb in near[1].overlapping(boxes[0][ea]) {
            let (edge_b, lies) = (&b.edges[eb], |s: usize, e: usize, other: usize| uses[1 - s][other].iter().any(|u| flat.contains(&(s, e, u.0))));
            if !lies(0, ea, eb) && !lies(1, eb, ea) {
                continue;
            }
            for t in meet(edge_a, edge_b) {
                let v = vertex(&mut pool, edge_a.curve.eval(t), TOL);
                cuts[0][ea].push((t, v));
                cuts[1][eb].push((edge_b.param(edge_a.curve.eval(t)), v));
                uses[1][eb].iter().for_each(|&(f, _)| hits.entry((0, ea, f)).or_default().push(v));
                uses[0][ea].iter().for_each(|&(f, _)| hits.entry((1, eb, f)).or_default().push(v));
            }
        }
    }

    // 2. The curves where a face of one solid crosses a face of the other. They become edges below, once the old
    // edges are cut, because they can show that an edge must be cut where nothing pierced it.
    let mut found = vec![];
    for (fa, face_a) in a.faces.iter().enumerate() {
        for fb in regs[1].tree.overlapping((regs[0][fa].lo, regs[0][fa].hi)) {
            let (face_b, ra, rb) = (&b.faces[fb], &regs[0][fa], &regs[1][fb]);
            let (lo, hi) = (ra.lo.max(rb.lo), ra.hi.min(rb.hi));
            // nothing to find if the faces are apart, or if they lie in the same surface (then they overlap, not cross)
            if lo.max(hi) != hi || ra.grid.iter().all(|g| face_b.surf.sdf(g.1).abs() < TOL) {
                continue;
            }
            // the curve can only stop at a point where an edge of one face pierces the other face
            let from_a = face_a.loops.iter().flatten().filter_map(|c| hits.get(&(0, c.0, fb)));
            let from_b = face_b.loops.iter().flatten().filter_map(|c| hits.get(&(1, c.0, fa)));
            let mut ends: Vec<usize> = from_a.chain(from_b).flatten().copied().collect();
            ends.sort();
            ends.dedup();
            let (curves, touching) = face_face(&mut pool, (a, face_a, ra), (b, face_b, rb), &ends, lo, hi)?;
            // Where the surfaces touch, curves cross and stop. If an edge runs through that point (an edge that only
            // touches the other surface there, and so pierces nothing), the edge must stop there as well.
            for v in touching {
                let p = pool.verts[v];
                for s in 0..2 {
                    for e in near[s].overlapping(pad((p, p), 10.0 * TOL)) {
                        if solids[s].edges[e].dist(p) < (10.0 * TOL).max(solids[s].edges[e].tol) {
                            cuts[s][e].push((solids[s].edges[e].param(p), v));
                        }
                    }
                }
            }
            found.push((fa, fb, curves));
        }
    }

    // 3. Cut every edge at those points. The pieces go into the pool, and chains[s][e] lists the pieces of edge e.
    let mut chains = [vec![], vec![]];
    for s in 0..2 {
        for (ei, e) in solids[s].edges.iter().enumerate() {
            let mut stops = std::mem::take(&mut cuts[s][ei]);
            stops.extend([(e.t0, own[s][e.v0]), (e.t1, own[s][e.v1])]);
            stops.sort_by(|x, y| x.0.total_cmp(&y.0));
            stops.dedup_by_key(|x| x.1);
            chains[s].push(stops.windows(2).map(|w| edge(&mut pool, &e.curve, (w[0].0, w[1].0), (w[0].1, w[1].1), e.tol)).collect::<Vec<_>>());
        }
    }
    // and the curves of step 2 become edges, the scars of the faces they cross
    let (mut scars, mut lies_on) = ([vec![vec![]; a.faces.len()], vec![vec![]; b.faces.len()]], BTreeMap::new());
    for (fa, fb, curves) in found {
        for (curve, t0, t1, v0, v1) in curves {
            let id = edge(&mut pool, &curve, (t0, t1), (v0, v1), TOL).0;
            scars[0][fa].push(id);
            scars[1][fb].push(id);
            lies_on.entry(id).or_insert([fa, fb]); // the scar lies on face fa of a and face fb of b
        }
    }

    // 4. Cut every face along its scars, and find on which side of the other solid each piece lies.
    let mut pieces = vec![];
    for s in 0..2 {
        for (fi, face) in solids[s].faces.iter().enumerate() {
            let chain = |&(e, fwd): &(usize, bool)| -> Vec<(usize, bool)> {
                if fwd { chains[s][e].clone() } else { chains[s][e].iter().rev().map(|&(i, f)| (i, !f)).collect() }
            };
            let loops: Vec<Vec<(usize, bool)>> = face.loops.iter().map(|l| l.iter().flat_map(chain).collect()).collect();
            let mut cut = std::mem::take(&mut scars[s][fi]);
            cut.sort();
            cut.dedup();
            cut.retain(|c| !loops.iter().flatten().any(|h| h.0 == *c)); // a scar along the face's own boundary cuts nothing
            let base = regs[s][fi].base;
            if cut.is_empty() {
                // a face that nothing cuts is still the shape it was, and the flattening of it is at hand
                let side = side_of(Face { loops, ..face.clone() }, regs[s][fi].interior(), None, solids[1 - s], &regs[1 - s]);
                pieces.push((s, side.0, side.1));
                continue;
            }
            for part in split(&pool, face, base, loops, cut) {
                let q = pool.region(&part, Some(base)).interior();
                let scar = part.loops.iter().flatten().find_map(|&(e, fwd)| lies_on.get(&e).map(|f| (e, fwd, f[1 - s])));
                let by_edge = scar.and_then(|(e, fwd, g)| across(&pool, &part, (e, fwd), (solids[1 - s], g, &regs[1 - s][g])));
                let side = side_of(part, q, by_edge, solids[1 - s], &regs[1 - s]);
                pieces.push((s, side.0, side.1));
            }
        }
    }
    Ok((pool, pieces))
}

/// The pieces of the curve where two faces cross: (curve, t0, t1, start vertex, end vertex) for each, and the
/// vertices at which the two surfaces touch, where branches of the curve cross. An error if part of the curve
/// cannot be followed.
fn face_face(
    pool: &mut Solid,
    (a, face_a, ra): (&Solid, &Face, &Region),
    (b, face_b, rb): (&Solid, &Face, &Region),
    ends: &[usize],
    lo: V3,
    hi: V3,
) -> Result<(Vec<(Curve, f64, f64, usize, usize)>, Vec<usize>), String> {
    let (sa, sb) = (face_a.surf, face_b.surf);
    // Trace the whole curve through every known point of it. Each end vertex is one. A closed loop that crosses no
    // edge has none, so unless both surfaces are planes (which meet in a line), probe for those as well.
    let mut seeds: Vec<V3> = ends.iter().map(|&v| pool.verts[v]).collect();
    if !matches!((sa, sb), (Surface::Plane(_), Surface::Plane(_))) {
        seeds.extend(probe(&sa, ra, &sb).into_iter().chain(probe(&sb, rb, &sa)));
    }
    let mut curves: Vec<(Curve, [V3; 2])> = vec![]; // each curve, with the two points at which its tracing stopped
    let (mut ends, mut touching) = (ends.to_vec(), vec![]);
    for seed in seeds {
        if !curves.iter().any(|(c, _)| c.eval(c.param(seed)).dist(seed) < 1e-6) {
            if let Some((pts, nodes)) = trace(&sa, &sb, seed, lo, hi) {
                let tips = [pts[0], pts[pts.len() - 1]];
                curves.push((recognize(pts, &sa, &sb), tips));
                // where the surfaces touch, branches of the curve cross: every branch through the point stops there
                touching.extend(nodes.into_iter().map(|p| vertex(pool, p, TOL)));
            }
        }
    }
    touching.sort();
    touching.dedup();
    ends.extend(&touching);
    ends.sort();
    ends.dedup();
    let mut pieces = vec![];
    for (c, tips) in curves {
        // the end vertices that lie on this curve, in order along it
        let near = |v: usize, t: f64| c.eval(t).dist(pool.verts[v]) < (10.0 * TOL).max(pool.vtol(v));
        let on_curve = |&v: &usize| Some((c.param(pool.verts[v]), v)).filter(|&(t, _)| near(v, t));
        let mut stops: Vec<(f64, usize)> = ends.iter().filter_map(on_curve).collect();
        if c.period().is_none() {
            // An open curve was followed until it left the box around both faces. Where it stopped is a stop too,
            // one with no vertex (unless a vertex is right there: a curve may end at the apex of a cone).
            for (tip, none) in tips.into_iter().zip([LOST, LOST - 1]) {
                if !stops.iter().any(|&(_, v)| pool.verts.get(v).is_some_and(|q| q.dist(tip) < 1e-5)) {
                    stops.push((c.param(tip), none));
                }
            }
        }
        stops.sort_by(|x, y| x.0.total_cmp(&y.0));
        if let Some(period) = c.period() {
            // An edge needs two different ends, so a loop needs at least two vertices: make them up if need be.
            if stops.is_empty() {
                stops.push((0.0, vertex(pool, c.eval(0.0), TOL)));
            }
            if stops.len() == 1 {
                stops.push((stops[0].0 + 0.5 * period, vertex(pool, c.eval(stops[0].0 + 0.5 * period), TOL)));
            }
            stops.push((stops[0].0 + period, stops[0].1));
        }
        // between two neighbouring stops the curve is all inside both faces or not: its midpoint tells which
        for w in stops.windows(2) {
            let mid = c.eval(0.5 * (w[0].0 + w[1].0));
            let places = (a.locate(face_a, ra, mid), b.locate(face_b, rb, mid));
            if w[0].1.max(w[1].1) >= LOST - 1 {
                // A stretch inside both faces is an edge of the result, and an edge runs from vertex to vertex. If
                // the curve just stopped instead, it stopped where the surfaces touch, and the rest of it is lost.
                // (Strictly inside: a curve that only brushes the rim of a face on its way past has lost nothing.)
                if w[0].1 != w[1].1 && places == (Where::In, Where::In) {
                    return Err("the solids touch without crossing where an intersection curve stops, which this kernel does not handle".into());
                }
            } else if w[0].1 != w[1].1 && places.0 != Where::Out && places.1 != Where::Out {
                pieces.push((c.clone(), w[0].0, w[1].0, w[0].1, w[1].1));
            }
        }
    }
    Ok((pieces, touching))
}

/// Cut a face along new edges.
///
/// The old boundary and the cuts form a map drawn on the surface, and its countries are the pieces. Walk every
/// border with the country on the left: at each vertex, take the first way out clockwise from the way you came in.
fn split(pool: &Solid, face: &Face, base: P2, loops: Vec<Vec<(usize, bool)>>, mut cuts: Vec<usize>) -> Vec<Face> {
    // A cut that dangles (one end touching nothing else) separates nothing: drop it.
    loop {
        let mut degree: BTreeMap<usize, usize> = BTreeMap::new();
        let ends = cuts.iter().flat_map(|&c| [pool.edges[c].v0, pool.edges[c].v1]);
        loops.iter().flatten().map(|&h| pool.ends(h).0).chain(ends).for_each(|v| *degree.entry(v).or_default() += 1);
        let before = cuts.len();
        cuts.retain(|&c| degree[&pool.edges[c].v0] > 1 && degree[&pool.edges[c].v1] > 1);
        if cuts.len() == before {
            break;
        }
    }
    // Half-edges: the boundary one way (the face is on its left), every cut both ways (the face is on both sides).
    let mut half: Vec<(usize, bool)> = loops.concat();
    half.extend(cuts.iter().flat_map(|&c| [(c, true), (c, false)]));
    // Which way a half-edge sets out: toward a point a little way along it. (Not its tangent: an arc may leave a
    // vertex exactly along the line it meets there, and only a little further on does it show which side it is on.)
    let leaving = |(e, fwd): (usize, bool)| {
        let (edge, step) = (&pool.edges[e], 1e-3 * (pool.edges[e].t1 - pool.edges[e].t0));
        let (from, to) = if fwd { (edge.t0, edge.t0 + step) } else { (edge.t1, edge.t1 - step) };
        (edge.curve.eval(to) - edge.curve.eval(from)).unit()
    };
    let (mut used, mut borders) = (vec![false; half.len()], vec![]);
    for first in 0..half.len() {
        let (mut border, mut at) = (vec![], first);
        while !used[at] {
            used[at] = true;
            border.push(half[at]);
            let v = pool.ends(half[at]).1;
            // The clockwise angle, seen from outside, from the way back to a way out; straight back is a full turn.
            // Directions are flattened onto the tangent plane first: at the apex of a cone they leave it at a slant.
            let n = face.normal(pool.verts[v]);
            let flat = |d: V3| d - n * d.dot(n);
            let back = flat(leaving((half[at].0, !half[at].1)));
            let turn = |i: &usize| {
                let d = flat(leaving(half[*i]));
                let angle = -n.dot(back.cross(d)).atan2(back.dot(d));
                if angle < 1e-9 { angle + TAU } else { angle }
            };
            let ways = (0..half.len()).filter(|&i| pool.ends(half[i]).0 == v);
            at = ways.min_by(|i, j| turn(i).total_cmp(&turn(j))).unwrap_or(first);
        }
        borders.push(border);
    }
    // A border walked counter-clockwise (seen from outside) goes around a piece; one walked clockwise goes around a
    // hole. Flattened into the (u, v) plane that is the sign of the area. A hole belongs to the smallest piece around it.
    borders.retain(|b| b.len() > 1);
    let flat = |b: &Vec<(usize, bool)>| pool.region(&Face { loops: vec![b.clone()], ..face.clone() }, Some(base)).polys.remove(0);
    let polys: Vec<Vec<P2>> = borders.iter().map(flat).collect();
    let size: Vec<f64> = polys.iter().map(|p| if face.flip { -area(p) } else { area(p) }).collect();
    let outer: Vec<usize> = (0..borders.len()).filter(|&i| size[i] > 0.0).collect();
    let mut parts: Vec<Face> = outer.iter().map(|&i| Face { loops: vec![borders[i].clone()], ..face.clone() }).collect();
    for i in (0..borders.len()).filter(|&i| size[i] <= 0.0) {
        // (the piece that fills the hole has the hole's own outline, and so the same area: it is not the one)
        let q = [0.5 * (polys[i][0][0] + polys[i][1][0]), 0.5 * (polys[i][0][1] + polys[i][1][1])];
        let around = (0..outer.len()).filter(|&k| size[outer[k]] > -size[i] * (1.0 + 1e-9) && inside(&polys[outer[k]], q));
        if let Some(k) = around.min_by(|&j, &k| size[outer[j]].total_cmp(&size[outer[k]])) {
            parts[k].loops.push(borders[i].clone());
        }
    }
    parts
}

/// Which way a piece goes from one of its scars: into the other solid, or out of it. The scar lies on a face g of
/// the other solid, and the piece lies to the left of the scar as its loop runs (seen from outside). Step that way
/// across the scar's middle: against g's outward normal is into the other solid. Nothing but the scar and the two
/// surfaces is asked, so it is right for pieces however thin. None where the surfaces are close to tangent there,
/// or where the scar's middle is not well inside g: on g's rim another face of the other solid has a say too.
fn across(pool: &Solid, part: &Face, (e, fwd): (usize, bool), (other, g, reg): (&Solid, usize, &Region)) -> Option<Side> {
    let (edge, t) = (&pool.edges[e], 0.5 * (pool.edges[e].t0 + pool.edges[e].t1));
    let (m, along) = (edge.curve.eval(t), edge.curve.deriv(t).unit() * if fwd { 1.0 } else { -1.0 });
    if other.locate(&other.faces[g], reg, m) != Where::In {
        return None;
    }
    let k = part.normal(m).cross(along).dot(other.faces[g].normal(m));
    (k.abs() > 1e-3).then_some(if k < 0.0 { Side::Inside } else { Side::Outside })
}

/// On which side of the other solid does a piece of face lie? One point strictly inside the piece, at (u, v) = q,
/// answers for all of it, because the piece crosses none of the other solid's boundary: whether it lies on a face
/// of the other solid, and if not, whether it is inside. Where the piece has a scar, the scar answers the second
/// question instead (`across`): a point chosen inside the flattened outline of a very thin piece may miss it.
fn side_of(part: Face, q: Option<P2>, by_edge: Option<Side>, other: &Solid, regs: &Regions) -> (Face, Side) {
    let Some(q) = q else { return (part, by_edge.unwrap_or(Side::Outside)) };
    let p = part.surf.eval(q[0], q[1]);
    for (face, reg) in regs.tree.overlapping(pad((p, p), TOL)).into_iter().map(|f| (&other.faces[f], &regs[f])) {
        if face.surf.sdf(p).abs() < TOL && other.locate(face, reg, p) != Where::Out {
            let side = if part.normal(p).dot(face.normal(p)) > 0.0 { Side::OnSame } else { Side::OnOpposite };
            return (part, side);
        }
    }
    let side = by_edge.unwrap_or_else(|| if other.inside(regs, p) { Side::Inside } else { Side::Outside });
    (part, side)
}

/// Combine two solids.
pub fn boolean(a: &Solid, b: &Solid, op: BoolOp) -> Result<Solid, String> {
    let (mut pool, pieces) = imprint(a, b)?;
    for (owner, face, side) in pieces {
        match (op, owner, side) {
            // Where the two boundaries coincide, a's piece stands for both.
            (BoolOp::Union, _, Side::Outside) | (BoolOp::Union, 0, Side::OnSame) => pool.faces.push(face),
            (BoolOp::Intersection, _, Side::Inside) | (BoolOp::Intersection, 0, Side::OnSame) => pool.faces.push(face),
            (BoolOp::Difference, 0, Side::Outside) | (BoolOp::Difference, 0, Side::OnOpposite) => pool.faces.push(face),
            // What b removes from a leaves b's skin behind as the wall of the cavity, facing the other way.
            (BoolOp::Difference, 1, Side::Inside) => pool.faces.push(face.reversed()),
            _ => {}
        }
    }
    pool.simplify();
    // If the pieces do not close up, say so rather than hand back a broken solid.
    let hint = "the solids probably touch somewhere without crossing, which this kernel does not handle";
    pool.check().map_err(|e| format!("the boolean did not produce a solid ({e}): {hint}"))?;
    Ok(pool)
}
