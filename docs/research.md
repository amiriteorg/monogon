# monogon: mathematics and algorithms for a faster, more correct kernel

Research report, 2026-12-11. Scope: monogon at `f2619d9`, 1,923 lines of
kernel, budget 30,000 (`tests/budget.rs`). Nothing in the repository was changed.

> **Status, 2026-12-11, written after the survey.** The survey was written before any of it was acted on. What has
> happened since, with the evidence in the commits named (by title):
>
> - **1, pooling:** measured, not done. In a profile of `bench pair 20`, `vertex` and `edge` together took about 2%
>   of the samples; `Solid::check` (the volume integral) took 53% and flattening faces in `imprint` 25%.
> - **2, `pierce`:** done ("Step pierce by a distance that cannot skip a crossing"). The gap was real: a line dipping 1e-4 into a sphere of radius 100 found no
>   crossings for all of 50 starting points. `meet` has the same floor and is left as it is.
> - **3, finding every loop:** not reproduced. A unit sphere cut by planes leaving loops of radius 0.31 down to 0.014,
>   in 40 directions each, found every loop; nothing was changed without a failing case.
> - **4, tolerances:** the core is done ("Give every vertex and edge its own tolerance"): vertex balls and edge tubes, `fit_tolerances`, merging by
>   overlapping balls. Not done: the interference table, tolerances for new near-tangent vertices, tolerances in
>   `pierce` and `meet`, the referee's skip band, the growth cap, and the STEP uncertainty.
> - **5 to 10:** not started.
>
> Two other fixes came out of testing for these: "Keep the volume exact where an edge passes near a pole" and
> "Classify a cut piece by its scar, so that thin pieces are not misjudged".


**How to read the evidence.** Every claim about a source carries one of these marks:

- **[read]**: I read the source text myself (the PDF page images or extracted text) and the quote is verbatim.
- **[read by fetch agent]**: a fetch sub-agent read the page and returned verbatim quotes; I did not see the page.
- **[search excerpt]**: the words come from a search-result summary. The source exists, but I did not read it, and
  the wording may be a paraphrase.
- **[inferred]**: my own reasoning or derivation, not taken from a source. Each one needs the test listed with it.

No kernel source code (OpenCascade, Parasolid, ACIS or any other) was read. OpenCascade appears only through its
user guide and its public reference-manual pages.

---

## Recommendations for monogon, in order

Ranked by benefit for effort. Line counts are estimates **[inferred]**. Every item keeps the referee
(`Shape::verify`) as the final judge and adds a targeted test that fails before the change.

| # | Change | Gain | Effort | Files |
|---|---|---|---|---|
| 1 | Hash grid for vertex and edge pooling | speed (removes an O(n²) term) | ~40 lines | `boolean.rs` |
| 2 | Certified sphere tracing in `pierce` (remove the unproven minimum step) | correctness | ~30 lines | `isect.rs` |
| 3 | Box subdivision with Lipschitz exclusion and normal-cone no-loop test, replacing the grid `probe` | correctness: finds every loop | ~200 lines | `isect.rs`, `geom.rs`, `boolean.rs` |
| 4 | Per-entity tolerances (Jackson / OCCT model) and an interference table | capability: near-tangent cases, STEP import | ~600–900 lines | `topo.rs`, `boolean.rs`, `isect.rs`, `query.rs`, `shape.rs`, `step.rs` |
| 5 | Interval arithmetic and Krawczyk certificates (turning points, curve segments) | correctness proofs where needed | ~300 lines | new `interval.rs`, `isect.rs` |
| 6 | Binned-SAH tree, dual-tree traversal, scoped threads in `imprint` | speed | ~250 lines | `tree.rs`, `boolean.rs` |
| 7 | Error-free transformations (TwoSum, FMA TwoProduct) and adaptive `orient2d` | accuracy, consistent 2D decisions | ~150 lines | `math.rs`, `topo.rs`, `query.rs` |
| 8 | STEP AP203/214/242 reader for analytic B-reps | capability | ~900 lines | new `step_in.rs` |
| 9 | Constant-radius fillets via offset-surface intersection | capability | ~800 lines | new `blend.rs`, `geom.rs` |
| 10 | NURBS (evaluation, projection, clipping, subdivision SSI) | capability | 2,000–4,000 lines | new `nurbs.rs`, all of `isect.rs` |

### 1. Hash grid for vertex and edge pooling

**Why.** `vertex()` (`src/boolean.rs:32`) scans every pool vertex for each new point, and `edge()`
(`src/boolean.rs:42`) scans every pool edge. A boolean with V vertices and E edges therefore costs O(V²) + O(E²)
in pooling alone. `bench pair 20` (two plates with 400 holes each) creates thousands of both. I did not profile it,
so the share of the 44–50 s this accounts for is **[inferred]**; measure first.

```rust
// in the pool: a map from a grid cell to the vertices in it; cell edge = 2 * the largest merge distance
struct Pool { solid: Solid, cells: HashMap<[i64; 3], Vec<usize>>, cell: f64, by_ends: HashMap<(usize, usize), Vec<usize>> }
fn key(p: V3, cell: f64) -> [i64; 3] { [p.x, p.y, p.z].map(|c| (c / cell).floor() as i64) }
fn vertex(pool: &mut Pool, p: V3) -> usize {
    let k = key(p, pool.cell);
    // the lowest index within TOL wins, exactly as the linear scan's `position` did, so results do not change
    let near = (0..27).flat_map(|i| pool.cells.get(&[k[0] + i % 3 - 1, k[1] + i / 3 % 3 - 1, k[2] + i / 9 - 1]))
        .flatten().copied().filter(|&v| pool.solid.verts[v].dist(p) < TOL).min();
    near.unwrap_or_else(|| { let v = pool.solid.verts.len(); pool.solid.verts.push(p); pool.cells.entry(k).or_default().push(v); v })
}
// edge(): look up by_ends[(min(v0,v1), max(v0,v1))] instead of scanning, then apply the same midpoint test
```

`HashMap` is in `std`, so this needs no dependency. Taking the lowest index keeps the answer identical to
today's first-match scan.

**Test.** A characterization test: run every `examples/*.ngon` and the fuzz corpus before and after, and assert
the same topology counts and volumes to 1e-9. The speed claim is shown only by `bench pair 20`, run twice before
and twice after on the same machine, with CPU times quoted the way the README already does.

### 2. Certified sphere tracing in `pierce`

**Why.** `pierce` (`src/isect.rs:12`) steps by `(|f| / speed).max(least)` with `least = (t1 - t0) / 2000`. The
Lipschitz step `|f| / speed` is safe: a curve moving at most `speed` per unit of parameter cannot reach a
1-Lipschitz distance field's zero sooner. Hart's sphere tracing rests on the same bound. The floor `least` is not
safe. Within `least · speed` of the surface, the curve can dip through it and come back inside one step, and the
two crossings are then never seen **[inferred from reading the code]**. Hart's condition, per a secondary
source: "An important special case are signed distance functions (SDFs), with Lipschitz constant 𝐶 = 1"
**[search excerpt]** (Hart 1996).

```rust
// replace the fixed floor with bisection that is proven empty or proven to hold a sign change
fn clear(f: &impl Fn(f64) -> f64, lo: f64, hi: f64, speed: f64, depth: u32, out: &mut Vec<(f64, f64)>) {
    let m = 0.5 * (lo + hi);
    if f(m).abs() > speed * 0.5 * (hi - lo) { return; }          // no zero in [lo, hi]: Lipschitz bound
    if depth == 0 || (hi - lo) * speed < TOL { out.push((lo, hi)); return; } // a candidate the size of TOL
    clear(f, lo, m, speed, depth - 1, out); clear(f, m, hi, speed, depth - 1, out);
}
```

The `speed` bound must itself be a true bound. For `Curve::Isect`, `speed()` returns 1.5 × the longest chord
(`src/geom.rs`). That is a heuristic, not a proof **[inferred]**. Use the bound from recommendation 5, or keep the
heuristic and say so in the doc comment.

**Test.** A line that grazes a sphere at depth 0.3 · `least` · `speed`, so it enters and leaves within one old
step: today `pierce` returns no roots, after the change it returns two. Run it against a large sphere so the old
step is long.

### 3. Find every intersection loop: Lipschitz exclusion and a normal-cone no-loop test

**Why.** Closed loops that cross no edge are seeded by `probe` (`src/isect.rs:196`), which looks for a sign
change between neighbouring grid points of a face. A loop smaller than the grid spacing (a slightly protruding
boss, a near-tangent sphere) has no sign change and is silently missed. The referee catches it only if a random
point lands in the missed sliver. The literature's answer is subdivision until a no-loop test passes, after which
every curve component must cross a cell boundary.

Bartoň, Elber and Hanniel **[read]**: "Our method exploits two tests: a no loop test (NLT) and a single component
test (SCT) that together isolate and separate domains D where the solution curve consists of just one single
component. For such domains, a Newton-Raphson numerical curve tracing is applied. If one of those tests fails, D is
subdivided." Their Lemma 3.5 **[read]**: "If there exists a hyperplane α, passing through the center of the
Gaussian hypersphere … such that α ∩ ϕG = ∅, then ϕ is not a closed loop." The underlying tool is Sederberg and
Meyers' normal cone: "a cone can be determined to bound all normal vectors on a surface patch" **[search excerpt]**.

monogon has two advantages that make this cheap **[inferred]**:

1. **Exclusion is free.** Every `Surface::sdf` is a true Euclidean distance, so it is 1-Lipschitz. For a box with
   centre c and half-diagonal h, `|sdf(c)| > h + ε` proves the surface misses the box. No interval arithmetic is
   needed.
2. **Normal cones are closed-form.** Every monogon normal is the direction from a "core" to the point: a constant
   for a plane, the azimuth about the axis for a cone or cylinder, and the direction from the nearest point of the
   core circle for a torus (the centre, for a sphere). Over a box this gives a bounded half-angle:

| surface | cone axis | half-angle α over box (c, h) **[inferred derivation]** |
|---|---|---|
| plane | its z | 0 |
| cone / cylinder | `normal(c)` | `asin(h / ρ_c)` if the distance ρ_c from c to the axis is > h, else π |
| sphere | `normal(c)` | `asin(h / δ)`, δ = distance from c to the centre, if δ > h |
| torus | `normal(c)` | `asin(min(1, (h + R·asin(h/ρ_c)) / (δ − h)))`, δ = distance from c to the core circle |

**No-loop test in 3D** (Bartoň–Elber Theorem 3.7 specialized to two implicit surfaces in R³) **[inferred
derivation]**. The tangent t ∝ n_a × n_b is perpendicular to both normals, so every unit tangent lies in the band
|t·v_a| ≤ sin α_a and in the band |t·v_b| ≤ sin α_b. The great circle perpendicular to w = v_a × v_b misses both
bands' intersection exactly when the angle θ between the lines of v_a and v_b satisfies θ > α_a + α_b. Then:

- t·w ≠ 0 everywhere in the box, so each component is monotone along w and cannot close up inside the box;
- n_a ∥ n_b is impossible, so there is no tangent point in the box.

```rust
fn cells(a: &Surface, b: &Surface, lo: V3, hi: V3, floor: f64, out: &mut Vec<Cell>) {
    let (c, h) = ((lo + hi) * 0.5, lo.dist(hi) * 0.5);
    let eps = 1e-12 * (1.0 + c.len());
    if a.sdf(c).abs() > h + eps || b.sdf(c).abs() > h + eps { return; }        // proven empty
    let ((va, ca), (vb, cb)) = (a.cone(c, h), b.cone(c, h));                   // axis, half-angle
    let theta = va.dot(vb).abs().min(1.0).acos();
    if theta > ca + cb { out.push(Cell::Monotone(lo, hi)); return; }            // no loop, no tangency inside
    if h < floor { out.push(Cell::Suspect(lo, hi)); return; }                   // possible tangency: touch() or tolerance
    for k in 0..8 { let (l, u) = octant(lo, hi, k); cells(a, b, l, u, floor, out); }
}
// Seeds: every closed loop spans at least two Monotone cells, so it crosses a cell face. On each face of each
// Monotone cell, solve sdf_a = sdf_b = 0 restricted to the face plane: refine(q, face_normal, a, b) from the
// centres of the face's sub-squares that survive the 2D Lipschitz test, keeping roots inside the square.
// Suspect cells go to touch(); if touch() finds nothing and the cell cannot be excluded, refuse, or (after
// recommendation 4) accept with a grown tolerance.
```

This replaces `probe`. It also gives `trace` a certified "the curve ends here" signal: a Monotone cell cannot hide
a stall.

**Test.**
- A sphere of radius 1 against a plane at distance 1 − 1e-4 from its centre. The loop has radius about 0.014, far
  below the grid spacing. It is missed today and found after the change; the referee must agree with 1e5 points
  concentrated in the cap's box.
- A property test that samples random points in random boxes and asserts `angle(normal(p), axis) ≤ α` for each
  surface type, which checks the table above.
- Fuzz (`tests/fuzz.rs`, `examples/fuzz.rs`) unchanged: no new refusals, none wrong.

### 4. Per-entity tolerances, as Parasolid, ACIS and OpenCascade describe them

The design below follows Jackson (1995) and the OpenCascade Boolean Operations guide. Sources are in §1.

```rust
pub struct Solid { pub verts: Vec<V3>, pub vtol: Vec<f64>, pub edges: Vec<Edge>, pub faces: Vec<Face> }
pub struct Edge { /* as now */ pub tol: f64 }   // faces keep TOL, as Parasolid's do (Jackson §3.1)
// invariants, checked in Solid::check (replacing today's 10 * TOL):
//   TOL <= edge.tol <= vtol[v] for each end v;  |curve(t0|t1) - vert| <= vtol;  |sdf_face(curve(s))| <= edge.tol at stops
// interference (OCCT "Interferences", Jackson §3.2): two entities meet iff distance <= tol_1 + tol_2
fn merge(c1: V3, r1: f64, c2: V3, r2: f64) -> (V3, f64) {      // OCCT V/V: the sphere enclosing both spheres
    let d = c1.dist(c2);
    if d + r2 <= r1 { (c1, r1) } else if d + r1 <= r2 { (c2, r2) }
    else { let r = 0.5 * (d + r1 + r2); (c1 + (c2 - c1) * ((r - r1) / d), r) }
}
// vertex on edge or face (OCCT V/E, V/F): vtol = max(vtol, D + tol_other)
// a new vertex from a crossing at angle φ between the curve and the surface (or the two normals):
//   tol = max(TOL, residual / sin φ)            -- the conditioning of the crossing [inferred]
// a new intersection edge: tol = max over its stops of max(|sdf_a|, |sdf_b|) at the chord midpoints, floored at TOL
```

The conditioning rule (`residual / sin φ`) is the key change **[inferred]**. A near-tangent crossing is no longer
refused because Newton cannot pin it to 1e-7. It gets a vertex whose sphere honestly covers the uncertainty, which
is the situation Jackson's Figure 1 describes ("Tangential surfaces may fail to meet at a higher resolution").
Refusal stays for what tolerance cannot make consistent: tubes that overlap away from a common vertex (Jackson's
Figure 4 rule), or growth past a cap.

**Interference table.** Store every V/V, V/E, V/F, E/E, E/F and F/F decision once, in `imprint`, and have later
stages (`face_face`, `split`, `side_of`) read it instead of asking again. This is the "consistent decisions"
principle (Jackson §2.2) and OCCT's six interference types. Re-asking `|sdf| < TOL` at a slightly different point
is where today's contradictions can come from **[inferred]**.

**Order.** Low dimension first, as Jackson §4.3 prescribes and as `imprint` already almost does. After an edge is
split, re-compare its pieces ("the smaller edges may now be coincident when they were not before").

**Growth cap.** Jackson §7.3: "tolerance growth should be contained where possible." Report the largest tolerance
in the CLI's report as a new line. Adding a line is allowed; changing an existing one is a contract change for
`tools/check_step.py`. Refuse a boolean whose tolerance would exceed, say, 1e-5 × the model's box diagonal. The cap
is a policy choice for the owner.

**Referee.** `differs` (`src/shape.rs:143`) skips points within TOL of any face. With tolerances it must skip
points within each face's largest edge tolerance of that face, or it will report disagreements inside honest
tolerance bands.

**STEP.** Write `UNCERTAINTY_MEASURE_WITH_UNIT` as the largest tolerance, not TOL, when one exceeds TOL.

**Tests.**
- Two cylinders of radii r and r(1 + 1e-6) crossing at right angles: refused today, accepted afterwards, with
  `check` passing and the referee agreeing outside the bands.
- A unit test of `merge` against brute force.
- Invariants asserted on every fuzz result.
- A test that tolerances never decrease (OCCT: "you can open up tolerance but should never restrict it").

### 5. Interval arithmetic and Krawczyk certificates

Use them where a proof is possible, and only there. Krawczyk proves existence and uniqueness for **square**
systems. Burr, Hauenstein and Lee (2026) **[read]**: "The Krawczyk test is based on interval arithmetic, and
confirms the existence and uniqueness of a solution to a square system of analytic equations in a region." Duff and
Lee (2024) extend it to curves: "such a test was used to certify the existence and uniqueness of a curve segment
traveling the length of a box" **[read, as quoted in Burr et al.]**.

**What can be certified.**
- Crossings of a curve with a surface (1×1).
- Turning points of an intersection curve, solving `sdf_a = 0, sdf_b = 0, det(n_a, n_b, d) = 0` (3×3). Every
  closed loop has at least two turning points in any direction d.
- Single curve segments across a box, so `trace` can be certified piece by piece.

**What cannot.** A tangency (n_a ∥ n_b on both surfaces) is four equations in three unknowns, a non-generic
event. Floating point can only exclude it in a box (recommendation 3) or accept it within tolerance
(recommendation 4) **[inferred]**. This is the mathematical reason the tolerance model is needed.

**Rust without dependencies or `unsafe`.** Stable Rust cannot set the rounding mode. Round outward by one ulp
after each operation with `f64::next_down` / `next_up`, stabilized in Rust 1.86 ("Stabilized APIs …
`{float}::next_up`" **[search excerpt]**, Rust 1.86.0 release notes). monogon declares `rust-version = "1.85"`,
so either raise it or step the bits by hand: `f64::from_bits(x.to_bits() ± 1)` with sign handling.

```rust
#[derive(Clone, Copy)] pub struct I { pub lo: f64, pub hi: f64 }
impl Add for I { fn add(self, o: I) -> I { I { lo: (self.lo + o.lo).next_down(), hi: (self.hi + o.hi).next_up() } } }
impl Mul for I { fn mul(self, o: I) -> I { let p = [self.lo*o.lo, self.lo*o.hi, self.hi*o.lo, self.hi*o.hi];
    I { lo: p.into_iter().fold(f64::MAX, f64::min).next_down(), hi: p.into_iter().fold(f64::MIN, f64::max).next_up() } } }
// sqrt is correctly rounded by IEEE 754, so one ulp outward suffices. sin, cos and atan2 come from the platform's
// libm with no error guarantee: widen them by several ulps [inferred], or keep trigonometry out of certified code
// by working in each surface's local frame with polynomial forms (cylinder rho² − r², sphere |q|² − r², and so on).
// Krawczyk: K(X) = y − Y·F(y) + (I − Y·J(X))·(X − y), with y = mid(X) and Y ≈ J(y)⁻¹.
// K(X) ⊂ interior(X) proves exactly one root in X. J(X) can come from the normal-cone bounds of recommendation 3
// (|∇sdf(p) − ∇sdf(c)| ≤ 2 sin(α/2)) instead of full interval evaluation.
```

**Test.** Known roots: a line against a sphere, and the turning points of the circles where two cylinders meet
coaxially. Known non-roots, where K(X) must not be contained. A randomized check that every certified box holds
exactly one Newton root.

### 6. Box tree: binned SAH, dual-tree traversal, threads

- **Binned SAH build** (Wald 2007) **[read]**: "we generate K bins of equal width … binning only along the dominant
  axis so far has produced quite reasonable results", with the cost "Cost_j = A_L,j N_L,j + A_R,j N_R,j", and "even
  as few as 4 bins produce quite reasonable results." Replace the median split in `Tree::build`
  (`src/tree.rs:44`) with 8–16 centroid bins on the widest axis, and make a leaf when no split beats
  `N · A(node)`. For overlap queries (not rays), the probability that a query box hits a node grows with the
  volume of their Minkowski sum, not the area. Trying both costs is cheap **[inferred]**.
- **Dual-tree traversal.** `imprint` queries the face tree once per edge and once per face. Walking two trees
  together visits each overlapping node pair once. It "conceptually traverses a bounding volume test tree (BVTT)
  until all overlapping pairs of BVs have been" found **[search excerpt]** (Weller, Klein and Zachmann 2006, after
  Gottschalk, Lin and Manocha 1996). Give `Tree` a `pairs(&self, other: &Tree, visit: impl FnMut(usize, usize))`
  that pushes `(node_a, node_b)` onto a stack and descends the larger node.
- **No allocation per query.** `find` allocates and sorts a `Vec` each call. Take a visitor closure, and sort only
  where order matters.
- **SIMD.** `std::simd` is still "a nightly-only experimental API" **[search excerpt]** (std docs, issue #86656),
  and `core::arch` intrinsics need `unsafe`, which monogon forbids. The stable route is layout: store a 4-wide node
  as `lo_x: [f64; 4], lo_y: …` and write the slab test as a loop over `0..4`, which LLVM can autovectorize
  **[inferred; confirm with `cargo asm` or a benchmark]**.
- **Threads.** `std::thread::scope` (stable since 1.63) over chunks of edges (step 1) and face pairs (step 2),
  each producing raw hits, then merge serially in `(solid, edge, face)` order so the result is identical for any
  thread count. The referee (`differs`) and meshing are embarrassingly parallel. The WebAssembly build
  (`[profile.wasm]`) cannot spawn threads on `wasm32-unknown-unknown` **[inferred]**: fall back to one thread when
  `available_parallelism()` errs or returns 1.
- **Caching.** Build `Regions` once per solid, not once per boolean (`imprint` calls `a.regions()` each time), and
  memoize identical sub-recipes in `Shape::realize`.

**Test.** `tests/tree.rs` already exists: add a brute-force comparison for `pairs` and for SAH-built queries. The
speed gain, if any, is shown only by `bench`, run twice before and twice after.

### 7. Accurate arithmetic and adaptive 2D predicates

- **Error-free transformations.** TwoSum and TwoProduct (`a.mul_add(b, -p)` gives the exact error of `p = a*b`)
  give doubled precision cheaply. Ogita, Rump and Oishi (2005): results "as accurate as if computed in twice or
  K-fold working precision" **[search excerpt]**. Use them for the volume, area and centroid sums in `query.rs` and
  for Newton residuals in `refine` and `touch` near tangency, where `sdf` cancels. `f64::mul_add` is a true fused
  operation on all targets: it is slow where there is no hardware FMA, but never wrong.
- **Adaptive `orient2d`** (Shewchuk) **[read]**: "These robust geometric predicates are adaptive; their running
  time depends on the degree of uncertainty of the result, and is usually small." Apply it in the point-in-polygon
  test behind `Region::contains` and in `split`'s clockwise walk, so the same question about the same flattened
  loop always gets the same answer. It does not make the flattening exact: the polygon approximates curved edges
  **[inferred]**.
- **Not recommended now.** Indirect predicates (Attene 2020; Cherchi et al. 2020, 2022), EMBER (2022) and Lévy
  (2024) are exact for *planar/mesh* geometry only. Attene **[read by fetch agent]**: "our approach requires that
  intermediate constructions can be represented as polynomial fractions." monogon's curved decisions involve
  square roots and trigonometry, so these methods cover only its all-plane sub-cases. For curved B-rep, the
  production answer is tolerances plus certified intervals (recommendations 3–5).

**Test.** Shewchuk's classic near-degenerate orient2d grid, the 256×256 perturbation plot: the naive sign
disagrees with itself, the adaptive one does not. Volume of a 1e6-scale part with a 1-unit hole, against the closed
form.

### 8. Reading STEP (AP203, AP214, AP242), analytic B-reps first

**The minimal entity set for a solid** **[inferred from ISO 10303-42 as used by monogon's own writer; topology
names confirmed by the ISO/TS 10303-1514 module, read as a search excerpt]**:

- **Topology:** `MANIFOLD_SOLID_BREP`, `BREP_WITH_VOIDS` (+ `ORIENTED_CLOSED_SHELL`), `CLOSED_SHELL`,
  `ADVANCED_FACE` (bounds, surface, same_sense), `FACE_OUTER_BOUND` / `FACE_BOUND` (orientation), `EDGE_LOOP`,
  `ORIENTED_EDGE` (orientation), `EDGE_CURVE` (v1, v2, curve, same_sense), `VERTEX_POINT`.
- **Geometry:** `CARTESIAN_POINT`, `DIRECTION`, `VECTOR`, `AXIS2_PLACEMENT_3D`, `PLANE`, `CYLINDRICAL_SURFACE`,
  `CONICAL_SURFACE`, `SPHERICAL_SURFACE`, `TOROIDAL_SURFACE`, `LINE`, `CIRCLE`, `ELLIPSE`,
  `B_SPLINE_CURVE_WITH_KNOTS`, `SURFACE_CURVE` / `SEAM_CURVE` (wrap a 3D curve plus `PCURVE`s), `TRIMMED_CURVE`.
- **Context:** `SI_UNIT(.MILLI.,.METRE.)` or `CONVERSION_BASED_UNIT` (inches), and
  `GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT` / `UNCERTAINTY_MEASURE_WITH_UNIT`, which carries the sending system's
  tolerance and should be the default tolerance of imported entities.
- **Part 21 lexer:** `#n=` records; `ENTITY(...)`; strings with `''` escapes; `.ENUM.`; `$` and `*`; nested lists;
  typed values such as `LENGTH_MEASURE(1.E-7)`; complex instances `( A(..) B(..) )`, which rational B-splines use.

**The trick that makes this small** **[inferred]**: an edge between two analytic faces does not need its file
curve. Rebuild it as `Curve::Isect` of the two faces' surfaces, traced between the edge's vertices, which monogon
already does. That covers `ELLIPSE` and the B-spline approximations other kernels write for quartic intersection
curves. Keep `LINE` and `CIRCLE` exact. Each vertex's tolerance is its distance from both surfaces and the traced
curve. This depends on recommendation 4: files from other kernels are typically accurate only to about 1e-6
(Cubit, on ACIS: it "marks any curves that do not lie on their surfaces to 1E-6 as a tolerant curve"
**[search excerpt]**), not to 1e-7.

**Test.**
- Round-trip every `examples/*.ngon` through write → read → `check` → the same volume.
- Read files written by FreeCAD/OpenCascade (the `tools/` setup already runs it) and compare volumes.
- Refuse, with an error, any file containing a B-spline surface until recommendation 10.

### 9. Constant-radius fillets through offset intersection

The spine of a rolling-ball blend is the intersection of the two surfaces offset by r. Choi and Ju (1989) and
others "tried to obtain the spine curve by tracing the intersection of offsets with an equal radius from the base
surfaces" **[search excerpt]**. The usual obstacle is that "the offset surfaces are generally non-rational"
**[search excerpt]**. It does not apply to monogon **[inferred]**: the level set `sdf = d` of each monogon surface
is a surface of the same kind.

- a plane moves along its normal;
- a cone or cylinder becomes a coaxial cone or cylinder (radius changed by d / cos a);
- a sphere or torus has its minor radius changed by ± d (valid while it stays positive).

So the steps are:

```rust
fn offset(s: &Surface, d: f64) -> Option<Surface>   // closed form per variant; None where it degenerates
let spine = trace(&offset(sa, ±r)?, &offset(sb, ±r)?, seed, lo, hi);   // existing SSI
// contact curves: q - r * n_a(q) and q - r * n_b(q) for spine points q
// blend surface: spine is a Line → cylinder; a Circle → torus (both exist); else a new Surface::Pipe(spine, r)
//   whose sdf(p) = dist(p, spine) - r is exact distance near the spine
```

Most mechanical fillets have line or circle spines: plane against plane gives a cylinder; a plane against a
perpendicular cylinder gives a torus. Those come out exact with today's surface types. Jackson §5 is the precedent
for giving blend edges their own tolerance: "The edges of the blend are given a tolerance determined from this
value, without affecting tolerances elsewhere in the model" **[read]**.

**Test.** Rounding one edge of a box removes exactly (1 − π/4) r² L of volume. Rounding the rim of a cylinder
standing on a plate (concave) adds a known volume of revolution (Pappus). The referee needs a fillet-aware recipe;
until it has one, closed-form volumes and areas are the check.

### 10. NURBS

This is the largest step, because a NURBS surface has no closed-form distance, and monogon's design rests on
`sdf`.

- **Evaluation:** de Boor's algorithm and its derivatives.
- **Subdivision:** Boehm knot insertion ("Inserting new knots into B-spline curves", CAD 12(4) 1980
  **[search excerpt]**) into Bézier patches with control-polygon boxes and normal cones (Sederberg and Meyers).
- **Distance:** projection by Newton on (S(u,v) − p)·S_u = (S(u,v) − p)·S_v = 0, seeded from the patch tree, with
  the sign from the normal.
- **Curve against surface:** Bézier clipping, which "was proven to have a second-order convergence rate"
  **[search excerpt]** (Wu and Li 2022, on Sederberg and Nishita 1990).
- **Surface against surface:** recommendation 3's subdivision and no-loop test carry over unchanged, with normal
  cones from control polygons in place of the closed-form table.

Build 3, 4 and 5 first: they are the parts of the NURBS work that also pay off now.

---

## 1. Per-entity tolerances: what the production kernels publish

### Parasolid: Jackson, "Boundary representation modelling with local tolerances" (ACM SMA 1995, pp. 247–254) [read, all 7 pages]

- §2.3, the problem: "In Parasolid's case this value was 5.0e-9 metres, chosen to be below the smallest realistic
  tolerance for most mechanical parts." And: "it is not possible to split a short edge, of length less than 4 times
  the tolerance, without creating edges which are too short, or edges which do not meet up."
- §2.4: "In tolerant modelling, a local tolerance is associated with every face, edge and vertex in the model …
  When necessary, tolerances are locally increased and topology merged to avoid ambiguity."
- §3.1, representation: "The tolerance region around the vertex is a sphere, of radius equal to the tolerance,
  centred at the point of the vertex." "An edge with default tolerance is represented by a single 3-space curve. A
  tolerant edge is represented by a collection of curves, in the parameter spaces of the faces connected to it."
  "The tolerance region around the edge is a tube of radius equal to the edge tolerance, centred on one of the
  parameter space curves." "In Parasolid faces currently always have the default tolerance." "The vertex tolerance
  must be at least as great as that of connected edges, and the edge tolerance must be at least as great as that
  of connected faces."
- §3.2, consistency: "two entities intersect if they approach within the sum of their tolerances." "If the
  intersection of the tolerance tubes of two edges is non-empty, then each connected component of that
  intersection must intersect a common vertex of the two edges." The same rule applies to faces, whose overlaps
  must be "contractible onto a collection of common edges or vertices".
- §3.3: "Note that tolerances are associated with topology, not geometry." "When a topological operation such as
  splitting an edge or adding a face cannot be performed with existing tolerances, because entities collide, then
  the local tolerances are increased, and redundant topology removed, until a consistent model can be created."
- §4, the boolean, in three phases (imprint, join, select). Imprint compares "low-dimension topologies of the two
  models, before moving on to higher ones":
  - vertex/vertex;
  - vertex/edge: "The new vertex inherits the tolerance of the split edge";
  - edge/edge: "using the sum of the edge tolerances";
  - vertex/face and edge/face: "If an edge is split by this process, the pieces need to be re-compared with other
    edges";
  - face/face: the surface intersector "need not consider curves (i.e. contact areas) already known to be common
    by virtue of edge-edge or edge-face comparison. This can be important, since computation of near-tangent
    intersection curves can be very unstable."
  - Join (§4.4): "When entities of different tolerances correspond, the join operation will use the larger of the
    two tolerances."
- §7.1: approximately tangent surfaces: "intersecting them to an unsuitable tolerance will be very difficult as
  many complex curves may result. Marking one or both of them with a tolerance would overcome this problem."
  §7.3: "Compression normally results in some growth of local tolerances."

**Mapping to monogon [inferred].** `vertex()` is vertex/vertex; `meet` is edge/edge; `pierce` with `locate` is
edge/face; `face_face` is face/face; the `touches` / `flat` logic in `imprint` is Jackson's "already known to be
common". monogon has no explicit vertex/edge or vertex/face stage. Those happen implicitly through pierce end
points, and are where tolerance inheritance has to be added.

### OpenCascade: user guide and reference manual (documentation only) [read by fetch agent unless noted]

- Ordering rule, from the `BRep_Builder` documentation: Tol(Vertex) ≥ Tol(Edge) ≥ Tol(Face). "you can open up
  tolerance but should never restrict it" **[search excerpt]**.
- Boolean Operations guide, "Interferences": "each shape having a boundary representation (vertex, edge, face) has
  an internal value of geometrical tolerance"; interference holds when "the distance between the underlying
  geometry of shapes is less or equal to the sum of tolerances of the shapes"; "Three types of shapes: vertex, edge
  and face – produce six types of BRep interferences."
- New vertices: "computed as the center and the radius of the sphere enclosing the tolerance spheres of the source
  vertices." Vertex on an edge or face: Tol(Vi) = Max(Tol(Vi), D + Tol(Ej)).
- Paves: a pave holds "the vertex Vi and correspondent value of the parameter ti"; a pave block is "a part of the
  object (edge, intersection curve) between neighboring paves"; coinciding pave blocks form a "common block". The
  shrunk range trims a pave block where "Distance (P1, P1c) is equal or less than Tol(V1) + Tol(C)". (monogon's
  `chains` and `stops` are paves under another name **[inferred]**.)
- Intersection curves: "the tolerance value is obtained from an intersection algorithm"; growth: "increase
  Tol(EC12) to get a common part between the edges".
- Fuzzy option: an "additional user-specified tolerance" that handles "touching and near-coincident, misaligned
  entities". Non-destructive mode "allows keeping the input arguments untouched".
- Self-interference due to tolerance: a shape whose vertex spheres overlap is "a self-interfered shape because its
  vertices are interfered", and is rejected as a boolean argument even though `BRepCheck` accepts it.
- Validity of a split edge: "To be valid the distance should be less than Tol(E) for all couples of check-points."
- URL: https://occt3d.com/dev/doc/overview/html/specification__boolean_operations.html (redirected from
  dev.opencascade.org; OCCT 8.0.2).

### ACIS and others [search excerpt]

- Cubit, on ACIS import: it "marks any curves that do not lie on their surfaces to 1E-6 as a tolerant curve, and
  any vertex that does not lie on its curves to 1E-6 as a tolerant vertex."
- Kubotek describes the same idea: attach tolerances where healing fails, "attached to edges and vertices".
- Bentley, on Parasolid: distances below the session precision "are treated as zero".
- I found no primary ACIS documentation for TEDGE/TVERTEX, so their exact rules are unverified.

### Newer work

- Huang, Chen, Shen, Wang, "B-rep Boolean resulting model repair by correcting intersection edges based on
  inference procedure", arXiv:2310.10351 (2023) **[read]**. They give "a local adaptive tolerance estimation
  method for each intersection edge based on its geometric features as well as its origin", with the empirical
  formula "t = k × d(f1) × d(f2) × d(e0) × t0" (the degrees of the two surfaces and of the curve). They also warn
  that "tolerance values will bring uncertainty and inconsistency to the boolean operations". For monogon the
  conditioning rule `residual / sin φ` (recommendation 4) is better grounded than a degree product **[inferred]**,
  but the paper supports tolerances that differ by edge type.
- I found no 2015–2026 paper that supersedes Jackson's model. Production kernels still describe the
  sphere/tube/ordering model above.

## 2. Robustness: exact and adaptive arithmetic, and which applies to curved B-rep

- **Shewchuk (1997)**, DCG 18(3):305–363 **[read, abstract]**: adaptive predicates whose "running time depends on
  the degree of uncertainty of the result"; "The inputs to the predicates may be arbitrary single or double
  precision floating-point numbers." https://www.cs.cmu.edu/~quake/robust.html. Applies to monogon's 2D
  parameter-plane decisions and to all-plane parts.
- **Attene (2020)**, indirect predicates, CAD 10.1016/j.cad.2020.102856 **[read by fetch agent]**.
  - "an indirect predicate considers the primitive geometric elements which are combined to produce such a
    construction."
  - A cascade of plain floating point, semi-static filter, interval arithmetic, then exact expansions.
  - Directed rounding: "we first set the CPU rounding mode to towards_infinity" (not available in stable Rust, so
    use one-ulp stepping instead).
  - "from 3.86 to 11.7 times faster than CGAL".
  - Limit: "intermediate constructions can be represented as polynomial fractions."
  - https://arxiv.org/html/2105.09772v2
- **Cherchi, Livesu, Scateni, Attene (2020)**: intersection points as "unevaluated combinations of input vertices"
  **[search excerpt]**. **Cherchi, Pellacini, Attene, Livesu (2022)**, "Interactive and Robust Mesh Booleans",
  TOG 41(6): interactive robust booleans "up to 200K triangles" **[search excerpt]**. Mesh only.
- **EMBER** (Trettner, Nehring-Wirxel, Kobbelt, TOG 41(4) 2022): exactness "by using a plane-based representation
  … along with recently introduced homogeneous integer coordinates" **[search excerpt]**. Planar only.
- **Lévy (2024/2025)**, arXiv:2405.12949: exact co-refinement and radial sorting for mesh CSG **[search excerpt]**.
  Mesh only.
- **Interval solid modelling:** Hu, Patrikalakis and Ye, "Robust interval solid modelling Part I", CAD 28(10)
  1996 **[search excerpt]** carry interval geometry in the B-rep. A later memo by Sakkalis, Shen and Patrikalakis
  notes that "the topological issues were not studied" **[search excerpt]**.
- **Verdict [inferred].** For curved B-rep there is no exact-arithmetic shortcut: intersections of tori and cones
  are algebraic numbers of high degree. The robust recipe is:
  1. exact or adaptive predicates for the combinatorial 2D and planar decisions;
  2. certified exclusion and isolation (Lipschitz bounds, interval Newton/Krawczyk) for curved ones;
  3. tolerances for the degenerate remainder;
  4. one stored decision per question, so the topology cannot contradict itself.

## 3. Surface/surface intersection that is correct by construction

- **Bartoň, Elber, Hanniel**, "Topologically guaranteed univariate solutions of underconstrained polynomial
  systems via no-loop and single-component tests" (SIAM/ACM GD/SPM 2009 version read; a journal version appeared in
  CAD 2011, **[inferred, not checked]**) **[read]**.
  - The no-loop test bounds each normal field with a cone and asks for a hyperplane missing all feasible tangents.
  - The single-component test: "Once the number of intersections of D with the solution curve is located, the curve
    is traced (two intersections), the domain is discarded (no intersections) or subdivided (more than two
    intersections)."
  - After both tests, "only monotone curves are traced".
  - On earlier trace-from-critical-points methods: "the topological configuration of the intersection curve is not
    guaranteed."
  - https://gershon.cs.technion.ac.il/papers/TopolGuarSSI.pdf
- **Sederberg and Meyers**, "Loop detection in surface patch intersections", CAGD 5(2):161–171 (1988)
  **[search excerpt]**: "The s, t, and tangent cones can ensure there are no closed loops in an intersection curve."
- **Collinear normal points** (Patrikalakis, Maekawa, Cho, *Shape Interrogation*, §5.8.2.3) **[read by fetch
  agent]**: "Collinear normal points provide points inside all intersection loops and all singular points." The
  method splits the patches there so that "starting points are only border points on the boundaries of all
  subdomains created." The book adds that such methods "need to be implemented in exact or RIA for robustness."
  https://web.mit.edu/hyperbook/Patrikalakis-Maekawa-Cho/node109.html. For monogon's implicit surfaces the square
  analogue is the turning-point system of recommendation 5 **[inferred]**.
- **Tangency** (same book, §6.1) **[read by fetch agent]**: "when the two normals are parallel to each other, the
  tangent direction cannot be determined by this method", and "higher-order expansion of the function is required
  at such points to determine the marching direction." https://web.mit.edu/hyperbook/Patrikalakis-Maekawa-Cho/node115.html.
  The formulas are in Ye and Maekawa, "Differential geometry of intersection curves of two surfaces", CAGD
  16(8):767–788 (1999) **[search excerpt]**: tangent, curvature and higher derivatives "for transversal as well as
  tangential intersections".
- **What this means for monogon [inferred].**
  - monogon's `trace` handles the transversal-crossing node (two branches through a tangent point) by stepping
    over it.
  - Higher-order contact and curves of tangency (cylinder in a cylinder of the same radius, sphere in a cylinder)
    need Ye–Maekawa second-order directions or, more simply, the tolerance model: a curve of tangency becomes a
    coincident strip that is classified as `OnSame` / `OnOpposite`, the way coincident planes already are.
  - The touching cases are analytic and enumerable for monogon's surface family: coaxial cylinders/cones/spheres/
    tori, a sphere inscribed in a cylinder or cone, a plane tangent to a cylinder along a line. A closed-form case
    table (a `tangent_set(a, b) -> Option<Curve>`) is probably cheaper and more exact than general second-order
    marching.
- **Certified tracking**: Burr, Hauenstein, Lee, "Certified surface approximations using the interval Krawczyk
  test", arXiv:2602.07718 (2026) **[read, abstract and introduction]**. Duff and Lee, "Certified homotopy tracking
  using the Krawczyk method", ISSAC 2024, arXiv:2402.07053 **[search excerpt]**.
- **Validated tracing**: Mukundan et al. (SM 2004), via a validated ODE solver **[search excerpt]**.

## 4. Performance

- **Binned SAH**: Wald, "On fast construction of SAH-based bounding volume hierarchies", IEEE RT 2007 **[read]**,
  https://www.sci.utah.edu/~wald/Publications/2007/ParallelBVHBuild/fastbuild.pdf. Quotes are in recommendation 6.
  Survey: Meister et al., "A Survey on Bounding Volume Hierarchies for Ray Tracing", CGF 40(2) 2021
  **[search excerpt]**.
- **Simultaneous traversal**: Gottschalk, Lin, Manocha, OBBTree, SIGGRAPH 1996 (UNC TR96-013); Weller, Klein,
  Zachmann 2006 (BVTT cost model) **[search excerpt]**.
- **Rust platform facts.**
  - `std::simd` is nightly-only (https://doc.rust-lang.org/std/simd/) **[search excerpt]**.
  - `f64::next_up` / `next_down` are stable since 1.86 (https://blog.rust-lang.org/2025/04/03/Rust-1.86.0/)
    **[search excerpt]**.
  - `std::thread::scope` has been stable since 1.63 **[inferred from memory; check the docs]**.
- **Hot spots I can see in the code (not profiled) [inferred].**
  - The O(V²) and O(E²) pool scans (recommendation 1).
  - `face_face`'s duplicate-seed check calls `Curve::param` (a linear scan over polyline points) for every seed
    against every curve.
  - `Curve::Isect::eval` re-runs Newton (`refine`) on every evaluation, so `Edge::dist`, `meet` and `pierce` on
    intersection edges pay that each call. A per-edge cache of refined points at the `stops` would remove most of
    it.
  - `regions()` is rebuilt per boolean.
  - Profile first (`perf` / Instruments on `bench pair 20`), as the `performance-engineer` skill requires.

## 5. What comes after

- **STEP reading**: entity list and approach in recommendation 8. The topology chain is confirmed by ISO/TS
  10303-1514 (advanced B-rep): "a Manifold_solid_brep … whose outer boundary is a Closed_shell" and "each face shall
  be an Advanced_face" **[search excerpt]**,
  https://steptools.com/stds/smrl/data/modules/advanced_boundary_representation/sys/4_info_reqs.htm. The uncertainty
  context is `global_uncertainty_assigned_context`, "a subtype of representation_context" holding
  `uncertainty_measure_with_unit` **[search excerpt]**,
  https://www.steptools.com/docs/stp_aim/html/t_global_uncertainty_assigned_context.html. Jackson §6.2 already
  anticipated it: "Entities added to the standard recently allow 'uncertainty' values to be associated with
  geometric definitions" **[read]**.
- **NURBS**:
  - de Boor (1972), "On calculating with B-splines", J. Approx. Theory **[citation only; not read]**;
  - Boehm (1980), CAD 12(4):199–201 **[search excerpt]**;
  - Piegl and Tiller, *The NURBS Book*, 2nd ed., Springer 1997 **[citation only]**;
  - Sederberg and Nishita (1990), Bézier clipping, CAD 22(9) **[citation only]**, with convergence per Wu and Li
    (2022), https://link.springer.com/article/10.1186/s42492-022-00114-3 **[search excerpt]**.
- **Fillets**:
  - Choi and Ju, "Constant-radius blending in surface modeling", CAD 21(4):213–220 (1989) **[search excerpt]**.
  - The offset-spine approach and its obstacle, as quoted in recommendation 9; secondary sources found through
    search: https://www2.cs.utah.edu/gdc/publications/papers/kim95.pdf and
    https://ir.lib.nycu.edu.tw/bitstream/11536/824/1/A1997YA42800002.pdf.

## Not verified

- The Ye–Maekawa formulas, Sederberg–Meyers' cone construction, Choi–Ju's algorithm, de Boor (1972) and the
  Parasolid/ACIS primary documentation were not read in full; only citations or search excerpts were seen.
- Every derivation marked [inferred] has a stated test. None has been run, and no code was written or executed for
  this report.
- No profile of monogon was taken, so every speed-up is a hypothesis until `bench` shows it.
