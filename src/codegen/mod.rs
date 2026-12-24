use std::{collections::HashMap, fmt};

mod aabb;
mod codegen_error;
mod op;
mod sdf_program;

pub use aabb::Aabb;
pub use codegen_error::{CodegenError, CodegenErrorKind};
pub use op::Op;
pub use sdf_program::SDFProgram;

use crate::evaluation::Primitive;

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
        let v = Val(self.ops.len() as u32);
        self.ops.push(op);
        self.seen.insert(op, v);
        v
    }

    fn sub_const(&mut self, a: Val, c: f32) -> Val {
        let c = self.push(Op::Const(c.to_bits()));
        self.push(Op::Sub(a, c))
    }
}

/// Compiles a shape into the ops that work out the distance from (x, y, z) to its surface
pub fn generate(shape: &Primitive) -> Result<SDFProgram, CodegenError> {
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

impl Primitive {
    /// Returns the op that holds the distance
    #[allow(clippy::many_single_char_names)]
    fn compile(&self, builder: &mut Builder, [x, y, z]: [Val; 3]) -> Val {
        match self {
            Primitive::Sphere { radius } => {
                let xx = builder.push(Op::Mul(x, x));
                let yy = builder.push(Op::Mul(y, y));
                let zz = builder.push(Op::Mul(z, z));
                let s = builder.push(Op::Add(xx, yy));
                let s = builder.push(Op::Add(s, zz));
                let len = builder.push(Op::Sqrt(s));
                builder.sub_const(len, *radius as f32)
            }
            Primitive::Cuboid(_) => todo!(),
        }
    }
}
