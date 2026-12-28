use crate::{
    evaluation::{Cuboid, Cylinder, Primitive, Shape, Sphere, Value},
    generation::Vertex,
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
            let radius = number(args, 0);
            Value::Shape(Primitive::Sphere(Sphere { radius }).into())
        },
    },
    Builtin {
        name: "box",
        args: &[Type::Number, Type::Number, Type::Number],
        return_type: Type::Solid,
        call: |args| {
            let cuboid = Cuboid::new(number(args, 0), number(args, 1), number(args, 2));
            Value::Shape(Primitive::Cuboid(cuboid).into())
        },
    },
    Builtin {
        name: "cylinder",
        args: &[Type::Number, Type::Number],
        return_type: Type::Solid,
        call: |args| {
            let cylinder = Cylinder {
                radius: number(args, 0),
                length: number(args, 1),
            };
            Value::Shape(Primitive::Cylinder(cylinder).into())
        },
    },
    Builtin {
        name: "move",
        args: &[Type::Solid, Type::Number, Type::Number, Type::Number],
        return_type: Type::Solid,
        call: |args| {
            Value::Shape(Shape::Translation {
                shape: Box::new(solid(args, 0)),
                offset: Vertex {
                    x: number(args, 1),
                    y: number(args, 2),
                    z: number(args, 3),
                },
            })
        },
    },
    Builtin {
        name: "rotate",
        args: &[Type::Solid, Type::Number, Type::Number, Type::Number],
        return_type: Type::Solid,
        call: |args| {
            Value::Shape(Shape::Rotation {
                shape: Box::new(solid(args, 0)),
                degrees: Vertex {
                    x: number(args, 1),
                    y: number(args, 2),
                    z: number(args, 3),
                },
            })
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

fn solid(args: &[Value], index: usize) -> Shape {
    match &args[index] {
        Value::Shape(shape) => shape.clone(),
        Value::Number(_) | Value::Unit => {
            unreachable!("argument {index} was type checked as a solid")
        }
    }
}

fn number(args: &[Value], index: usize) -> f32 {
    match args[index] {
        Value::Number(n) => n,
        Value::Shape(_) | Value::Unit => {
            unreachable!("argument {index} was type checked as a number")
        }
    }
}
