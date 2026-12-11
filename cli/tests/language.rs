//! The little language, the report, and the files the command writes.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use monogon_cli::*;

fn volume(src: &str) -> f64 {
    run(src).unwrap().realize().unwrap().mass().volume
}

#[test]
fn scripts() {
    let pi = std::f64::consts::PI;
    assert!((volume("(box 2 3 4)") - 24.0).abs() < 1e-9);
    assert!((volume("(- (box 6 4 1) (move 3 2 0 (cylinder 1 1)))") - (24.0 - pi)).abs() < 1e-9);
    assert!((volume("(def r (/ 6 3)) ; a comment\n(sphere r)") - 32.0 / 3.0 * pi).abs() < 1e-9);
    assert!((volume("(extrude 2 (circle 1))") - 2.0 * pi).abs() < 1e-9);
    assert!((volume("(extrude 1 [0 0] [4 0] [4 3])") - 6.0).abs() < 1e-9);
    assert!((volume("(revolve 360 [0 0] [1 0] [1 2] [0 2])") - 2.0 * pi).abs() < 1e-9);
    assert!((volume("(revolve 90 [1 0] [2 0] [2 1] [1 1])") - 0.75 * pi).abs() < 1e-9);
    // four holes on a circle, drilled with a loop
    let flange = "(def disc (cylinder 10 2))\n(- disc (for i 0 4 (rz (* i 90) (move 6 0 0 (cylinder 1 2)))))";
    assert!((volume(flange) - (200.0 * pi - 8.0 * pi)).abs() < 1e-7);
    assert!((volume("(& (box 2 2 2) (move 1 1 1 (box 2 2 2)))") - 1.0).abs() < 1e-9);
    assert!((volume("(+ (box 1 1 1) (move 0 0 1 (box 1 1 (- 3 (* 2 (cos 60))))))") - 3.0).abs() < 1e-9);
}

#[test]
fn mistakes_are_explained() {
    for (src, part) in [
        ("", "empty"),
        ("(box 1 2)", "needs 3 numbers"),
        ("(blob 1)", "no such function"),
        ("(box 1 1 1", "never closed"),
        ("(box 1 1 1))", "closes nothing"),
        ("(sphere r)", "r is not defined"),
        ("(+ 1 2)", "must end with a shape"),
        ("(move 1 2 3 4)", "must be a shape"),
        ("(extrude 1 [0 0] [1])", "a point is"),
    ] {
        let error = run(src).err().unwrap_or_else(|| panic!("{src:?} should be refused"));
        assert!(error.contains(part), "{src:?}: {error:?} should mention {part:?}");
    }
    assert!(run("(box 1 1 -1)").unwrap().realize().is_err(), "a recipe can be written down and still be impossible");
}

#[test]
fn report_and_files() {
    let shape = run("(- (box 60 40 10) (move 30 20 0 (cylinder 8 10)))").unwrap();
    let text = report(&shape, 200).unwrap();
    for part in [
        "1 shell, genus 1",
        "12 vertices, 18 edges, 8 faces, 2 rings",
        "V - E + F - R = 0",
        "2 cylinder, 6 plane",
        "box       (0, 0, 0) to (60, 40, 10)",
        "all agree",
    ] {
        assert!(text.contains(part), "the report should say {part:?}:\n{text}");
    }
    let solid = shape.realize().unwrap();
    let picture = svg(&solid, 400.0, 35.0, 25.0);
    assert!(picture.starts_with("<svg") && picture.contains("<path") && picture.trim_end().ends_with("</svg>"));
    // the triangles of a face must meet without antialiased seams, or a dark page shows through between them
    assert!(picture.contains("shape-rendering=\"crispEdges\""), "the faces should be drawn with crisp edges");
    // the picture is framed by the solid: its longer side is the size asked for, and the other is no longer than it needs
    let side = |name: &str| picture.split_once(&format!(" {name}=\"")).unwrap().1.split_once('"').unwrap().0.parse::<f64>().unwrap();
    assert!((side("width") - 400.0).abs() < 0.01 && side("height") > 150.0 && side("height") < 300.0, "{} by {}", side("width"), side("height"));
    // a tall solid is as tall as asked and narrower, and no solid at all is still a picture
    let tall = svg(&run("(cylinder 1 10)").unwrap().realize().unwrap(), 400.0, 35.0, 25.0);
    let side = |name: &str| tall.split_once(&format!(" {name}=\"")).unwrap().1.split_once('"').unwrap().0.parse::<f64>().unwrap();
    assert!((side("height") - 400.0).abs() < 0.01 && side("width") < 200.0, "{} by {}", side("width"), side("height"));
    let nothing = run("(& (box 1 1 1) (move 5 0 0 (box 1 1 1)))").unwrap().realize().unwrap();
    let empty = svg(&nothing, 400.0, 35.0, 25.0);
    assert!(nothing.faces.is_empty() && empty.starts_with("<svg") && !empty.contains("NaN") && !empty.contains("inf"), "{empty}");
    let data = json(&solid, fine(&solid), &[]);
    assert!(data.starts_with('{') && data.ends_with('}') && data.contains("\"kind\":\"cylinder\""));
    // what the web page receives: a solid, or an error it can show
    assert!(answer("(sphere 1)").starts_with("{\"ok\":true"));
    assert!(answer("(sphere").starts_with("{\"ok\":false"));
    let inside = answer("(def a (box 2 2 2))\n(pieces a (move 1 1 1 (box 2 2 2)))");
    assert!(inside.contains("a outside") && inside.contains("b inside"), "{}", &inside[..200.min(inside.len())]);
}

/// A solid that disagrees with its recipe must not be reported, drawn or written as if it were right.
#[test]
fn a_solid_that_fails_the_referee_is_an_error() {
    assert_eq!(verdict(0, 200), Ok("200 random points against the recipe: all agree".to_string()));
    let error = verdict(3, 200).unwrap_err();
    assert!(error.contains("3 of 200") && error.contains("bug"), "{error}");
}
