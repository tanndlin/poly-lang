use std::fmt;

use crate::codegen::Val;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Op {
    X,
    Y,
    Z,
    Const(u32), // f32 bits, since f32 isn't Eq or Hash
    Add(Val, Val),
    Sub(Val, Val),
    Mul(Val, Val),
    Min(Val, Val),
    Max(Val, Val),
    Neg(Val),
    Abs(Val),
    Sqrt(Val),
}

impl fmt::Display for Op {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Op::X => write!(f, "x"),
            Op::Y => write!(f, "y"),
            Op::Z => write!(f, "z"),
            Op::Const(bits) => write!(f, "const {}", f32::from_bits(*bits)),
            Op::Add(a, b) => write!(f, "add {a}, {b}"),
            Op::Sub(a, b) => write!(f, "sub {a}, {b}"),
            Op::Mul(a, b) => write!(f, "mul {a}, {b}"),
            Op::Min(a, b) => write!(f, "min {a}, {b}"),
            Op::Max(a, b) => write!(f, "max {a}, {b}"),
            Op::Neg(a) => write!(f, "neg {a}"),
            Op::Abs(a) => write!(f, "abs {a}"),
            Op::Sqrt(a) => write!(f, "sqrt {a}"),
        }
    }
}
