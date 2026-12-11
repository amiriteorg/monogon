//! A picture of a solid: shaded faces with the edges and outlines inked in, as SVG.
//!
//! The faces come from the mesh. The ink comes from the solid: its edges are real edges, not triangle sides, and the
//! outline of a curved face is where its normal turns away from the eye.
use nanogon::*;
use std::fmt::Write;

/// Draw a solid as seen from a direction given by two angles in degrees: around the z axis, and up from the ground.
/// The longer side of the picture is `width`.
pub fn svg(solid: &Solid, width: f64, around: f64, up: f64) -> String {
    let ((lo, hi), (az, el)) = (solid.bbox(), (around.to_radians(), up.to_radians()));
    let size = lo.dist(hi).max(1e-9);
    let mesh = solid.mesh(1e-3 * size);
    // the eye looks along -toward; `right` and `above` span the picture plane
    let toward = v3(el.cos() * az.cos(), el.cos() * az.sin(), el.sin());
    let right = v3(-az.sin(), az.cos(), 0.0);
    let above = toward.cross(right);
    let light = (toward + above * 0.9 - right * 0.6).unit();
    // Frame the picture by the solid: its longer side is `width`, and the other is as long as the solid needs.
    let reach =
        |axis: V3| mesh.pos.iter().map(|p| p.dot(axis)).fold(None, |r: Option<(f64, f64)>, x| Some(r.map_or((x, x), |(a, b)| (a.min(x), b.max(x)))));
    let (margin, (x0, x1), (y0, y1)) = (0.03 * width, reach(right).unwrap_or((0.0, 1.0)), reach(above).unwrap_or((0.0, 1.0)));
    let scale = (width - 2.0 * margin) / (x1 - x0).max(y1 - y0).max(1e-9);
    let (wide, tall) = ((x1 - x0) * scale + 2.0 * margin, (y1 - y0) * scale + 2.0 * margin);
    let flat = |p: V3| [margin + (p.dot(right) - x0) * scale, margin + (y1 - p.dot(above)) * scale];

    // Is p hidden behind the solid? Walk from p toward the eye and see whether a triangle is in the way.
    let tris: Vec<[V3; 3]> = mesh.tris.iter().map(|t| t.map(|i| mesh.pos[i])).collect();
    let hidden = |p: V3| {
        tris.iter().any(|[a, b, c]| {
            // Moller-Trumbore: solve p + t * toward = a + u (b - a) + v (c - a)
            let (e1, e2) = (*b - *a, *c - *a);
            let h = toward.cross(e2);
            let det = e1.dot(h);
            if det.abs() < 1e-14 {
                return false;
            }
            let (s, q) = (p - *a, (p - *a).cross(e1));
            let (u, v, t) = (s.dot(h) / det, toward.dot(q) / det, e2.dot(q) / det);
            u > 1e-9 && v > 1e-9 && u + v < 1.0 - 1e-9 && t > 1e-4 * size
        })
    };

    // Faces: the triangles that face the eye, far ones first so that near ones paint over them.
    let mut faces: Vec<(f64, String)> = vec![];
    for t in &mesh.tris {
        let [a, b, c] = t.map(|i| mesh.pos[i]);
        let n = (mesh.normal[t[0]] + mesh.normal[t[1]] + mesh.normal[t[2]]).unit();
        if (b - a).cross(c - a).dot(toward) <= 0.0 {
            continue;
        }
        let shade = 0.55 + 0.45 * n.dot(light).max(0.0);
        let grey = |base: f64| (base * shade).round() as u8;
        let ([pa, pb, pc], rgb) = ([a, b, c].map(flat), format!("rgb({},{},{})", grey(226.0), grey(232.0), grey(240.0)));
        let path =
            format!("<path d=\"M{:.2} {:.2}L{:.2} {:.2}L{:.2} {:.2}Z\" fill=\"{rgb}\" stroke=\"{rgb}\"/>", pa[0], pa[1], pb[0], pb[1], pc[0], pc[1]);
        faces.push(((a + b + c).dot(toward), path));
    }
    faces.sort_by(|x, y| x.0.total_cmp(&y.0));

    // Ink: short pieces of line, each drawn only if its middle can be seen.
    let mut ink = String::new();
    let mut stroke = |a: V3, b: V3, lift: V3| {
        if !hidden((a + b) * 0.5 + lift) {
            let (pa, pb) = (flat(a), flat(b));
            let _ = write!(ink, "M{:.2} {:.2}L{:.2} {:.2}", pa[0], pa[1], pb[0], pb[1]);
        }
    };
    let uses = solid.uses();
    for (e, edge) in solid.edges.iter().enumerate() {
        let on: Vec<Surface> = uses[e].iter().map(|u| solid.faces[u.0].surf).collect();
        let normals: Vec<V3> = uses[e].iter().map(|u| solid.faces[u.0].normal(edge.mid())).collect();
        // an edge where one face runs smoothly into the next is no corner, and a drawing leaves it out
        if normals.len() == 2 && normals[0].dot(normals[1]) > 0.9999 {
            continue;
        }
        // lift an edge off the surface a little, away from its faces, so that it does not hide behind itself
        let out = normals.iter().fold(V3::ZERO, |a, &b| a + b).unit();
        for w in solid.coedge((e, true), 0.05, &on).windows(2) {
            stroke(w[0], w[1], (out + toward) * (2e-3 * size));
        }
    }
    // Outlines: on each triangle of a curved face, the line where the normal is at right angles to the view.
    for t in &mesh.tris {
        let side = t.map(|i| mesh.normal[i].dot(toward));
        let mut ends = vec![];
        for k in 0..3 {
            let (i, j) = (k, (k + 1) % 3);
            if (side[i] < 0.0) != (side[j] < 0.0) {
                ends.push(mesh.pos[t[i]].lerp(mesh.pos[t[j]], side[i] / (side[i] - side[j])));
            }
        }
        if let [a, b] = ends[..] {
            let n = (mesh.normal[t[0]] + mesh.normal[t[1]] + mesh.normal[t[2]]).unit();
            stroke(a, b, (n + toward) * (2e-3 * size));
        }
    }

    let mut out =
        format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {wide:.2} {tall:.2}\" width=\"{wide:.2}\" height=\"{tall:.2}\">\n");
    // (crisp edges: antialiased triangles leave hairlines between them, and whatever is behind the picture shows through)
    let _ = writeln!(out, "<g stroke-width=\"0.6\" stroke-linejoin=\"round\" shape-rendering=\"crispEdges\">");
    faces.iter().for_each(|f| out.push_str(&f.1));
    let _ = writeln!(out, "</g>\n<path d=\"{ink}\" fill=\"none\" stroke=\"#1c2733\" stroke-width=\"1.4\" stroke-linecap=\"round\"/>\n</svg>");
    out
}
