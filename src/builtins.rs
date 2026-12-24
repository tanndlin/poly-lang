use crate::{
    codegen::{Object, Value, Vertex},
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
        name: "box",
        args: &[Type::Number, Type::Number, Type::Number],
        return_type: Type::Solid,
        call: |args| {
            Value::Solid(Object::cuboid(
                number(args, 0),
                number(args, 1),
                number(args, 2),
            ))
        },
    },
    Builtin {
        name: "move",
        args: &[Type::Solid, Type::Number, Type::Number, Type::Number],
        return_type: Type::Solid,
        call: |args| {
            let mut object = solid(args, 0);
            let delta = Vertex::new(number(args, 1), number(args, 2), number(args, 3));
            object.translate(delta);

            Value::Solid(object)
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

fn solid(args: &[Value], index: usize) -> Object {
    match &args[index] {
        Value::Solid(object) => object.clone(),
        Value::Number(_) => unreachable!("argument {index} was type checked as a solid"),
    }
}

fn number(args: &[Value], index: usize) -> f64 {
    match args[index] {
        Value::Number(n) => n,
        Value::Solid(_) => unreachable!("argument {index} was type checked as a number"),
    }
}
