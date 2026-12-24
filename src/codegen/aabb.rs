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
