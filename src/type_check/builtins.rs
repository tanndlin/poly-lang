use std::collections::HashMap;

use crate::type_check::{FunctionType, Type};

/// Functions every program can call without declaring them
pub fn builtins() -> HashMap<String, Type> {
    HashMap::from([function(
        "box",
        vec![Type::Number, Type::Number, Type::Number],
        Type::Solid,
    )])
}

fn function(name: &str, args: Vec<Type>, return_type: Type) -> (String, Type) {
    (
        name.to_string(),
        Type::Function(Box::new(FunctionType { args, return_type })),
    )
}
