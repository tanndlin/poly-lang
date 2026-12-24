use std::fmt;

pub struct Object {
    pub vertices: Vec<Vertex>,
    /// Each face lists its corners in order, as indices into `vertices` counted from 0.
    pub faces: Vec<Vec<usize>>,
}

pub struct Vertex {
    pub x: f64,
    pub y: f64,
    pub z: f64,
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
