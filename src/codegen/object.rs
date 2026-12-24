use std::fmt;

#[derive(Clone)]
pub struct Object {
    pub vertices: Vec<Vertex>,
    /// Each face lists its corners in order, as indices into `vertices` counted from 0.
    pub faces: Vec<Vec<usize>>,
}

#[derive(Clone)]
pub struct Vertex {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Object {
    /// A box with one corner at the origin, reaching to (x, y, z)
    pub fn cuboid(x: f64, y: f64, z: f64) -> Self {
        let vertex = |x, y, z| Vertex { x, y, z };
        Self {
            vertices: vec![
                vertex(0.0, 0.0, 0.0),
                vertex(x, 0.0, 0.0),
                vertex(x, y, 0.0),
                vertex(0.0, y, 0.0),
                vertex(0.0, 0.0, z),
                vertex(x, 0.0, z),
                vertex(x, y, z),
                vertex(0.0, y, z),
            ],
            // Corners go counterclockwise seen from outside, so every face points outwards
            faces: vec![
                vec![0, 3, 2, 1],
                vec![4, 5, 6, 7],
                vec![0, 1, 5, 4],
                vec![1, 2, 6, 5],
                vec![2, 3, 7, 6],
                vec![3, 0, 4, 7],
            ],
        }
    }
}

/// Writes the object in OBJ format
impl fmt::Display for Object {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for vertex in &self.vertices {
            writeln!(f, "{vertex}")?;
        }
        for face in &self.faces {
            write!(f, "f")?;
            for index in face {
                // OBJ counts vertices from 1
                write!(f, " {}", index + 1)?;
            }
            writeln!(f)?;
        }
        Ok(())
    }
}

impl fmt::Display for Vertex {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "v {} {} {}", self.x, self.y, self.z)
    }
}
