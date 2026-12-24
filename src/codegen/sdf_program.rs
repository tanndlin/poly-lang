use crate::codegen::{Op, Val};

pub struct SDFProgram {
    pub ops: Vec<Op>,
    pub result: Val,
}
