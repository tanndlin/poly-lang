use std::{collections::HashMap, fmt};

mod aabb;
mod codegen_error;
mod op;
mod sdf_program;
#[cfg(feature = "preview")]
mod wgsl;

pub use aabb::Aabb;
pub use codegen_error::{CodegenError, CodegenErrorKind};
pub use op::Op;
pub use sdf_program::SDFProgram;

use crate::{
    evaluation::{Cylinder, Primitive, Shape, Sphere},
    generation::sin_cos_degrees,
};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Val(pub u32);

impl fmt::Display for Val {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "v{}", self.0)
    }
}

#[derive(Default)]
struct Builder {
    ops: Vec<Op>,
    seen: HashMap<Op, Val>,
}

impl Builder {
    fn push(&mut self, op: Op) -> Val {
        if let Some(&v) = self.seen.get(&op) {
            return v; // already computed, reuse it
        }
        let v = Val(u32::try_from(self.ops.len()).expect("too many ops"));
        self.ops.push(op);
        self.seen.insert(op, v);
        v
    }

    fn mul_const(&mut self, a: Val, c: f32) -> Val {
        let c = self.push(Op::Const(c.to_bits()));
        self.push(Op::Mul(a, c))
    }

    fn sub_const(&mut self, a: Val, c: f32) -> Val {
        let c = self.push(Op::Const(c.to_bits()));
        self.push(Op::Sub(a, c))
    }
}

/// Compiles a shape into the ops that work out the distance from (x, y, z) to its surface
#[allow(clippy::unnecessary_wraps, reason = "no shape can fail to compile yet")]
pub fn generate(shape: &Shape) -> Result<SDFProgram, CodegenError> {
    let mut builder = Builder::default();
    let point = [Op::X, Op::Y, Op::Z].map(|op| builder.push(op));
    let result = shape.compile(&mut builder, point);
    let bounds = shape.get_bounds();
    Ok(SDFProgram {
        ops: builder.ops,
        result,
        bounds,
    })
}

impl Shape {
    /// Returns the op that holds the distance
    fn compile(&self, builder: &mut Builder, point: [Val; 3]) -> Val {
        match self {
            Shape::Primitive(primitive) => primitive.compile(builder, point),
            Shape::Translation { shape, offset } => {
                // Moving the shape one way is the same as moving the point the other way
                let [x, y, z] = point;
                let point = [(x, offset.x), (y, offset.y), (z, offset.z)]
                    .map(|(p, offset)| builder.sub_const(p, offset));
                shape.compile(builder, point)
            }
            Shape::Rotation { shape, degrees } => {
                // Like above, turn the point the other way. That also means undoing the last
                // axis first
                let mut point = point;
                let angles = [degrees.x, degrees.y, degrees.z];
                for (axis, angle) in angles.into_iter().enumerate().rev() {
                    if angle == 0.0 {
                        continue;
                    }
                    let (sin, cos) = sin_cos_degrees(angle);
                    let (a, b) = ((axis + 1) % 3, (axis + 2) % 3);
                    let [a_cos, b_cos] = [point[a], point[b]].map(|p| builder.mul_const(p, cos));
                    let [a_sin, b_sin] = [point[a], point[b]].map(|p| builder.mul_const(p, sin));
                    point[a] = builder.push(Op::Add(a_cos, b_sin));
                    point[b] = builder.push(Op::Sub(b_cos, a_sin));
                }
                shape.compile(builder, point)
            }
            Shape::Union(a, b) => {
                let a = a.compile(builder, point);
                let b = b.compile(builder, point);
                builder.push(Op::Min(a, b))
            }
            Shape::Intersection(a, b) => {
                let a = a.compile(builder, point);
                let b = b.compile(builder, point);
                builder.push(Op::Max(a, b))
            }
            Shape::Difference(a, b) => {
                let a = a.compile(builder, point);
                let b = b.compile(builder, point);
                // Negating a distance turns the shape inside out
                let outside_b = builder.push(Op::Neg(b));
                builder.push(Op::Max(a, outside_b))
            }
        }
    }
}

impl Primitive {
    /// Returns the op that holds the distance
    #[allow(clippy::many_single_char_names)]
    fn compile(&self, builder: &mut Builder, [x, y, z]: [Val; 3]) -> Val {
        match self {
            Primitive::Sphere(Sphere { radius }) => {
                let xx = builder.push(Op::Mul(x, x));
                let yy = builder.push(Op::Mul(y, y));
                let zz = builder.push(Op::Mul(z, z));
                let s = builder.push(Op::Add(xx, yy));
                let s = builder.push(Op::Add(s, zz));
                let len = builder.push(Op::Sqrt(s));
                builder.sub_const(len, *radius)
            }
            Primitive::Cylinder(Cylinder { radius, length }) => {
                // How far the point is outside the curved side, and outside the flat ends
                let yy = builder.push(Op::Mul(y, y));
                let zz = builder.push(Op::Mul(z, z));
                let s = builder.push(Op::Add(yy, zz));
                let from_axis = builder.push(Op::Sqrt(s));
                let side = builder.sub_const(from_axis, *radius);
                let abs = builder.push(Op::Abs(x));
                let end = builder.sub_const(abs, length / 2.0);
                let zero = builder.push(Op::Const(0.0f32.to_bits()));

                // From here it's a 2D box, see the cuboid below
                let [ss, ee] = [side, end].map(|q| {
                    let q = builder.push(Op::Max(q, zero));
                    builder.push(Op::Mul(q, q))
                });
                let s = builder.push(Op::Add(ss, ee));
                let outside = builder.push(Op::Sqrt(s));

                let m = builder.push(Op::Max(side, end));
                let inside = builder.push(Op::Min(m, zero));

                builder.push(Op::Add(outside, inside))
            }
            Primitive::Cuboid(cuboid) => {
                let b = cuboid.half_extents();

                // q = |p| - b, how far outside the box the point is along each axis
                let [qx, qy, qz] = [(x, b.x), (y, b.y), (z, b.z)].map(|(p, b)| {
                    let abs = builder.push(Op::Abs(p));
                    builder.sub_const(abs, b)
                });
                let zero = builder.push(Op::Const(0.0f32.to_bits()));

                // Outside: length(max(q, 0)), the distance to the nearest face, edge or corner
                let [xx, yy, zz] = [qx, qy, qz].map(|q| {
                    let q = builder.push(Op::Max(q, zero));
                    builder.push(Op::Mul(q, q))
                });
                let s = builder.push(Op::Add(xx, yy));
                let s = builder.push(Op::Add(s, zz));
                let outside = builder.push(Op::Sqrt(s));

                // Inside: min(max(q.x, q.y, q.z), 0), minus the distance to the nearest face
                let m = builder.push(Op::Max(qx, qy));
                let m = builder.push(Op::Max(m, qz));
                let inside = builder.push(Op::Min(m, zero));

                // One of the two is always 0
                builder.push(Op::Add(outside, inside))
            }
        }
    }
}
