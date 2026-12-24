use crate::{codegen::Aabb, generation::Vertex};

/// A shape, described by its parameters rather than by a mesh
#[derive(Debug, Clone, PartialEq)]
pub enum Primitive {
    /// A sphere around the origin with this radius
    Sphere {
        radius: f32,
    },
    Cuboid(Cuboid),
}
impl Primitive {
    pub fn get_bounds(&self) -> Aabb {
        match self {
            Primitive::Sphere { radius } => Aabb {
                min: Vertex::one().scale(-radius),
                max: Vertex::one().scale(*radius),
            },
            Primitive::Cuboid(Cuboid { x, y, z }) => Aabb {
                min: Vertex::zero(),
                max: Vertex {
                    x: *x,
                    y: *y,
                    z: *z,
                },
            },
        }
    }
}

/// A box with one corner at the origin, reaching to (x, y, z)
#[derive(Debug, Clone, PartialEq)]
pub struct Cuboid {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Cuboid {
    pub fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }
}
