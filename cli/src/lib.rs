//! Everything around the kernel: a little language for describing shapes, a report, and pictures.
//!
//! None of this is part of the kernel's line count. The language is a handful of functions in parentheses:
//!
//! ```text
//! (def plate (box 60 40 10))
//! (def hole  (move 30 20 0 (cylinder 5 10)))
//! (- plate hole)
//! ```
use monogon::*;
use std::collections::BTreeMap;
use std::fmt::Write;

mod draw;
pub use draw::svg;

#[derive(Clone)]
pub enum Value {
    Num(f64),
    Shape(Shape),
    List(Vec<Value>),
}

pub enum Expr {
    Num(f64),
    Name(String),
    Call(Vec<Expr>),
    List(Vec<Expr>),
}

/// Split a script into parentheses, brackets and words. A semicolon starts a comment.
fn tokens(src: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for line in src.lines() {
        let mut word = String::new();
        for ch in line.split(';').next().unwrap_or("").chars().chain([' ']) {
            if "()[]".contains(ch) || ch.is_whitespace() {
                if !word.is_empty() {
                    out.push(std::mem::take(&mut word));
                }
                if !ch.is_whitespace() {
                    out.push(ch.to_string());
                }
            } else {
                word.push(ch);
            }
        }
    }
    out
}

fn read(tokens: &[String], at: &mut usize) -> Result<Expr, String> {
    let token = tokens.get(*at).ok_or("the script ends in the middle of an expression")?;
    *at += 1;
    match token.as_str() {
        open @ ("(" | "[") => {
            let (close, mut items) = (if open == "(" { ")" } else { "]" }, vec![]);
            while tokens.get(*at).ok_or(format!("a {open} is never closed"))? != close {
                items.push(read(tokens, at)?);
            }
            *at += 1;
            Ok(if open == "(" { Expr::Call(items) } else { Expr::List(items) })
        }
        ")" | "]" => Err(format!("a {token} closes nothing")),
        word => Ok(word.parse().map(Expr::Num).unwrap_or_else(|_| Expr::Name(word.to_string()))),
    }
}

pub fn parse(src: &str) -> Result<Vec<Expr>, String> {
    let (tokens, mut at, mut program) = (tokens(src), 0, vec![]);
    while at < tokens.len() {
        program.push(read(&tokens, &mut at)?);
    }
    Ok(program)
}

type Env = BTreeMap<String, Value>;

fn num(v: &Value) -> Result<f64, String> {
    match v {
        Value::Num(x) => Ok(*x),
        _ => Err("expected a number".into()),
    }
}

/// Every shape in a value: the shape itself, or all the shapes in a list (of lists).
fn shapes(v: &Value, into: &mut Vec<Shape>) -> Result<(), String> {
    match v {
        Value::Shape(s) => into.push(s.clone()),
        Value::List(items) => items.iter().try_for_each(|item| shapes(item, into))?,
        Value::Num(_) => return Err("expected a shape, found a number".into()),
    }
    Ok(())
}

/// A profile from points written [x y] or [x y bulge], given one by one or as a list.
fn profile(args: &[Value]) -> Result<Profile, String> {
    let mut corners = vec![];
    for arg in args {
        let Value::List(items) = arg else { return Err("a profile is made of points like [x y] or [x y bulge]".into()) };
        match items.first() {
            Some(Value::List(_)) => corners.extend(profile(items)?.0),
            _ => {
                let n: Vec<f64> = items.iter().map(num).collect::<Result<_, _>>()?;
                if n.len() < 2 || n.len() > 3 {
                    return Err("a point is [x y] or [x y bulge]".into());
                }
                corners.push(([n[0], n[1]], n.get(2).copied().unwrap_or(0.0)));
            }
        }
    }
    Ok(Profile(corners))
}

fn eval(expr: &Expr, env: &mut Env) -> Result<Value, String> {
    let items = match expr {
        Expr::Num(x) => return Ok(Value::Num(*x)),
        Expr::Name(name) => return env.get(name).cloned().ok_or(format!("{name} is not defined")),
        Expr::List(items) => return Ok(Value::List(items.iter().map(|e| eval(e, env)).collect::<Result<_, _>>()?)),
        Expr::Call(items) => items,
    };
    let Some(Expr::Name(name)) = items.first() else { return Err("an expression starts with the name of a function".into()) };
    // the two forms that do not simply evaluate their arguments
    match (name.as_str(), &items[1..]) {
        ("def", [Expr::Name(var), value]) => {
            let value = eval(value, env)?;
            env.insert(var.clone(), value.clone());
            return Ok(value);
        }
        ("for", [Expr::Name(var), from, to, body]) => {
            let (from, to) = (num(&eval(from, env)?)?, num(&eval(to, env)?)?);
            let mut out = vec![];
            for i in from.round() as i64..to.round() as i64 {
                env.insert(var.clone(), Value::Num(i as f64));
                out.push(eval(body, env)?);
            }
            return Ok(Value::List(out));
        }
        _ => {}
    }
    let args: Vec<Value> = items[1..].iter().map(|e| eval(e, env)).collect::<Result<_, _>>()?;
    call(name, &args).map_err(|e| format!("({name} ...): {e}"))
}

fn call(name: &str, args: &[Value]) -> Result<Value, String> {
    let n: Vec<f64> = args.iter().filter_map(|a| num(a).ok()).collect();
    let all_numbers = n.len() == args.len();
    let need = |count: usize| if n.len() >= count { Ok(()) } else { Err(format!("needs {count} numbers")) };
    let last = || match args.last() {
        Some(Value::Shape(s)) => Ok(s.clone()),
        _ => Err("the last argument must be a shape".to_string()),
    };
    let fold = |op: fn(Shape, Shape) -> Shape| {
        let mut all = vec![];
        args.iter().try_for_each(|a| shapes(a, &mut all))?;
        all.into_iter().reduce(op).map(Value::Shape).ok_or("needs at least one shape".to_string())
    };
    let shape = |s: Shape| Ok(Value::Shape(s));
    match name {
        "+" | "-" | "*" | "/" if all_numbers && !n.is_empty() => Ok(Value::Num(match (name, n.len()) {
            ("-", 1) => -n[0],
            ("+", _) => n.iter().sum(),
            ("*", _) => n.iter().product(),
            ("-", _) => n[0] - n[1..].iter().sum::<f64>(),
            _ => n[0] / n[1..].iter().product::<f64>(),
        })),
        "sin" | "cos" | "tan" | "sqrt" => {
            need(1)?;
            Ok(Value::Num(match name {
                "sin" => n[0].to_radians().sin(),
                "cos" => n[0].to_radians().cos(),
                "tan" => n[0].to_radians().tan(),
                _ => n[0].sqrt(),
            }))
        }
        "+" | "union" => fold(|a, b| a + b),
        "-" | "difference" => fold(|a, b| a - b),
        "&" | "intersection" => fold(|a, b| a & b),
        "box" => need(3).and_then(|_| shape(Shape::cuboid(n[0], n[1], n[2]))),
        "cylinder" => need(2).and_then(|_| shape(Shape::cylinder(n[0], n[1]))),
        "cone" => need(3).and_then(|_| shape(Shape::cone(n[0], n[1], n[2]))),
        "sphere" => need(1).and_then(|_| shape(Shape::sphere(n[0]))),
        "torus" => need(2).and_then(|_| shape(Shape::torus(n[0], n[1]))),
        "circle" => need(1).map(|_| {
            Value::List(vec![
                Value::List(vec![Value::Num(n[0]), Value::Num(0.0), Value::Num(1.0)]),
                Value::List(vec![Value::Num(-n[0]), Value::Num(0.0), Value::Num(1.0)]),
            ])
        }),
        "extrude" => need(1).and_then(|_| shape(Shape::extrude(profile(&args[1..])?, n[0]))),
        "revolve" => need(1).and_then(|_| shape(Shape::revolve(profile(&args[1..])?, n[0].to_radians()))),
        "move" => need(3).and_then(|_| shape(last()?.translate(n[0], n[1], n[2]))),
        "rotate" => need(4).and_then(|_| shape(last()?.rotate(v3(n[0], n[1], n[2]), n[3]))),
        "rx" | "ry" | "rz" => need(1).and_then(|_| shape(last()?.rotate([V3::X, V3::Y, V3::Z][(name.as_bytes()[1] - b'x') as usize], n[0]))),
        _ => Err("no such function".into()),
    }
}

/// Run a script. Its value is the value of its last expression, which must be a shape.
pub fn run(src: &str) -> Result<Shape, String> {
    let mut env = Env::from([("pi".to_string(), Value::Num(std::f64::consts::PI))]);
    let mut value = Err("the script is empty".to_string());
    for expr in parse(src)? {
        value = Ok(eval(&expr, &mut env)?);
    }
    match value? {
        Value::Shape(shape) => Ok(shape),
        _ => Err("the script must end with a shape".into()),
    }
}

fn round(x: f64) -> f64 {
    let r = (x * 1e9).round() / 1e9;
    if r == 0.0 { 0.0 } else { r }
}

/// What the kernel knows about a solid, as lines of text.
pub fn report(shape: &Shape, verify: usize) -> Result<String, String> {
    let solid = shape.realize()?;
    let (t, m, (lo, hi)) = (solid.check()?, solid.mass(), solid.bbox());
    let mut kinds: BTreeMap<&str, usize> = BTreeMap::new();
    solid.faces.iter().for_each(|f| *kinds.entry(f.surf.name()).or_default() += 1);
    let kinds: Vec<String> = kinds.iter().map(|(k, n)| format!("{n} {k}")).collect();
    let mut out = String::new();
    let chi = (t.verts + t.faces) as i64 - (t.edges + t.rings) as i64;
    let _ = writeln!(out, "solid     {} shell{}, genus {}", t.shells, if t.shells == 1 { "" } else { "s" }, t.genus);
    let _ = writeln!(out, "topology  {} vertices, {} edges, {} faces, {} rings", t.verts, t.edges, t.faces, t.rings);
    let _ = writeln!(out, "euler     V - E + F - R = {chi} = 2 (S - G) = 2 ({} - {})", t.shells, t.genus);
    let _ = writeln!(out, "faces     {}", kinds.join(", "));
    let _ = writeln!(out, "volume    {}", round(m.volume));
    let _ = writeln!(out, "area      {}", round(m.area));
    if !solid.faces.is_empty() {
        let _ = writeln!(out, "centroid  ({}, {}, {})", round(m.centroid.x), round(m.centroid.y), round(m.centroid.z));
        let _ = writeln!(out, "box       ({}, {}, {}) to ({}, {}, {})", round(lo.x), round(lo.y), round(lo.z), round(hi.x), round(hi.y), round(hi.z));
    }
    if verify > 0 {
        let _ = writeln!(out, "verified  {}", verdict(shape.verify(verify)?, verify)?);
    }
    Ok(out)
}

/// What the referee found, as a line of the report. Or an error: a solid that is not its recipe's must not be
/// reported, drawn or written out as if it were.
pub fn verdict(wrong: usize, points: usize) -> Result<String, String> {
    match wrong {
        0 => Ok(format!("{points} random points against the recipe: all agree")),
        _ => Err(format!("the solid disagrees with its recipe at {wrong} of {points} random points: that is a bug in the kernel")),
    }
}

/// A mesh tolerance that suits a solid: a thousandth of its size.
pub fn fine(solid: &Solid) -> f64 {
    let (lo, hi) = solid.bbox();
    1e-3 * lo.dist(hi).max(1e-9)
}

fn numbers(out: &mut String, key: &str, values: impl Iterator<Item = f64>) {
    let list: Vec<String> = values.map(|x| format!("{}", (x * 1e6).round() / 1e6)).collect();
    let _ = write!(out, "\"{key}\":[{}]", list.join(","));
}

/// A solid as JSON for the viewer in the blog post: a mesh, the edges as polylines, and a line about every face.
/// With `pieces`, the faces are those of two solids cut along their intersection, each labelled with its owner
/// and its side of the other solid: the inside of a boolean, before anything is thrown away.
pub fn json(solid: &Solid, tol: f64, labels: &[String]) -> String {
    let (mesh, mut out) = (solid.mesh(tol), String::from("{"));
    numbers(&mut out, "pos", mesh.pos.iter().flat_map(|p| [p.x, p.y, p.z]));
    out.push(',');
    numbers(&mut out, "normal", mesh.normal.iter().flat_map(|p| [p.x, p.y, p.z]));
    out.push(',');
    numbers(&mut out, "tris", mesh.tris.iter().flatten().map(|&i| i as f64));
    out.push(',');
    numbers(&mut out, "face", mesh.face.iter().map(|&i| i as f64));
    let uses = solid.uses();
    let edges: Vec<String> = (0..solid.edges.len())
        .map(|e| {
            let on: Vec<Surface> = uses[e].iter().map(|u| solid.faces[u.0].surf).collect();
            let (kind, step) = match solid.edges[e].curve {
                Curve::Line(..) => ("line", 1.0),
                Curve::Circle(_, r) => ("circle", (2.0 * (1.0 - (tol / r).min(1.0)).acos()).clamp(0.01, 0.8)),
                Curve::Isect(..) => ("isect", 1.0),
            };
            let mut line = format!("{{\"kind\":\"{kind}\",");
            numbers(&mut line, "p", solid.coedge((e, true), step, &on).iter().flat_map(|p| [p.x, p.y, p.z]));
            line + "}"
        })
        .collect();
    let _ = write!(out, ",\"edges\":[{}]", edges.join(","));
    let faces: Vec<String> = solid
        .faces
        .iter()
        .enumerate()
        .map(|(i, f)| {
            let label = labels.get(i).cloned().unwrap_or_default();
            format!("{{\"kind\":\"{}\",\"flip\":{},\"loops\":{},\"label\":\"{label}\"}}", f.surf.name(), f.flip, f.loops.len())
        })
        .collect();
    let _ = write!(out, ",\"faces\":[{}],\"verts\":{}}}", faces.join(","), solid.verts.len());
    out
}

/// The pieces two solids cut each other into, as one (open) collection of faces with labels like "a outside".
pub fn pieces(a: &Solid, b: &Solid) -> Result<(Solid, Vec<String>), String> {
    let (mut pool, pieces) = imprint(a, b)?;
    let mut labels = vec![];
    for (owner, face, side) in pieces {
        let side = match side {
            Side::Inside => "inside",
            Side::Outside => "outside",
            Side::OnSame => "on, facing the same way",
            Side::OnOpposite => "on, facing the other way",
        };
        labels.push(format!("{} {side}", if owner == 0 { "a" } else { "b" }));
        pool.faces.push(face);
    }
    pool.compact();
    Ok((pool, labels))
}

/// What the browser gets back for a script: the report and the solid, or the error.
pub fn answer(src: &str) -> String {
    let escape = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n");
    let reply = || -> Result<String, String> {
        // "(pieces a b)" as the last expression asks for the inside of a boolean rather than a solid
        if let Some(rest) = src.trim_end().strip_suffix(')').and_then(|s| s.rfind("(pieces ").map(|at| (at, s))) {
            let (at, body) = rest;
            let args = parse(&body[at + 8..])?;
            let mut env = Env::from([("pi".to_string(), Value::Num(std::f64::consts::PI))]);
            for expr in parse(&body[..at])? {
                eval(&expr, &mut env)?;
            }
            let [a, b] = &args[..] else { return Err("(pieces a b) takes two shapes".into()) };
            let (Value::Shape(a), Value::Shape(b)) = (eval(a, &mut env)?, eval(b, &mut env)?) else {
                return Err("(pieces a b) takes two shapes".into());
            };
            let (a, b) = (a.realize()?, b.realize()?);
            let (pool, labels) = pieces(&a, &b)?;
            let tol = fine(&a).max(fine(&b));
            return Ok(format!("{{\"ok\":true,\"report\":\"\",\"solid\":{}}}", json(&pool, tol, &labels)));
        }
        let shape = run(src)?;
        let solid = shape.realize()?;
        let (text, t, m) = (report(&shape, 300)?, solid.check()?, solid.mass());
        // a first line like "; tol 0.5" asks for a coarser or finer mesh than usual
        let tol = src.lines().next().and_then(|l| l.strip_prefix("; tol ")).and_then(|x| x.trim().parse().ok()).unwrap_or(fine(&solid));
        let info = format!(
            "{{\"verts\":{},\"edges\":{},\"faces\":{},\"rings\":{},\"shells\":{},\"genus\":{},\"volume\":{},\"area\":{}}}",
            t.verts, t.edges, t.faces, t.rings, t.shells, t.genus, m.volume, m.area
        );
        Ok(format!(
            "{{\"ok\":true,\"report\":\"{}\",\"info\":{info},\"solid\":{},\"step\":\"{}\"}}",
            escape(&text),
            json(&solid, tol, &[]),
            escape(&solid.step("monogon"))
        ))
    };
    reply().unwrap_or_else(|e| format!("{{\"ok\":false,\"error\":\"{}\"}}", escape(&e)))
}

/// The functions a web page needs: one to get memory for the script, one to run it, one to give memory back.
/// The answer comes back as a pointer to four bytes of length followed by that many bytes of JSON.
#[cfg(target_arch = "wasm32")]
mod web {
    #[unsafe(no_mangle)]
    pub extern "C" fn alloc(len: usize) -> *mut u8 {
        Box::leak(vec![0u8; len].into_boxed_slice()).as_mut_ptr()
    }

    /// # Safety
    /// `ptr` must come from `alloc(len)` and hold `len` bytes of UTF-8.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn run(ptr: *const u8, len: usize) -> *const u8 {
        let src = String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(ptr, len) }).into_owned();
        let reply = super::answer(&src).into_bytes();
        let mut out = (reply.len() as u32).to_le_bytes().to_vec();
        out.extend(reply);
        Box::leak(out.into_boxed_slice()).as_ptr()
    }

    /// # Safety
    /// `ptr` and `len` must describe memory handed out by `alloc` or `run`, which is not used again.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn free(ptr: *mut u8, len: usize) {
        drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, len)) });
    }
}
