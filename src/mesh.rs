//! Tessellation: triangles for the eyes, and for STL. The solid itself stays exact.
use crate::{geom::*, math::*, topo::*};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// A triangle mesh: corner positions, the solid's outward normal at each, triangles as three corner indices, and
/// for every triangle the face of the solid it came from.
#[derive(Clone, Debug, Default)]
pub struct Mesh {
    pub pos: Vec<V3>,
    pub normal: Vec<V3>,
    pub tris: Vec<[usize; 3]>,
    pub face: Vec<usize>,
}

/// Cut a polygon with holes into triangles, by clipping ears. The triangles index into the polygons' points taken
/// end to end, and turn the same way as the first polygon.
pub fn triangulate(polys: &[Vec<P2>]) -> Vec<[usize; 3]> {
    let pts = polys.concat();
    let turn = |a: usize, b: usize, c: usize| (pts[b][0] - pts[a][0]) * (pts[c][1] - pts[a][1]) - (pts[b][1] - pts[a][1]) * (pts[c][0] - pts[a][0]);
    let sign = area(&polys[0]).signum();
    // Join each hole to the outline by a bridge, walked there and back, so that one ring goes around everything.
    let mut ring: Vec<usize> = (0..polys[0].len()).collect();
    let mut first = ring.len();
    let starts = polys.iter().scan(0, |at, p| Some((std::mem::replace(at, *at + p.len()), p.len()))).skip(1);
    let holes: Vec<(usize, usize)> = starts.flat_map(|(at, n)| (0..n).map(move |k| (at + k, at + (k + 1) % n))).collect();
    for hole in &polys[1..] {
        let ids: Vec<usize> = (first..first + hole.len()).collect();
        first += hole.len();
        // The bridge is the shortest corner-to-corner segment that leaves its ring corner on the polygon's side
        // (between the two ring edges that meet there) and crosses no edge on the way, of the ring or of any hole.
        let dist = |&(i, j): &(usize, usize)| (pts[ring[i]][0] - pts[ids[j]][0]).hypot(pts[ring[i]][1] - pts[ids[j]][1]);
        let mut pairs: Vec<(usize, usize)> = (0..ring.len()).flat_map(|i| (0..ids.len()).map(move |j| (i, j))).collect();
        pairs.sort_by(|x, y| dist(x).total_cmp(&dist(y)));
        let clear = |&&(i, j): &&(usize, usize)| {
            let (n, a, b) = (ring.len(), ring[i], ids[j]);
            let (prev, next) = (ring[(i + n - 1) % n], ring[(i + 1) % n]);
            let (left_of_in, left_of_out) = (sign * turn(prev, a, b) > 0.0, sign * turn(a, next, b) > 0.0);
            let inward = if sign * turn(prev, a, next) > 0.0 { left_of_in && left_of_out } else { left_of_in || left_of_out };
            let mut edges = (0..n).map(|k| (ring[k], ring[(k + 1) % n])).chain(holes.iter().copied());
            inward && !edges.any(|(c, d)| turn(a, b, c) * turn(a, b, d) < 0.0 && turn(c, d, a) * turn(c, d, b) < 0.0)
        };
        if let Some(&(i, j)) = pairs.iter().find(clear) {
            let detour: Vec<usize> = ids[j..].iter().chain(&ids[..=j]).copied().chain([ring[i]]).collect();
            ring.splice(i + 1..i + 1, detour);
        }
    }
    // An ear is a corner that turns the right way and whose triangle holds no other corner: cut it off, repeat.
    let (mut tris, mut from) = (vec![], 0);
    while ring.len() > 2 {
        let n = ring.len();
        let corner = |i: usize| (ring[(i + n - 1) % n], ring[i], ring[(i + 1) % n]);
        let is_ear = |&i: &usize| {
            let (a, b, c) = corner(i);
            let holds = |p: usize| sign * turn(a, b, p) >= 0.0 && sign * turn(b, c, p) >= 0.0 && sign * turn(c, a, p) >= 0.0;
            sign * turn(a, b, c) > 0.0 && ring.iter().all(|&p| [pts[a], pts[b], pts[c]].contains(&pts[p]) || !holds(p))
        };
        // if no corner qualifies the polygon is degenerate: cut any corner off so that the loop still ends
        let i = (0..n).map(|k| (from + k) % n).find(is_ear).unwrap_or(from % n);
        let (a, b, c) = corner(i);
        if sign * turn(a, b, c) > 0.0 {
            tris.push([a, b, c]);
        }
        ring.remove(i);
        from = (i + n - 2) % (n - 1);
    }
    tris
}

/// Split the triangles of a curved face until the middle of every side is within `tol` of the surface.
/// A midpoint is shared by the triangles on both sides of it, so no crack can open. The sides on the face's
/// boundary are never split, because the neighbouring face has to meet them point for point.
fn subdivide(s: &Surface, uv: &mut Vec<P2>, pos: &mut Vec<V3>, todo: Vec<[usize; 3]>, fixed: &BTreeSet<(usize, usize)>, tol: f64) -> Vec<[usize; 3]> {
    // first come, first split: if the work has to stop early, every part of the face is equally fine
    let (mut todo, mut mids, mut done) = (VecDeque::from(todo), BTreeMap::new(), vec![]);
    while let Some(t) = todo.pop_front() {
        let mid: [Option<usize>; 3] = [0, 1, 2].map(|k| {
            let side = (t[k].min(t[(k + 1) % 3]), t[k].max(t[(k + 1) % 3]));
            *mids.entry(side).or_insert_with(|| {
                let q = [0.5 * (uv[side.0][0] + uv[side.1][0]), 0.5 * (uv[side.0][1] + uv[side.1][1])];
                let p = s.eval(q[0], q[1]);
                if fixed.contains(&side) || p.dist(pos[side.0].lerp(pos[side.1], 0.5)) <= tol || uv.len() > 500_000 {
                    return None;
                }
                uv.push(q);
                pos.push(p);
                Some(uv.len() - 1)
            })
        });
        // turn the triangle so that a split side comes first and an unsplit one, if there is one, last
        let all = mid.iter().all(|m| m.is_some());
        let Some(k) = (0..3).find(|&k| mid[k].is_some() && (all || mid[(k + 2) % 3].is_none())) else {
            done.push(t);
            continue;
        };
        let (a, b, c) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]);
        match (mid[k], mid[(k + 1) % 3], mid[(k + 2) % 3]) {
            (Some(ab), Some(bc), Some(ca)) => todo.extend([[a, ab, ca], [ab, b, bc], [ca, bc, c], [ab, bc, ca]]),
            (Some(ab), Some(bc), None) => todo.extend([[ab, b, bc], [a, ab, bc], [a, bc, c]]),
            (Some(ab), ..) => todo.extend([[a, ab, c], [ab, b, c]]),
            _ => done.push(t),
        }
    }
    done
}

impl Solid {
    /// Triangles that stay within `tol` of the true surfaces. An edge is sampled once for both the faces that share
    /// it, so the mesh is watertight.
    pub fn mesh(&self, tol: f64) -> Mesh {
        let (mut mesh, uses) = (Mesh::default(), self.uses());
        for (fi, face) in self.faces.iter().enumerate() {
            // an arc of radius r sampled every `da` radians strays r (1 - cos(da / 2)) from its chords
            let step = |e: usize| match self.edges[e].curve {
                Curve::Circle(_, r) => (2.0 * (1.0 - (tol / r).min(1.0)).acos()).clamp(0.01, 0.8),
                _ => 1.0,
            };
            let sides = |e: usize| uses[e].iter().map(|u| self.faces[u.0].surf).collect::<Vec<Surface>>();
            let flat = |l: &Vec<(usize, bool)>| l.iter().map(|&c| self.coedge(c, step(c.0), &sides(c.0))).collect();
            let loops: Vec<Vec<Vec<V3>>> = face.loops.iter().map(flat).collect();
            let reg = Region::new(&face.surf, None, &loops);
            let (mut uv, mut pos, mut tris) = (reg.polys.concat(), reg.pts.concat(), triangulate(&reg.polys));
            if !matches!(face.surf, Surface::Plane(_)) {
                let (mut fixed, mut first) = (BTreeSet::new(), 0);
                for poly in &reg.polys {
                    fixed.extend((0..poly.len()).map(|i| (first + i, first + (i + 1) % poly.len())).map(|(i, j)| (i.min(j), i.max(j))));
                    first += poly.len();
                }
                tris = subdivide(&face.surf, &mut uv, &mut pos, tris, &fixed, tol);
            }
            let base = mesh.pos.len();
            mesh.normal.extend(pos.iter().map(|&p| face.normal(p)));
            mesh.pos.extend(pos);
            mesh.tris.extend(tris.iter().map(|t| t.map(|i| i + base)));
            mesh.face.extend(tris.iter().map(|_| fi));
        }
        mesh
    }
}

impl Mesh {
    /// The mesh as an ASCII STL file, the format 3D printers read.
    pub fn stl(&self) -> String {
        let mut out = String::from("solid nanogon\n");
        for t in &self.tris {
            let [a, b, c] = t.map(|i| self.pos[i]);
            let n = (b - a).cross(c - a).unit();
            out += &format!("facet normal {} {} {}\nouter loop\n", n.x, n.y, n.z);
            out += &[a, b, c].map(|p| format!("vertex {} {} {}\n", p.x, p.y, p.z)).concat();
            out += "endloop\nendfacet\n";
        }
        out + "endsolid nanogon\n"
    }
}
