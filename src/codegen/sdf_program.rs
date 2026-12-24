use crate::codegen::{Aabb, Op, Val};

pub struct SDFProgram {
    pub ops: Vec<Op>,
    pub result: Val,
    pub bounds: Aabb,
}
