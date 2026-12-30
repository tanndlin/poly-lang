use std::{
    fmt,
    ops::{Add, AddAssign, Sub, SubAssign},
};

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Vertex {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl fmt::Display for Vertex {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "({}, {}, {})", self.x, self.y, self.z)
    }
}

/// The sine and cosine of an angle in degrees. Exact for quarter turns, so that they don't leave
/// shapes slightly tilted
#[must_use]
pub fn sin_cos_degrees(degrees: f32) -> (f32, f32) {
    let (sin, cos) = degrees.to_radians().sin_cos();
    if degrees % 90.0 == 0.0 {
        (sin.round(), cos.round())
    } else {
        (sin, cos)
    }
}

impl Vertex {
    #[must_use]
    pub fn zero() -> Self {
        Self::default()
    }

    /// A vertex with every component set to `value`
    #[must_use]
    pub fn splat(value: f32) -> Self {
        Self {
            x: value,
            y: value,
            z: value,
        }
    }

    /// The smaller of the two in each component
    #[must_use]
    pub fn min(self, other: Self) -> Self {
        Self {
            x: self.x.min(other.x),
            y: self.y.min(other.y),
            z: self.z.min(other.z),
        }
    }

    /// The larger of the two in each component
    #[must_use]
    pub fn max(self, other: Self) -> Self {
        Self {
            x: self.x.max(other.x),
            y: self.y.max(other.y),
            z: self.z.max(other.z),
        }
    }

    #[must_use]
    pub fn scale(&self, factor: f32) -> Self {
        Self {
            x: self.x * factor,
            y: self.y * factor,
            z: self.z * factor,
        }
    }

    /// Rotates around the origin by an angle for each axis: first around x, then y, then z.
    /// Counterclockwise when looking from the positive end of the axis towards the origin
    #[must_use]
    pub fn rotate(self, degrees: Self) -> Self {
        let mut point = [self.x, self.y, self.z];
        for (axis, angle) in [degrees.x, degrees.y, degrees.z].into_iter().enumerate() {
            let (sin, cos) = sin_cos_degrees(angle);
            let (a, b) = ((axis + 1) % 3, (axis + 2) % 3);
            (point[a], point[b]) = (
                point[a] * cos - point[b] * sin,
                point[b] * cos + point[a] * sin,
            );
        }
        let [x, y, z] = point;
        Self { x, y, z }
    }

    #[must_use]
    pub fn abs(&self) -> Self {
        Self {
            x: self.x.abs(),
            y: self.y.abs(),
            z: self.z.abs(),
        }
    }
}

impl Add for Vertex {
    type Output = Self;

    fn add(mut self, rhs: Self) -> Self {
        self += rhs;
        self
    }
}

impl AddAssign for Vertex {
    fn add_assign(&mut self, rhs: Self) {
        self.x += rhs.x;
        self.y += rhs.y;
        self.z += rhs.z;
    }
}

impl Sub for Vertex {
    type Output = Self;

    fn sub(mut self, rhs: Self) -> Self {
        self -= rhs;
        self
    }
}

impl SubAssign for Vertex {
    fn sub_assign(&mut self, rhs: Self) {
        self.x -= rhs.x;
        self.y -= rhs.y;
        self.z -= rhs.z;
    }
}
