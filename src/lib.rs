//! monogon: a complete B-rep CAD kernel in about 2,000 lines of readable Rust.
//!
//! Read it in this order, which is also the order things depend on each other:
//!
//! 1. [`math`]: vectors and frames.
//! 2. [`geom`]: curves and surfaces, the shapes of things.
//! 3. [`topo`]: vertices, edges and faces, and how they connect into a solid.
//! 4. [`sweep`]: making solids by extruding and revolving outlines.
//! 5. [`isect`]: where curves and surfaces cross.
//! 6. [`boolean`]: union, difference and intersection.
//! 7. [`query`]: point-in-solid, volume, area, centre of mass.
//! 8. [`mesh`]: triangles for display and STL.
//! 9. [`step`]: export to the format other CAD systems read.
//! 10. [`shape`]: the lazy front end that ties it together.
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

pub use boolean::{BoolOp, Side, boolean, imprint};
pub use geom::{Curve, Surface};
pub use math::{Frame, P2, TOL, V3, v3};
pub use mesh::Mesh;
pub use query::Mass;
pub use shape::Shape;
pub use sweep::{Profile, extrude, revolve};
pub use topo::{Edge, Face, Solid, Topology};
