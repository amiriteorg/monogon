<p align="center"><img src="assets/icon.svg" width="72" height="72" alt=""></p>

<h1 align="center">nanogon</h1>

<p align="center">
  <b>A complete B-rep CAD kernel in 1,726 lines of readable Rust.</b><br>
  Think tinygrad, but for CAD: small enough to read in an afternoon,<br>
  real enough that FreeCAD opens what it makes.
</p>

<p align="center">
  <a href="https://amiriteorg.github.io/nanogon/"><b>Read the article</b></a> ·
  <a href="#use-it">Use it</a> ·
  <a href="#the-line-budget">The line budget</a> ·
  <a href="#how-it-is-checked">How it is checked</a>
</p>

<p align="center">
  <a href="https://github.com/amiriteorg/nanogon/actions/workflows/agent-verify.yml"><img src="https://github.com/amiriteorg/nanogon/actions/workflows/agent-verify.yml/badge.svg" alt="checks"></a>
  <img src="https://img.shields.io/badge/kernel-1%2C726_lines-1a57a8" alt="kernel: 1,726 lines">
  <img src="https://img.shields.io/badge/dependencies-none-1a57a8" alt="dependencies: none">
  <img src="https://img.shields.io/badge/unsafe-forbidden-1a57a8" alt="unsafe: forbidden">
  <a href="LICENSE"><img src="https://img.shields.io/badge/licence-MIT-1a57a8" alt="licence: MIT"></a>
</p>

<p align="center"><img src="assets/bracket.svg" width="520" alt="A pillow block: a base plate with two bolt holes and a bored housing"></p>

nanogon made this part, and drew this picture of it, from six lines:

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
$ cargo run --release --bin nanogon -- examples/bracket.ngon --verify 2000 \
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

The round top of that housing is one face, and the kernel knows it is a cylinder of radius 20. That is what
B-rep (boundary representation) means, and it is how every professional CAD system stores a solid. Almost
nobody outside the handful of companies that own a kernel knows how one works. This one is meant to be read.

## The article

**[A CAD kernel you can read in an afternoon](https://amiriteorg.github.io/nanogon/)** explains every concept
the kernel is made of, in the order the source files depend on each other, with the code that implements each
one. Its figures are live: the kernel is inside the page as WebAssembly, so the solids you see are computed as
you move the sliders, and there is a playground at the end.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/article-dark.png">
    <img src="assets/article-light.png" width="720" alt="Figure 6 of the article, The inside of a boolean: a block and a ball cut into pieces along their intersection, with a slider that moves the ball and buttons for union, difference and intersection">
  </picture>
</p>

The page is one file, [`docs/index.html`](docs/index.html), and it fetches nothing, so it also works from a
clone with no network. `docs/build.sh` rebuilds it from `docs/src/`.

## More parts

Each of these is a few lines in [`examples/`](examples), and each picture was drawn by the command line itself
(`-o part.svg`, shrunk to a PNG here).

| [<img src="assets/flange.png" width="190" alt="A flange with a hub, a bore and six bolt holes">](examples/flange.ngon) | [<img src="assets/die.png" width="190" alt="A die: a cube with rounded corners and pips">](examples/die.ngon) | [<img src="assets/knob.png" width="190" alt="A knob with a grip cut into its rim">](examples/knob.ngon) | [<img src="assets/fitting.png" width="190" alt="A pipe tee, bored through">](examples/fitting.ngon) |
| :---: | :---: | :---: | :---: |
| **[Flange](examples/flange.ngon)**<br>5 lines, 21 faces | **[Die](examples/die.ngon)**<br>6 lines, 24 faces | **[Knob](examples/knob.ngon)**<br>3 lines, 40 faces | **[Pipe fitting](examples/fitting.ngon)**<br>4 lines, 11 faces |

The flange is a disc and a hub, minus a bore and six bolt holes. The die is a cube and a ball, intersected,
minus six smaller balls. The knob is one revolved outline, minus eight cylinders. The fitting is two pipes
joined, minus two bores that cross inside.

## What is in it

- **Exact geometry.** Lines, circles and general intersection curves; planes, cylinders, cones, spheres and tori.
- **Topology.** Faces, edges and vertices that share one another, and a check that they close up into a solid.
- **Sweeps.** Extrude or revolve any outline made of lines and arcs. The usual primitives are four lines each.
- **Booleans.** Union, difference and intersection, including the cases real parts are full of: faces that
  coincide, edges that lie along edges, solids that sit flush on each other.
- **Exact answers.** Volume, area and centre of mass to about ten digits, computed from the edges with no
  triangles involved. An exact bounding box. Point-in-solid.
- **Meshing.** Watertight triangles to a tolerance you choose, and STL.
- **STEP export**, which OpenCascade reads as valid solids.
- **Recipes.** A `Shape` is a lazy tree of sweeps, moves and booleans, combined with `+`, `-` and `&`. It can
  be evaluated a second, trivially correct way, and the kernel is tested against that.

The kernel has no dependencies and no `unsafe`. It needs Rust 1.85 or later.

## Use it

As a library:

```sh
cargo add nanogon --git https://github.com/amiriteorg/nanogon
```

```rust
use nanogon::*;

let plate = Shape::cuboid(60.0, 40.0, 10.0);
let hole = Shape::cylinder(8.0, 10.0).translate(30.0, 20.0, 0.0);
let part = plate - hole;                    // a recipe: nothing is computed yet

let solid = part.realize()?;                // the exact solid
assert_eq!(solid.check()?.genus, 1);        // one hole through it
println!("{}", solid.mass().volume);        // 21989.38..., from its edges
std::fs::write("part.step", solid.step("part"))?;
std::fs::write("part.stl", solid.mesh(0.05).stl())?;
```

`cargo run --release --example quickstart` runs a longer version of this.

From the command line, `nanogon` runs a script in a small language and writes `.step`, `.stl`, `.svg` or
`.json`:

```sh
cargo install --git https://github.com/amiriteorg/nanogon nanogon-cli
nanogon -e '(- (box 60 40 10) (move 30 20 0 (cylinder 8 10)))' -o part.step -o part.svg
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
`--view AROUND,UP` chooses the direction a drawing is made from. `nanogon --help` says the same.

</details>

## The line budget

The kernel is `src/`. Its size is the point, so a test (`tests/budget.rs`) fails if it passes 2,000 lines of
code. A line of code is a line that is not blank and not only a comment, after `cargo fmt`. The same test
fails if this table is out of date.

| file | lines of code | what it is | in the article |
| --- | ---: | --- | --- |
| [`math.rs`](src/math.rs) | 117 | vectors and frames | |
| [`geom.rs`](src/geom.rs) | 189 | curves and surfaces | [Curves and surfaces](https://amiriteorg.github.io/nanogon/#geometry) |
| [`topo.rs`](src/topo.rs) | 362 | faces, edges, vertices; the check; flattening a face into its parameter plane | [Faces, edges, vertices](https://amiriteorg.github.io/nanogon/#topology), [Where a face is](https://amiriteorg.github.io/nanogon/#flat) |
| [`sweep.rs`](src/sweep.rs) | 161 | profiles, extrude, revolve | [Sweeps](https://amiriteorg.github.io/nanogon/#sweeps) |
| [`isect.rs`](src/isect.rs) | 127 | curve against surface, edge against edge, surface against surface | [Intersections](https://amiriteorg.github.io/nanogon/#intersections) |
| [`boolean.rs`](src/boolean.rs) | 266 | union, difference, intersection | [Booleans](https://amiriteorg.github.io/nanogon/#booleans) |
| [`query.rs`](src/query.rs) | 94 | point-in-solid, bounding box, volume, area, centre of mass | [Asking questions](https://amiriteorg.github.io/nanogon/#questions) |
| [`mesh.rs`](src/mesh.rs) | 129 | triangles and STL | [Triangles, at last](https://amiriteorg.github.io/nanogon/#mesh) |
| [`step.rs`](src/step.rs) | 129 | STEP export | [STEP](https://amiriteorg.github.io/nanogon/#step) |
| [`shape.rs`](src/shape.rs) | 134 | lazy recipes and the reference evaluator | [Recipes, and being checked](https://amiriteorg.github.io/nanogon/#recipes) |
| [`lib.rs`](src/lib.rs) | 18 | the reading order | |
| | **1,726** | | |

With comments and blank lines it is about 2,200. The command line, its language and the drawings are in
`cli/` and are not counted; neither are the tests.

## How it is checked

Everything below was run on the code in this repository.

- **A referee.** `Shape::contains` answers "is this point in the shape" straight from the recipe in ten lines,
  without building anything. `Shape::verify` realizes the solid the hard way and compares the two at random
  points, spread over a box around the recipe as well as the solid, so that a part gone missing is seen too.
  Every boolean in the tests is checked this way.
- **Geometry it should agree with.** Volumes and areas of the primitives, sweeps and about sixty booleans are
  compared with their formulas, most to nine digits or better (`cargo test --workspace`).
- **A fuzzer.** Random pairs of primitives go through all three booleans and the referee
  (`cargo run --release --example fuzz 300 <seed>`). Of 9,000 booleans on shapes in no special position (seeds
  1 to 10), 8,996 came out right and 4 were refused. Of 3,600 on shapes with round sizes, positions and quarter
  turns (`fuzz 200 <seed> grid`, seeds 1 to 6), which makes faces coincide and surfaces touch, 3,560 came out
  right and 40 were refused. None came out wrong. A refusal is an error returned instead of a solid: the kernel
  checks every result and does not hand back one that is not closed.
- **Touching, on purpose.** Seventeen arrangements in which solids touch without crossing go through all three
  booleans: equal pipes crossing, a ball that fills a pipe, a ring cut by a plane that touches it twice. Each
  must be refused or right. Closed is not the same as right: two equal pipes can lose the curves where they
  meet and still close up, into both pipes whole, so the kernel also refuses when a curve it is following
  stops short of a vertex.
- **Another kernel.** `tools/step_samples.sh` writes 35 solids as STEP files and `tools/check_step.py` reads them
  into OpenCascade 8.0.2 through FreeCAD 26.3, as a separate program. OpenCascade called every one a valid
  solid with the same number of faces. Its volumes agree with nanogon's to nine digits or more for 27 of them
  and to six for 7 more (mostly those with intersection curves, which STEP can only carry as splines). For the
  last, a die, the two differ in the sixth digit. That volume can be worked out by hand (7593.438883237), and
  it is nanogon's figure, 7593.438880164, that is the close one.
- **The article.** `tests/article.rs` fails if a code excerpt in the article is not in the source word for
  word, or if the built page is behind `docs/src/`.

## What it does not do

- **Surfaces that touch.** Where two surfaces are tangent their intersection has no direction, as with two
  pipes of the same diameter meeting at right angles. nanogon returns an error. This is the hard part of a
  real kernel.
- **Free-form surfaces.** No NURBS.
- **Fillets, chamfers and shelling.**
- **Per-entity tolerances.** There is one tolerance, 1e-7.
- **Speed at scale.** Every edge is tried against every face.
- **Reading STEP.** It only writes it.

## Working on it

```sh
cargo test --workspace
./.agents/bin/eng verify --profile full
```

The first runs the tests, the line budget and the article's checks. The second is the whole gate, and what
CI runs on every pull request: format, lint, the tests, every example against the referee, the browser build
and the security scanners.

A change to `src/` has to fit the budget, so adding something usually means finding something to take out.
The repository is worked on under [Invincible](https://invincible.run): [`AGENTS.md`](AGENTS.md) is its charter,
for people and for coding agents, and `.agents/` holds the standard and the `eng` tool that runs the gate.

Where things are:

```
src/        the kernel (see the table above)
cli/        the nanogon command, its language, and the drawing and JSON writers
docs/       the article: src/ is what you edit, index.html is what build.sh makes
examples/   scripts for the command line, a Rust quickstart, the fuzzer
tests/      primitives, sweeps, booleans, solids, a seeded fuzz, the line budget, the article
tools/      the STEP cross-check against OpenCascade
assets/     the pictures on this page
```

## Licence

[MIT](LICENSE).

Created in [T3 Code](https://t3.codes).
