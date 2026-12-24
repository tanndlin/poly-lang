use crate::{
    evaluation::{Cuboid, Primitive, Sphere, Value},
    type_check::{FunctionType, Type},
};

/// A function every program can call without declaring it
pub struct Builtin {
    pub name: &'static str,
    args: &'static [Type],
    return_type: Type,
    /// Only called with arguments that match `args`, which the type checker makes sure of
    pub call: fn(&[Value]) -> Value,
}

pub const BUILTINS: &[Builtin] = &[
    Builtin {
        name: "sphere",
        args: &[Type::Number],
        return_type: Type::Solid,
        call: |args| {
            Primitive::Sphere(Sphere {
                radius: number(args, 0),
            })
            .into()
        },
    },
    Builtin {
        name: "box",
        args: &[Type::Number, Type::Number, Type::Number],
        return_type: Type::Solid,
        call: |args| {
            Primitive::Cuboid(Cuboid::new(
                number(args, 0),
                number(args, 1),
                number(args, 2),
            ))
            .into()
        },
    },
];

impl Builtin {
    pub fn find(name: &str) -> Option<&'static Self> {
        BUILTINS.iter().find(|builtin| builtin.name == name)
    }

    pub fn function_type(&self) -> FunctionType {
        FunctionType {
            args: self.args.to_vec(),
            return_type: self.return_type.clone(),
        }
    }
}

#[allow(dead_code)]
fn solid(args: &[Value], index: usize) -> Primitive {
    match &args[index] {
        Value::Primitive(primitive) => primitive.clone(),
        Value::Number(_) => unreachable!("argument {index} was type checked as a solid"),
    }
}

fn number(args: &[Value], index: usize) -> f32 {
    match args[index] {
        Value::Number(n) => n,
        Value::Primitive(_) => unreachable!("argument {index} was type checked as a number"),
    }
}
