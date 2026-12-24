use std::fmt::{Display, Formatter, Result};

use crate::generation::Vertex;

pub struct Object {
    pub verts: Vec<Vertex>,
    /// Each face lists 0-based indices into `verts`
    pub faces: Vec<Vec<usize>>,
}

/// Formats as the contents of a Wavefront .obj file
impl Display for Object {
    fn fmt(&self, f: &mut Formatter<'_>) -> Result {
        for Vertex { x, y, z } in &self.verts {
            writeln!(f, "v {x} {y} {z}")?;
        }

        for face in &self.faces {
            write!(f, "f")?;
            for i in face {
                // .obj indices are 1-based
                write!(f, " {}", i + 1)?;
            }
            writeln!(f)?;
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn displays_as_obj() {
        let vert = |x, y, z| Vertex { x, y, z };
        let object = Object {
            verts: vec![
                vert(0.0, 0.0, 0.0),
                vert(1.5, 0.0, 0.0),
                vert(0.0, -1.0, 0.0),
            ],
            faces: vec![vec![0, 1, 2]],
        };

        assert_eq!(
            object.to_string(),
            "v 0 0 0\nv 1.5 0 0\nv 0 -1 0\nf 1 2 3\n"
        );
    }
}
