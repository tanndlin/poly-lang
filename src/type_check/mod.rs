mod check_statement;
mod check_types;
mod infer_type;
mod type_check_error;
mod type_scope;

pub use check_types::{
    check_binary, check_types, check_types_expression, check_types_expression_expecting,
    expect_type, narrow_expression,
};
pub use infer_type::unify;
pub use type_check_error::{TypeCheckError, TypeCheckErrorKind};
pub use type_scope::TypeScope;

use core::fmt;
use std::{rc::Rc, str::FromStr};

use crate::{
    ast::{AtomType, EnumDefinition, StructDefinition},
    types::{IntType, Span},
};

#[derive(Debug, Clone, PartialEq)]
pub struct FunctionType {
    pub args: Vec<Type>,
    pub return_type: Type,
}

#[derive(Debug, Clone)]
pub enum Type {
    Int(IntType),
    Char,
    Boolean,
    Function(Box<FunctionType>), // Types of args
    Struct(Rc<StructDefinition>),
    Enum(Rc<EnumDefinition>),
    Pointer(Box<Type>),
    Null,
    Named {
        name: String,
        concrete_generics: Vec<Type>,
        span: Span,
    },
    Generic(String),
    Unit,
    Unknown,
}

impl Type {
    pub fn pointer_to(self) -> Type {
        Type::Pointer(Box::new(self))
    }

    pub fn is_number_type(&self) -> bool {
        matches!(self, Self::Int(_))
    }

    pub fn castable(&self, casted_type: &Self) -> bool {
        match (self, casted_type) {
            _ if self == casted_type => true,
            (Type::Unknown, _)
            | (_, Type::Unknown)
            | (Type::Int(_) | Type::Char | Type::Boolean, Type::Int(_) | Type::Char)
            | (Type::Enum(_), Type::Int(_))
            | (Type::Pointer(_) | Type::Null, Type::Pointer(_)) => true,
            (Type::Pointer(_), Type::Int(int)) | (Type::Int(int), Type::Pointer(_)) => {
                int.size() == 8
            }
            _ => false,
        }
    }
}

impl FromStr for Type {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        if let Some(int) = IntType::from_name(s) {
            return Ok(Type::Int(int));
        }

        match s {
            "bool" => return Ok(Type::Boolean),
            "char" => return Ok(Type::Char),
            _ => {}
        }

        if let Some(inner) = s.strip_prefix('*') {
            Ok(Type::from_str(inner)?.pointer_to())
        } else {
            Err(format!("Unknown type: {s}"))
        }
    }
}

impl PartialEq for Type {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Int(a), Self::Int(b)) => a == b,
            (Self::Char, Self::Char)
            | (Self::Boolean, Self::Boolean)
            | (Self::Unit, Self::Unit)
            | (Self::Null, Self::Null)
            | (Self::Unknown, Self::Unknown) => true,
            (Self::Function(a), Self::Function(b)) => a == b,
            (Self::Struct(a), Self::Struct(b)) => a == b,
            (Self::Enum(a), Self::Enum(b)) => a == b,
            (Self::Pointer(a), Self::Pointer(b)) => a == b,
            (
                Self::Named {
                    name: a,
                    concrete_generics: a_generics,
                    ..
                },
                Self::Named {
                    name: b,
                    concrete_generics: b_generics,
                    ..
                },
            ) => a == b && a_generics == b_generics,
            (Self::Generic(a), Self::Generic(b)) => a == b,
            (
                Self::Named {
                    name,
                    concrete_generics,
                    ..
                },
                Self::Struct(def),
            )
            | (
                Self::Struct(def),
                Self::Named {
                    name,
                    concrete_generics,
                    ..
                },
            ) => *name == def.name && *concrete_generics == def.concrete_generics,
            (
                Self::Named {
                    name,
                    concrete_generics,
                    ..
                },
                Self::Enum(def),
            )
            | (
                Self::Enum(def),
                Self::Named {
                    name,
                    concrete_generics,
                    ..
                },
            ) => *name == def.name && concrete_generics.is_empty(),
            _ => false,
        }
    }
}

impl fmt::Display for Type {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Type::Int(int) => write!(f, "{int}"),
            Type::Char => write!(f, "char"),
            Type::Function(_) => write!(f, "fn"),
            Type::Unit => write!(f, "()"),
            Type::Unknown => write!(f, "Unknown"),
            Type::Pointer(t) => write!(f, "*{t}"),
            Type::Null => write!(f, "null"),
            Type::Boolean => write!(f, "bool"),
            Type::Struct(def) => write_generic_name(f, &def.name, &def.concrete_generics),
            Type::Enum(def) => write!(f, "{}", def.name),
            Type::Named {
                name,
                concrete_generics,
                ..
            } => write_generic_name(f, name, concrete_generics),
            Type::Generic(name) => write!(f, "{name}"),
        }
    }
}

fn write_generic_name(f: &mut fmt::Formatter<'_>, name: &str, args: &[Type]) -> fmt::Result {
    if args.is_empty() {
        return write!(f, "{name}");
    }
    write!(
        f,
        "{name}<{}>",
        args.iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(", ")
    )
}

impl From<&AtomType> for Type {
    fn from(atom_type: &AtomType) -> Self {
        match atom_type {
            AtomType::Number(n) => Type::Int(n.kind()),
            AtomType::String(_) => Type::Char.pointer_to(),
            AtomType::Boolean(_) => Type::Boolean,
            AtomType::Null => Type::Null,
            AtomType::Char(_) => Type::Char,
        }
    }
}
