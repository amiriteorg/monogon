//! The `monogon` command: run a shape script, say what came out, and write it to files.
use monogon_cli::*;
use std::path::Path;
use std::process::ExitCode;

const HELP: &str = "monogon: a lean industrial B-rep CAD kernel

usage: monogon <script.ngon | -e 'script'> [-o file]... [--verify N] [--view AROUND,UP]

  -e 'script'       take the script from the command line instead of a file
  -o file           write the solid: .step (exact, for other CAD programs), .stl (triangles),
                    .svg (a drawing) or .json (what the viewer in the blog post reads)
  --verify N        test the solid against its recipe at N random points, and fail if they disagree
  --view A,U        the direction the .svg is drawn from, in degrees (default 35,25)

the language:
  (box x y z)  (cylinder r h)  (cone r0 r1 h)  (sphere r)  (torus R r)
  (extrude h [x y] [x y bulge] ...)      a profile pushed up; bulge 1 makes an arc of half a turn
  (revolve degrees [r z] [r z] ...)      a profile spun around the z axis
  (move x y z shape)  (rotate ax ay az degrees shape)  (rx d shape)  (ry d shape)  (rz d shape)
  (+ a b ...)  (- a b ...)  (& a b ...)  union, difference, intersection
  (def name value)  (for i from to expression)  (circle r)  + - * / sin cos tan sqrt pi

example:
  monogon -e '(- (box 60 40 10) (move 30 20 0 (cylinder 8 10)))' -o part.step -o part.svg";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match work(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("monogon: {e}");
            ExitCode::FAILURE
        }
    }
}

fn work(args: &[String]) -> Result<(), String> {
    let (mut script, mut outputs, mut verify, mut view) = (None, vec![], 0, (35.0, 25.0));
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        let mut value = |what: &str| rest.next().cloned().ok_or(format!("{arg} needs {what}"));
        match arg.as_str() {
            "-h" | "--help" => {
                println!("{HELP}");
                return Ok(());
            }
            "-e" => script = Some(value("a script")?),
            "-o" => outputs.push(value("a file name")?),
            "--verify" => verify = value("a number of points")?.parse().map_err(|_| "--verify needs a number of points")?,
            "--view" => {
                let angles: Vec<f64> = value("two angles")?.split(',').filter_map(|a| a.parse().ok()).collect();
                let [around, up] = angles[..] else { return Err("--view needs two angles, like 35,25".into()) };
                view = (around, up);
            }
            path => script = Some(std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?),
        }
    }
    let shape = run(&script.ok_or(HELP)?)?;
    print!("{}", report(&shape, verify)?);
    let solid = shape.realize()?;
    for path in outputs {
        let name = Path::new(&path).file_stem().and_then(|s| s.to_str()).unwrap_or("monogon");
        let text = match Path::new(&path).extension().and_then(|e| e.to_str()) {
            Some("step" | "stp") => solid.step(name),
            Some("stl") => solid.mesh(fine(&solid)).stl(),
            Some("svg") => svg(&solid, 640.0, view.0, view.1),
            Some("json") => json(&solid, fine(&solid), &[]),
            _ => return Err(format!("{path}: write .step, .stl, .svg or .json")),
        };
        std::fs::write(&path, text).map_err(|e| format!("{path}: {e}"))?;
        println!("wrote     {path}");
    }
    Ok(())
}
