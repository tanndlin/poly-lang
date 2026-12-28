use crate::{codegen::Aabb, evaluation::Primitive, generation::Vertex};

/// Primitives, along with how they are moved and combined
#[derive(Debug, Clone, PartialEq, derive_more::From)]
pub enum Shape {
    #[from]
    Primitive(Primitive),
    /// The shape, moved by the offset
    Translation { shape: Box<Shape>, offset: Vertex },
    /// The shape, turned around the x axis, then y, then z. See [`Vertex::rotate`]
    Rotation { shape: Box<Shape>, degrees: Vertex },
    /// Everything that is inside either shape
    Union(Box<Shape>, Box<Shape>),
    /// Only what is inside both shapes
    Intersection(Box<Shape>, Box<Shape>),
    /// What is inside the first shape but not the second
    Difference(Box<Shape>, Box<Shape>),
}

impl Shape {
    pub fn get_bounds(&self) -> Aabb {
        match self {
            Shape::Primitive(p) => p.get_bounds(),
            Shape::Translation { shape, offset } => shape.get_bounds().translate(*offset),
            Shape::Rotation { shape, degrees } => shape.get_bounds().rotate(*degrees),
            Shape::Union(a, b) => a.get_bounds().union(&b.get_bounds()),
            Shape::Intersection(a, b) => a.get_bounds().intersection(&b.get_bounds()),
            // Cutting never makes a shape bigger
            Shape::Difference(a, _) => a.get_bounds(),
        }
    }
}
