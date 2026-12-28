use std::fmt;

use crate::generation::Vertex;

#[derive(Clone)]
pub struct Aabb {
    pub min: Vertex,
    pub max: Vertex,
}

impl fmt::Display for Aabb {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} to {}", self.min, self.max)
    }
}

impl Aabb {
    pub fn translate(&self, offset: Vertex) -> Self {
        Self {
            min: self.min + offset,
            max: self.max + offset,
        }
    }

    /// The smallest box that contains this box after rotating it. See [`Vertex::rotate`]
    pub fn rotate(&self, degrees: Vertex) -> Self {
        let Self { min, max } = *self;
        let mut corners = [min.x, max.x].into_iter().flat_map(|x| {
            [min.y, max.y]
                .into_iter()
                .flat_map(move |y| [min.z, max.z].map(|z| Vertex { x, y, z }.rotate(degrees)))
        });
        let first = corners.next().expect("a box has 8 corners");
        let (min, max) = corners.fold((first, first), |(min, max), corner| {
            (min.min(corner), max.max(corner))
        });
        Self { min, max }
    }

    /// The smallest box that contains both boxes
    pub fn union(&self, other: &Self) -> Self {
        Self {
            min: self.min.min(other.min),
            max: self.max.max(other.max),
        }
    }

    /// The box that both boxes share. If they don't touch, `min` is past `max` on some axis
    pub fn intersection(&self, other: &Self) -> Self {
        Self {
            min: self.min.max(other.min),
            max: self.max.min(other.max),
        }
    }
}
