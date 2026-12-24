mod builtins;
mod check_statement;
mod check_types;
mod infer_type;
mod type_check_error;
mod type_scope;

pub use check_types::{check_binary, check_types, check_types_expression, expect_type};
pub use infer_type::unify;
pub use type_check_error::{TypeCheckError, TypeCheckErrorKind};
pub use type_scope::TypeScope;

use core::fmt;
use std::{rc::Rc, str::FromStr};

use crate::{
    ast::{AtomType, EnumDefinition, StructDefinition},
    types::Span,
};

#[derive(Debug, Clone, PartialEq)]
pub struct FunctionType {
    pub args: Vec<Type>,
    pub return_type: Type,
}

#[derive(Debug, Clone)]
pub enum Type {
    Number,
    Boolean,
    Solid,
    Function(Box<FunctionType>), // Types of args
    Struct(Rc<StructDefinition>),
    Enum(Rc<EnumDefinition>),
    Named { name: String, span: Span },
    Unit,
}

impl FromStr for Type {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "number" => Ok(Type::Number),
            "bool" => Ok(Type::Boolean),
            "solid" => Ok(Type::Solid),
            _ => Err(format!("Unknown type: {s}")),
        }
    }
}

impl PartialEq for Type {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Number, Self::Number)
            | (Self::Boolean, Self::Boolean)
            | (Self::Solid, Self::Solid)
            | (Self::Unit, Self::Unit) => true,
            (Self::Function(a), Self::Function(b)) => a == b,
            (Self::Struct(a), Self::Struct(b)) => a == b,
            (Self::Enum(a), Self::Enum(b)) => a == b,
            (Self::Named { name: a, .. }, Self::Named { name: b, .. }) => a == b,
            (Self::Named { name, .. }, Self::Struct(def))
            | (Self::Struct(def), Self::Named { name, .. }) => *name == def.name,
            (Self::Named { name, .. }, Self::Enum(def))
            | (Self::Enum(def), Self::Named { name, .. }) => *name == def.name,
            _ => false,
        }
    }
}

impl fmt::Display for Type {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Type::Number => write!(f, "number"),
            Type::Function(_) => write!(f, "fn"),
            Type::Unit => write!(f, "()"),
            Type::Boolean => write!(f, "bool"),
            Type::Solid => write!(f, "solid"),
            Type::Struct(def) => write!(f, "{}", def.name),
            Type::Enum(def) => write!(f, "{}", def.name),
            Type::Named { name, .. } => write!(f, "{name}"),
        }
    }
}

impl From<&AtomType> for Type {
    fn from(atom_type: &AtomType) -> Self {
        match atom_type {
            AtomType::Number(_) => Type::Number,
            AtomType::Boolean(_) => Type::Boolean,
        }
    }
}
