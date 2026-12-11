//! STEP export (ISO 10303-21, application protocol 214): the file every other CAD system can open.
//!
//! A STEP file is a list of numbered records that refer to one another. Its records for a solid are the very things
//! this kernel is made of (a face is a surface with loops of oriented edges, an edge is a curve between two
//! vertices), so writing one is mostly a matter of numbering.
use crate::{geom::*, math::*, topo::*};

/// The records written so far. Adding one returns its reference, "#n".
struct Step(Vec<String>);

/// A real number as STEP wants it: with a decimal point, and without an exponent.
fn num(x: f64) -> String {
    format!("{:.12}", x + 0.0).trim_end_matches('0').to_string()
}

fn flag(yes: bool) -> &'static str {
    if yes { ".T." } else { ".F." }
}

impl Step {
    fn add(&mut self, record: String) -> String {
        self.0.push(record);
        format!("#{}", self.0.len())
    }

    fn point(&mut self, p: V3) -> String {
        self.add(format!("CARTESIAN_POINT('',({},{},{}))", num(p.x), num(p.y), num(p.z)))
    }

    fn dir(&mut self, d: V3) -> String {
        self.add(format!("DIRECTION('',({},{},{}))", num(d.x), num(d.y), num(d.z)))
    }

    /// A frame: STEP stores the origin, z and x, and works out y for itself.
    fn axes(&mut self, f: &Frame) -> String {
        let (o, z, x) = (self.point(f.o), self.dir(f.z), self.dir(f.x));
        self.add(format!("AXIS2_PLACEMENT_3D('',{o},{z},{x})"))
    }
}

impl Solid {
    /// The solid as the text of a STEP file, in millimetres.
    pub fn step(&self, name: &str) -> String {
        let (mut s, name) = (Step(vec![]), name.replace(['\'', '\\'], ""));
        // A shell with negative volume is the wall of a cavity. STEP wants it written facing outward like any other
        // shell and then marked as reversed, so its faces are turned over here.
        let shells: Vec<(Vec<usize>, Solid)> = self.shells().into_iter().map(|faces| (faces.clone(), self.part(&faces))).collect();
        let void: Vec<bool> = shells.iter().map(|(_, part)| part.mass().volume < 0.0).collect();
        let mut verts = vec![];
        for &p in &self.verts {
            let p = s.point(p);
            verts.push(s.add(format!("VERTEX_POINT('',{p})")));
        }
        let mut edges = vec![];
        for e in &self.edges {
            let curve = match &e.curve {
                Curve::Line(o, d) => {
                    let (o, d) = (s.point(*o), s.dir(*d));
                    let v = s.add(format!("VECTOR('',{d},1.)"));
                    s.add(format!("LINE('',{o},{v})"))
                }
                Curve::Circle(f, r) => {
                    let f = s.axes(f);
                    s.add(format!("CIRCLE('',{f},{})", num(*r)))
                }
                Curve::Isect(..) => {
                    // STEP has no record for "where these two surfaces cross", so the curve goes out as a cubic
                    // spline through points of the edge (two to a chord) that leaves each along the curve's own
                    // tangent. With the distance travelled as the spline's parameter, that is, in Bezier form, each
                    // point with a control point a third of the way to its neighbour on either side.
                    let ts: Vec<f64> = e.stops(1.0).windows(2).flat_map(|w| [w[0], 0.5 * (w[0] + w[1])]).chain([e.t1]).collect();
                    let pts: Vec<V3> = ts.iter().map(|&t| e.curve.eval(t)).collect();
                    let (n, mut far, mut ctrl) = (pts.len() - 1, vec![0.0], vec![]);
                    pts.windows(2).for_each(|w| far.push(far[far.len() - 1] + w[0].dist(w[1])));
                    for i in 0..=n {
                        let along = e.curve.deriv(ts[i]).unit() * (1.0 / 3.0);
                        let before = (i > 0).then(|| s.point(pts[i] - along * (far[i] - far[i - 1])));
                        let after = (i < n).then(|| s.point(pts[i] + along * (far[i + 1] - far[i])));
                        ctrl.extend([before, Some(s.point(pts[i])), after].into_iter().flatten());
                    }
                    let mults: Vec<&str> = (0..=n).map(|i| if i == 0 || i == n { "4" } else { "3" }).collect();
                    let knots: Vec<String> = far.iter().map(|&x| num(x)).collect();
                    let (ctrl, mults, knots) = (ctrl.join(","), mults.join(","), knots.join(","));
                    s.add(format!("B_SPLINE_CURVE_WITH_KNOTS('',3,({ctrl}),.UNSPECIFIED.,.F.,.F.,({mults}),({knots}),.UNSPECIFIED.)"))
                }
            };
            edges.push(s.add(format!("EDGE_CURVE('',{},{},{curve},.T.)", verts[e.v0], verts[e.v1])));
        }
        let mut solids = vec![];
        let mut cavities = vec![];
        for (k, (faces, part)) in shells.iter().enumerate() {
            let mut ids = vec![];
            for &fi in faces {
                let face = if void[k] { self.faces[fi].reversed() } else { self.faces[fi].clone() };
                let mut bounds = vec![];
                for (i, lp) in face.loops.iter().enumerate() {
                    let uses: Vec<String> = lp.iter().map(|&(e, fwd)| s.add(format!("ORIENTED_EDGE('',*,*,{},{})", edges[e], flag(fwd)))).collect();
                    let lp = s.add(format!("EDGE_LOOP('',({}))", uses.join(",")));
                    bounds.push(s.add(format!("{}('',{lp},.T.)", if i == 0 { "FACE_OUTER_BOUND" } else { "FACE_BOUND" })));
                }
                // STEP has a record for each of the five surfaces. Its cone must widen along its axis, so one that
                // narrows is written upside down.
                let (frame, kind, sizes) = match face.surf {
                    Surface::Plane(f) => (f, "PLANE", vec![]),
                    Surface::Cone(f, r, 0.0) => (f, "CYLINDRICAL_SURFACE", vec![r]),
                    Surface::Cone(f, r, a) => (Frame { z: f.z * a.signum(), ..f }, "CONICAL_SURFACE", vec![r, a.abs()]),
                    Surface::Torus(f, 0.0, r) => (f, "SPHERICAL_SURFACE", vec![r]),
                    Surface::Torus(f, big, r) => (f, "TOROIDAL_SURFACE", vec![big, r]),
                };
                let (f, sizes) = (s.axes(&frame), sizes.iter().map(|&x| format!(",{}", num(x))).collect::<String>());
                let surf = s.add(format!("{kind}('',{f}{sizes})"));
                ids.push(s.add(format!("ADVANCED_FACE('',({}),{surf},{})", bounds.join(","), flag(!face.flip))));
            }
            let shell = s.add(format!("CLOSED_SHELL('',({}))", ids.join(",")));
            if void[k] {
                cavities.push((s.add(format!("ORIENTED_CLOSED_SHELL('',*,{shell},.F.)")), part.verts[0]));
            } else {
                solids.push((shell, part));
            }
        }
        // each solid lump, with the cavities that lie inside it
        let mut breps = vec![];
        for (shell, part) in solids {
            let inner: Vec<&str> = cavities.iter().filter(|c| part.contains(c.1)).map(|c| c.0.as_str()).collect();
            let brep = if inner.is_empty() {
                format!("MANIFOLD_SOLID_BREP('',{shell})")
            } else {
                format!("BREP_WITH_VOIDS('',{shell},({}))", inner.join(","))
            };
            breps.push(s.add(brep));
        }
        // The paperwork every STEP file needs: a product, its shape, and the units the numbers are in.
        let app = s.add("APPLICATION_CONTEXT('core data for automotive mechanical design processes')".into());
        s.add(format!("APPLICATION_PROTOCOL_DEFINITION('international standard','automotive_design',2000,{app})"));
        let context = s.add(format!("PRODUCT_CONTEXT('',{app},'mechanical')"));
        let product = s.add(format!("PRODUCT('{name}','{name}','',({context}))"));
        let formation = s.add(format!("PRODUCT_DEFINITION_FORMATION('','',{product})"));
        let design = s.add(format!("PRODUCT_DEFINITION_CONTEXT('part definition',{app},'design')"));
        let definition = s.add(format!("PRODUCT_DEFINITION('design','',{formation},{design})"));
        let shape = s.add(format!("PRODUCT_DEFINITION_SHAPE('','',{definition})"));
        let mm = s.add("(LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MILLI.,.METRE.))".into());
        let radian = s.add("(NAMED_UNIT(*) PLANE_ANGLE_UNIT() SI_UNIT($,.RADIAN.))".into());
        let steradian = s.add("(NAMED_UNIT(*) SI_UNIT($,.STERADIAN.) SOLID_ANGLE_UNIT())".into());
        let accuracy = s.add(format!("UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE({}),{mm},'distance_accuracy_value','')", num(TOL)));
        let units = format!("GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT(({accuracy})) GLOBAL_UNIT_ASSIGNED_CONTEXT(({mm},{radian},{steradian}))");
        let space = s.add(format!("(GEOMETRIC_REPRESENTATION_CONTEXT(3) {units} REPRESENTATION_CONTEXT('',''))"));
        let origin = s.axes(&Frame::WORLD);
        let rep = s.add(format!("ADVANCED_BREP_SHAPE_REPRESENTATION('',({origin},{}),{space})", breps.join(",")));
        s.add(format!("SHAPE_DEFINITION_REPRESENTATION({shape},{rep})"));
        let data: String = s.0.iter().enumerate().map(|(i, record)| format!("#{} = {record};\n", i + 1)).collect();
        let header =
            format!("FILE_DESCRIPTION(('nanogon'),'2;1');\nFILE_NAME('{name}.step','1970-01-01T00:00:00',(''),(''),'nanogon','nanogon','');");
        let schema = "FILE_SCHEMA(('AUTOMOTIVE_DESIGN { 1 0 10303 214 1 1 1 1 }'));";
        format!("ISO-10303-21;\nHEADER;\n{header}\n{schema}\nENDSEC;\nDATA;\n{data}ENDSEC;\nEND-ISO-10303-21;\n")
    }
}
