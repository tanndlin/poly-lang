/// A shape, described by its parameters rather than by a mesh
#[derive(Debug, Clone, PartialEq)]
pub enum Primitive {
    /// A sphere around the origin with this radius
    Sphere {
        radius: f64,
    },
    Cuboid(Cuboid),
}

/// A box with one corner at the origin, reaching to (x, y, z)
#[derive(Debug, Clone, PartialEq)]
pub struct Cuboid {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Cuboid {
    pub fn new(x: f64, y: f64, z: f64) -> Self {
        Self { x, y, z }
    }
}
