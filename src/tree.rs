//! A tree of boxes: which of many boxes meet a given box, or a ray, found without looking at every one.
//!
//! A boolean asks which edges of one solid might cross which faces of the other, and which faces a ray passes
//! through. Asking every pair costs the product of the two sizes. The tree sorts the boxes into a hierarchy in which
//! every node's box holds all the boxes below it, so a question that misses a node skips everything under it.
use crate::math::*;

/// A box, by its lowest and its highest corner.
pub type Bounds = (V3, V3);

pub struct Tree {
    boxes: Vec<Bounds>,
    /// The boxes' indices, in an order in which every node owns a contiguous run of them.
    order: Vec<usize>,
    nodes: Vec<Node>,
}

struct Node {
    lo: V3,
    hi: V3,
    /// The run of `order` below this node.
    from: usize,
    to: usize,
    kids: Option<[usize; 2]>,
}

/// Do two boxes share a point?
pub fn overlap((lo, hi): Bounds, (a, b): Bounds) -> bool {
    lo.x <= b.x && a.x <= hi.x && lo.y <= b.y && a.y <= hi.y && lo.z <= b.z && a.z <= hi.z
}

/// The box grown by d on every side.
pub fn pad((lo, hi): Bounds, d: f64) -> Bounds {
    (lo - v3(d, d, d), hi + v3(d, d, d))
}

impl Tree {
    pub fn new(boxes: Vec<Bounds>) -> Tree {
        let mut tree = Tree { order: (0..boxes.len()).collect(), boxes, nodes: vec![] };
        tree.build(0, tree.boxes.len());
        tree
    }

    /// Make the node for order[from..to] and, below it, the nodes for its two halves. Returns the node's index.
    fn build(&mut self, from: usize, to: usize) -> usize {
        let far = v3(f64::MAX, f64::MAX, f64::MAX);
        let (lo, hi) = self.order[from..to].iter().fold((far, -far), |(lo, hi), &i| (lo.min(self.boxes[i].0), hi.max(self.boxes[i].1)));
        let id = self.nodes.len();
        self.nodes.push(Node { lo, hi, from, to, kids: None });
        if to - from > 4 {
            // Halve the boxes at the median of their centres, along the axis on which the centres spread furthest.
            let boxes = &self.boxes;
            let centre = |i: usize, k: usize| {
                let c = (boxes[i].0 + boxes[i].1) * 0.5;
                [c.x, c.y, c.z][k]
            };
            let spread = |k: usize| {
                let (a, b) = self.order[from..to].iter().fold((f64::MAX, f64::MIN), |(a, b), &i| (a.min(centre(i, k)), b.max(centre(i, k))));
                b - a
            };
            let k = (0..3).max_by(|&a, &b| spread(a).total_cmp(&spread(b))).unwrap_or(0);
            let mid = (from + to) / 2;
            self.order[from..to].select_nth_unstable_by(mid - from, |&i, &j| centre(i, k).total_cmp(&centre(j, k)));
            let kids = [self.build(from, mid), self.build(mid, to)];
            self.nodes[id].kids = Some(kids);
        }
        id
    }

    /// The boxes a test accepts. The test must accept any box that holds a box it accepts, since that is how it is
    /// put to the nodes. They come back in increasing order, as they were given.
    fn find(&self, hit: impl Fn(Bounds) -> bool) -> Vec<usize> {
        let (mut found, mut todo) = (vec![], vec![0]);
        while let Some(n) = todo.pop() {
            let Some(node) = self.nodes.get(n).filter(|node| hit((node.lo, node.hi))) else { continue };
            match node.kids {
                Some(kids) => todo.extend(kids),
                None => found.extend(self.order[node.from..node.to].iter().filter(|&&i| hit(self.boxes[i]))),
            }
        }
        found.sort();
        found
    }

    /// The boxes that share a point with this one.
    pub fn overlapping(&self, b: Bounds) -> Vec<usize> {
        self.find(|node| overlap(node, b))
    }

    /// The boxes that the segment from p to p + d * far passes through.
    pub fn along(&self, p: V3, d: V3, far: f64) -> Vec<usize> {
        // A box is three slabs, one per axis. The segment is in a slab for a range of its parameter, and in the box
        // where the three ranges overlap.
        self.find(|(lo, hi)| {
            let (mut t0, mut t1) = (0.0f64, far);
            for (p, d, lo, hi) in [(p.x, d.x, lo.x, hi.x), (p.y, d.y, lo.y, hi.y), (p.z, d.z, lo.z, hi.z)] {
                if d.abs() < 1e-300 {
                    if p < lo || p > hi {
                        return false;
                    }
                    continue;
                }
                let (a, b) = ((lo - p) / d, (hi - p) / d);
                (t0, t1) = (t0.max(a.min(b)), t1.min(a.max(b)));
            }
            t0 <= t1
        })
    }
}
