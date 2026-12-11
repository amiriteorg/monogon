//! A plate with a hole and a knob, from Rust: build the recipe, realize it, ask it questions, write it out.
//!
//!     cargo run --release --example quickstart
use monogon::*;

fn main() -> Result<(), String> {
    // A shape is a recipe. Nothing is computed on these three lines.
    let plate = Shape::cuboid(60.0, 40.0, 10.0);
    let hole = Shape::cylinder(8.0, 10.0).translate(30.0, 20.0, 0.0);
    let knob = Shape::sphere(6.0).translate(10.0, 10.0, 12.0);
    let part = plate - hole + knob;

    // Now it is: an exact solid, checked as it is made.
    let solid = part.realize()?;
    let topology = solid.check()?;
    println!("{} faces, {} edges, {} vertices, {} handle", topology.faces, topology.edges, topology.verts, topology.genus);
    for face in &solid.faces {
        println!("  a {}{}", face.surf.name(), if face.flip { ", seen from inside" } else { "" });
    }

    // Measured from its edges, with no triangles involved.
    let mass = solid.mass();
    println!("volume {:.6}, area {:.6}, centre of mass {:?}", mass.volume, mass.area, mass.centroid);
    println!("the centre of the hole is in the part: {}", solid.contains(v3(30.0, 20.0, 5.0)));

    // The kernel's own referee: the solid against its recipe at ten thousand random points.
    println!("points where solid and recipe disagree: {}", part.verify(10_000)?);

    // And out: STEP for other CAD programs, STL for a printer.
    let dir = std::env::temp_dir();
    std::fs::write(dir.join("quickstart.step"), solid.step("quickstart")).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("quickstart.stl"), solid.mesh(0.05).stl()).map_err(|e| e.to_string())?;
    println!("wrote quickstart.step and quickstart.stl to {}", dir.display());
    Ok(())
}
