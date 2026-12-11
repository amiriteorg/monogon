<p align="center"><img src="assets/icon.svg" width="72" height="72" alt=""></p>

<h1 align="center">monogon</h1>

<p align="center">
  <b>A B-rep CAD kernel that is working its way to industrial strength, and staying lean on the way.</b><br>
  It starts from <a href="https://github.com/amiriteorg/nanogon">nanogon</a>, the 2,000-line kernel that teaches how
  one works,<br>and takes on what nanogon left out, one hard problem at a time.
</p>

<p align="center">
  <a href="#where-it-stands">Where it stands</a> ·
  <a href="#use-it">Use it</a> ·
  <a href="#how-it-is-checked">How it is checked</a> ·
  <a href="#the-line-budget">The line budget</a>
</p>

<p align="center">
  <a href="https://github.com/amiriteorg/monogon/actions/workflows/agent-verify.yml"><img src="https://github.com/amiriteorg/monogon/actions/workflows/agent-verify.yml/badge.svg" alt="checks"></a>
  <img src="https://img.shields.io/badge/kernel-1%2C999_lines-1a57a8" alt="kernel: 1,999 lines">
  <img src="https://img.shields.io/badge/dependencies-none-1a57a8" alt="dependencies: none">
  <img src="https://img.shields.io/badge/unsafe-forbidden-1a57a8" alt="unsafe: forbidden">
  <a href="LICENSE"><img src="https://img.shields.io/badge/licence-MIT-1a57a8" alt="licence: MIT"></a>
</p>

<p align="center"><img src="assets/bracket.svg" width="520" alt="A pillow block: a base plate with two bolt holes and a bored housing"></p>

monogon made this part, and drew this picture of it, from six lines:

```lisp
; A pillow block: a base plate with two bolt holes, and a bearing housing on top.
(def base   (extrude 12 [0 0] [90 0] [90 50] [0 50]))
(def bolts  (for i 0 2 (move (+ 14 (* i 62)) 25 0 (cylinder 5.5 12))))
(def block  (move 25 0 12 (box 40 50 20)))
(def boss   (move 45 0 32 (rx -90 (cylinder 20 50))))
(def bore   (move 45 0 32 (rx -90 (cylinder 12 50))))
(- (+ base block boss) bolts bore)
```

```
$ cargo run --release --bin monogon -- examples/bracket.ngon --verify 2000 \
    -o bracket.step -o bracket.svg
solid     1 shell, genus 3
topology  28 vertices, 42 edges, 16 faces, 6 rings
euler     V - E + F - R = -4 = 2 (S - G) = 2 (1 - 3)
faces     7 cylinder, 9 plane
volume    100515.663163545
area      21672.609964563
centroid  (45, 25, 17.295499389)
box       (0, 0, 0) to (90, 50, 52)
verified  2000 random points against the recipe: all agree
wrote     bracket.step
wrote     bracket.svg
```

## Where it stands

nanogon listed what it could not do, because that is where the other 99.9% of a commercial kernel's code lives.
monogon works down that list. Each step has to keep every boolean the kernel can do right, and prove it on the
same corpus as before.

| | nanogon | monogon now |
| --- | --- | --- |
| **Speed at scale** | Every edge tried against every face, every ray against every face. | A tree of boxes finds the pairs that can meet. A face is flattened once per boolean and sampled only where it is needed. `bench pair 20`, which drills two plates with 400 holes each and then unites them five times, took between 93.6 and 110.9 s of CPU before and between 44.4 and 50.1 s after, over two runs each. |
| **Surfaces that touch** | Refused. | Where two surfaces touch at a point and the curves they meet in cross there, the curves are followed through and the point becomes a vertex. Equal pipes crossing now come out exact (their common part is a Steinmetz solid, 16 r³ / 3). Touching along a curve, or more closely than in a tangent plane, is still refused. |
| **Per-entity tolerances** | One tolerance, 1e-7. | Every vertex is a ball and every edge a tube, as wide as its own tolerance. `Solid::fit_tolerances` measures what a model from elsewhere needs; booleans treat two vertices as one where their balls overlap, and carry the tolerances into the result. A solid whose corners are all up to 1e-5 out goes through booleans as well as an exact one. |
| **Reading STEP** | Writes only. | Planned. |
| **Free-form surfaces** | No NURBS. | Planned. |
| **Fillets, chamfers, shells** | None. | Planned. |

A refusal is an error returned instead of a solid. The kernel checks every result, and it would rather say it
cannot do a boolean than hand back a solid that is wrong.

```
$ monogon -e '(& (move 0 0 -3 (cylinder 1 6)) (rx 90 (move 0 0 -3 (cylinder 1 6))))' --verify 2000
solid     1 shell, genus 0
topology  2 vertices, 4 edges, 4 faces, 0 rings
faces     4 cylinder
volume    5.333333333
area      16
box       (-1, -1, -1) to (1, 1, 1)
verified  2000 random points against the recipe: all agree
```

(The report is shortened here.)

## What is in it

- **Exact geometry.** Lines, circles and general intersection curves; planes, cylinders, cones, spheres and tori.
- **Topology.** Faces, edges and vertices that share one another, and a check that they close up into a solid.
- **Sweeps.** Extrude or revolve any outline made of lines and arcs. The usual primitives are four lines each.
- **Booleans.** Union, difference and intersection, including the cases real parts are full of: faces that
  coincide, edges that lie along edges, solids that sit flush on each other, surfaces that touch at a point.
- **Tolerances.** A tolerance on every vertex and edge, fitted to models that are slightly off.
- **A spatial index.** A tree of boxes over edges and faces, so that a boolean looks only where two solids can meet.
- **Exact answers.** Volume, area and centre of mass to about ten digits, computed from the edges with no
  triangles involved, including where an edge passes close to the pole of a sphere. Point-in-solid.
- **Meshing.** Watertight triangles to a tolerance you choose, and STL.
- **STEP export.**
- **Recipes.** A `Shape` is a lazy tree of sweeps, moves and booleans, combined with `+`, `-` and `&`. It can
  be evaluated a second, trivially correct way, and the kernel is tested against that.

The kernel has no dependencies and no `unsafe`. It needs Rust 1.85 or later.

## Use it

As a library:

```sh
cargo add monogon --git https://github.com/amiriteorg/monogon
```

```rust
use monogon::*;

let plate = Shape::cuboid(60.0, 40.0, 10.0);
let hole = Shape::cylinder(8.0, 10.0).translate(30.0, 20.0, 0.0);
let part = plate - hole;                    // a recipe: nothing is computed yet

let solid = part.realize()?;                // the exact solid
assert_eq!(solid.check()?.genus, 1);        // one hole through it
println!("{}", solid.mass().volume);        // 21989.38..., from its edges
std::fs::write("part.step", solid.step("part"))?;
std::fs::write("part.stl", solid.mesh(0.05).stl())?;
```

From the command line, `monogon` runs a script in nanogon's small language (`.ngon` files) and writes `.step`,
`.stl`, `.svg` or `.json`:

```sh
cargo install --git https://github.com/amiriteorg/monogon monogon-cli
monogon -e '(- (box 60 40 10) (move 30 20 0 (cylinder 8 10)))' -o part.step -o part.svg
```

<details>
<summary>The whole language</summary>

```
(box x y z)  (cylinder r h)  (cone r0 r1 h)  (sphere r)  (torus R r)
(extrude h [x y] [x y bulge] ...)      a profile pushed up; bulge 1 makes an arc of half a turn
(revolve degrees [r z] [r z] ...)      a profile spun around the z axis
(move x y z shape)  (rotate ax ay az degrees shape)  (rx d shape)  (ry d shape)  (rz d shape)
(+ a b ...)  (- a b ...)  (& a b ...)  union, difference, intersection
(def name value)  (for i from to expression)  (circle r)  + - * / sin cos tan sqrt pi
```

`--verify N` tests the solid against its recipe at N random points and fails if they disagree.
`--view AROUND,UP` chooses the direction a drawing is made from. `monogon --help` says the same.

</details>

To learn how the kernel works, read [nanogon's article](https://amiriteorg.github.io/nanogon/): monogon is the
same design, and its source reads the same way.

## How it is checked

Everything below was run on the code in this repository.

- **A referee.** `Shape::contains` answers "is this point in the shape" straight from the recipe in ten lines,
  without building anything. `Shape::verify` realizes the solid the hard way and compares the two at random
  points, spread over a box around the recipe as well as the solid, so that a part gone missing is seen too.
  Every boolean in the tests is checked this way.
- **Geometry it should agree with.** Volumes and areas of the primitives, sweeps and about seventy booleans are
  compared with their formulas, most to nine digits or better (`cargo test --workspace`).
- **A fuzzer.** Random pairs of primitives go through all three booleans and the referee
  (`cargo run --release --example fuzz 300 <seed>`). Of 9,000 booleans on shapes in no special position (seeds
  1 to 10), 8,999 come out right and 1 is refused. Of 3,600 on shapes with round sizes, positions and quarter
  turns (`fuzz 200 <seed> grid`, seeds 1 to 6), which makes faces coincide and surfaces touch, 3,587 come out
  right and 13 are refused; nanogon refused 40. None come out wrong, and no boolean nanogon could do is refused. Booleans of booleans are tried too: `fuzz 100
  <seed> chain` folds four primitives together with random operations, and of 800 such parts (seeds 1 to 8),
  799 come out right and 1 is refused. And sloppy models: `fuzz 300 <seed> sloppy` moves every vertex of the
  first solid by up to 1e-5, as in a file from another system, and leaves the kernel to fit tolerances. Of 9,000
  such booleans (seeds 1 to 10), 8,997 come out right and 3 are refused, all three the same two touching cones.
- **Intersections that are easy to miss.** A curve is stepped along by how far it is from a surface, so that it
  cannot pass through without a step landing on the far side; `tests/isect.rs` dips a line 1e-4 into a sphere of
  radius 100, inside it for 0.28 of its 2,000, and both crossings must be found wherever the steps fall.
- **Touching, on purpose.** Seventeen arrangements in which solids touch go through all three booleans: equal
  pipes crossing, a ball that fills a pipe, a ring cut by a plane that touches it twice. Each must be refused or
  right. Of the 51, 48 come out right and 3 are refused; nanogon got 30 right.
- **Another kernel.** `tools/step_samples.sh` writes 39 solids as STEP files, the Steinmetz solid and a ring cut
  in a figure of eight among them, and `tools/check_step.py` reads them into OpenCascade 8.0.2 through FreeCAD
  26.3, as a separate program. It calls every one a valid solid with the same number of faces as monogon.
  Volumes agree to nine digits or more for 27, to six for 9 more, and differ in the sixth digit for 3: a die and
  two of the pipes that touch. The exact volume of the Steinmetz solid is 16/3, and it is monogon's figure,
  5.333333333, that matches it: STEP can carry an intersection curve only as a spline.
- **Benchmarks.** `cargo run --release --example bench drill 12` drills 144 holes in a plate one boolean at a
  time; `bench pair 20` unites two plates of 400 holes each. Both put the result to the referee.

## The line budget

The kernel is `src/`. It is meant to grow, but not to sprawl: a test (`tests/budget.rs`) fails if it passes
30,000 lines of code. A line of code is a line that is not blank and not only a comment, after `cargo fmt`. The
same test fails if this table is out of date.

| file | lines of code | what it is |
| --- | ---: | --- |
| [`math.rs`](src/math.rs) | 117 | vectors and frames |
| [`geom.rs`](src/geom.rs) | 189 | curves and surfaces |
| [`tree.rs`](src/tree.rs) | 81 | a tree of boxes, to find what is near what |
| [`topo.rs`](src/topo.rs) | 423 | faces, edges, vertices; tolerances; the check; flattening a face into its parameter plane |
| [`sweep.rs`](src/sweep.rs) | 162 | profiles, extrude, revolve |
| [`isect.rs`](src/isect.rs) | 168 | curve against surface, edge against edge, surface against surface, where surfaces touch |
| [`boolean.rs`](src/boolean.rs) | 326 | union, difference, intersection |
| [`query.rs`](src/query.rs) | 122 | point-in-solid, bounding box, volume, area, centre of mass |
| [`mesh.rs`](src/mesh.rs) | 129 | triangles and STL |
| [`step.rs`](src/step.rs) | 129 | STEP export |
| [`shape.rs`](src/shape.rs) | 134 | lazy recipes and the reference evaluator |
| [`lib.rs`](src/lib.rs) | 19 | the reading order |
| | **1,999** | |

The command line, its language and the drawings are in `cli/` and are not counted; neither are the tests.

## Working on it

```sh
cargo test --workspace
./.agents/bin/eng verify --profile full
```

The first runs the tests and the line budget. The second is the whole gate, and what CI runs on every pull
request: format, lint, the tests, every example against the referee, the WebAssembly build and the security
scanners.

[`docs/research.md`](docs/research.md) surveys the mathematics for what comes next (tolerances, certified
intersections, faster trees, STEP import, fillets, NURBS), with its sources, and says what has been done with it.

The repository is worked on under [Invincible](https://invincible.run): [`AGENTS.md`](AGENTS.md) is its charter,
for people and for coding agents, and `.agents/` holds the standard and the `eng` tool that runs the gate.

```
src/        the kernel (see the table above)
cli/        the monogon command, its language, and the drawing and JSON writers
examples/   scripts for the command line, a Rust quickstart, the fuzzer, the benchmarks
tests/      primitives, sweeps, intersections, booleans, solids, tolerances, the box tree, a seeded fuzz, the line budget
tools/      the STEP cross-check against OpenCascade, run by hand
docs/       a survey of the mathematics for what comes next
assets/     the pictures on this page
```

## Licence

[MIT](LICENSE), as nanogon is.

Created in [T3 Code](https://t3.codes).
