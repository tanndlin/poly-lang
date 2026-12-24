use crate::{codegen::Aabb, generation::Vertex};

/// A shape, described by its parameters rather than by a mesh
#[derive(Debug, Clone, PartialEq)]
pub enum Primitive {
    /// A sphere around the origin with this radius
    Sphere(Sphere),
    Cuboid(Cuboid),
    /// Everything that is inside either shape
    Union(Box<Primitive>, Box<Primitive>),
    /// Only what is inside both shapes
    Intersection(Box<Primitive>, Box<Primitive>),
}

impl Primitive {
    pub fn get_bounds(&self) -> Aabb {
        match self {
            Primitive::Sphere(s) => s.get_bounds(),
            Primitive::Cuboid(c) => c.get_bounds(),
            Primitive::Union(a, b) => a.get_bounds().union(&b.get_bounds()),
            Primitive::Intersection(a, b) => a.get_bounds().intersection(&b.get_bounds()),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Sphere {
    pub radius: f32,
}

impl Sphere {
    pub fn get_bounds(&self) -> Aabb {
        Aabb {
            min: Vertex::one().scale(-self.radius),
            max: Vertex::one().scale(self.radius),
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

    pub fn get_bounds(&self) -> Aabb {
        Aabb {
            min: Vertex::zero(),
            max: Vertex {
                x: self.x,
                y: self.y,
                z: self.z,
            },
        }
    }

    pub fn center(&self) -> Vertex {
        Vertex {
            x: self.x / 2.0,
            y: self.y / 2.0,
            z: self.z / 2.0,
        }
    }
}
