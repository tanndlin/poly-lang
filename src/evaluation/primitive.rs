use crate::{codegen::Aabb, generation::Vertex};

/// A basic shape at the origin, described by its parameters rather than by a mesh
#[derive(Debug, Clone, PartialEq)]
pub enum Primitive {
    /// A sphere around the origin with this radius
    Sphere(Sphere),
    Cuboid(Cuboid),
    Cylinder(Cylinder),
}

impl Primitive {
    pub fn get_bounds(&self) -> Aabb {
        match self {
            Primitive::Sphere(s) => s.get_bounds(),
            Primitive::Cuboid(c) => c.get_bounds(),
            Primitive::Cylinder(c) => c.get_bounds(),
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

/// A cylinder around the origin, running along the x axis
#[derive(Debug, Clone, PartialEq)]
pub struct Cylinder {
    pub radius: f32,
    pub length: f32,
}

impl Cylinder {
    pub fn get_bounds(&self) -> Aabb {
        let half = Vertex {
            x: self.length / 2.0,
            y: self.radius,
            z: self.radius,
        };
        Aabb {
            min: half.scale(-1.0),
            max: half,
        }
    }
}

/// A box around the origin, with these side lengths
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
        let half = self.half_extents();
        Aabb {
            min: half.scale(-1.0),
            max: half,
        }
    }

    /// How far the box reaches from its center along each axis
    pub fn half_extents(&self) -> Vertex {
        Vertex {
            x: self.x / 2.0,
            y: self.y / 2.0,
            z: self.z / 2.0,
        }
    }
}
