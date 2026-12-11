//! monogon: a B-rep CAD kernel that aims to be industrial and stay lean, grown from nanogon.
//!
//! Read it in this order, which is also the order things depend on each other:
//!
//! 1. [`math`]: vectors and frames.
//! 2. [`geom`]: curves and surfaces, the shapes of things.
//! 3. [`tree`]: a tree of boxes, to find what is near what without trying every pair.
//! 4. [`topo`]: vertices, edges and faces, and how they connect into a solid.
//! 5. [`sweep`]: making solids by extruding and revolving outlines.
//! 6. [`isect`]: where curves and surfaces cross.
//! 7. [`boolean`]: union, difference and intersection.
//! 8. [`query`]: point-in-solid, volume, area, centre of mass.
//! 9. [`mesh`]: triangles for display and STL.
//! 10. [`step`]: export to the format other CAD systems read.
//! 11. [`shape`]: the lazy front end that ties it together.
//!
//! ```
//! use monogon::*;
//! let plate = Shape::cuboid(60.0, 40.0, 10.0);
//! let hole = Shape::cylinder(5.0, 10.0).translate(30.0, 20.0, 0.0);
//! let part = (plate - hole).realize().unwrap();
//! assert_eq!(part.check().unwrap().genus, 1); // one hole through it
//! assert!((part.mass().volume - (24000.0 - 250.0 * std::f64::consts::PI)).abs() < 1e-6);
//! ```
pub mod boolean;
pub mod geom;
pub mod isect;
pub mod math;
pub mod mesh;
pub mod query;
pub mod shape;
pub mod step;
pub mod sweep;
pub mod topo;
pub mod tree;

pub use boolean::{BoolOp, Side, boolean, imprint};
pub use geom::{Curve, Surface};
pub use math::{Frame, P2, TOL, V3, v3};
pub use mesh::Mesh;
pub use query::Mass;
pub use shape::Shape;
pub use sweep::{Profile, extrude, revolve};
pub use topo::{Edge, Face, Solid, Topology};
