use std::{fmt, rc::Rc};

use crate::{
    ast::{EnumDefinition, StructDefinition},
    error::{At, Spanned},
    type_check::Type,
    types::IntType,
};

#[derive(Debug)]
pub enum TypeCheckErrorKind {
    TypeMismatch {
        expected: Box<Type>,
        got: Box<Type>,
    },
    NotCallableIdentifer(String),
    IdentifierNotFound(String),
    Uncastable {
        lhs_type: Box<Type>,
        casted_type: Box<Type>,
    },
    IncorrectNumberOfArgs {
        expected: usize,
        given: usize,
    },
    IncorrectNumberOfGenerics {
        name: String,
        expected: usize,
        given: usize,
    },
    NotAStruct(String),
    NotAnEnum(String),
    NoSuchField {
        struct_type: Rc<StructDefinition>,
        field_name: String,
    },
    MissingField {
        struct_type: Rc<StructDefinition>,
        field_name: String,
    },
    NoSuchVariant {
        enum_type: Rc<EnumDefinition>,
        variant_name: String,
    },
    NonExhaustiveMatch {
        enum_type: Rc<EnumDefinition>,
        missing: Vec<String>,
    },
    DuplicateIdentifiers(String),
    UnknownType(String),
    CannotInferGeneric(String),
    RecursiveStruct(String),
    NotDerefable(Type),
    NotIndexable(Type),
    SignedIntoUnsigned(Type),
    BranchTypeMismatch {
        expected: Box<Type>,
        got: Box<Type>,
    },
}

impl TypeCheckErrorKind {
    pub fn mismatch(expected: Type, got: Type) -> Self {
        Self::signed_into_unsigned(&expected, &got).unwrap_or_else(|| Self::TypeMismatch {
            expected: Box::new(expected),
            got: Box::new(got),
        })
    }

    pub fn signed_into_unsigned(to: &Type, from: &Type) -> Option<Self> {
        match (to, from) {
            (Type::Int(to_int), Type::Int(IntType::CoercibleNegative))
                if !to_int.is_signed() && !to_int.is_coercible() =>
            {
                Some(Self::SignedIntoUnsigned(to.clone()))
            }
            _ => None,
        }
    }
}

impl At for TypeCheckErrorKind {}

pub type TypeCheckError = Spanned<TypeCheckErrorKind>;

impl fmt::Display for TypeCheckErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TypeMismatch { expected, got } => {
                write!(f, "Type mismatch: expected ({expected}), got ({got})")
            }
            Self::NotCallableIdentifer(ident) => {
                write!(f, "Identifier: ({ident}) is not callable")
            }
            Self::IdentifierNotFound(ident) => {
                write!(f, "Identifer: ({ident}) not found")
            }
            Self::Uncastable {
                lhs_type,
                casted_type,
            } => {
                write!(f, "Cannot cast type: ({lhs_type}) as ({casted_type})")
            }
            Self::IncorrectNumberOfArgs { expected, given } => {
                write!(
                    f,
                    "Incorrect number of args passed to function. Expected: ({expected}), got: ({given})"
                )
            }
            Self::IncorrectNumberOfGenerics {
                name,
                expected,
                given,
            } => write!(
                f,
                "Incorrect number of generics passed to ({name}). Expected: ({expected}), got: ({given})"
            ),
            Self::NotAStruct(given_type) => write!(f, "Type: ({given_type}) is not a struct"),
            Self::NotAnEnum(given_type) => write!(f, "Type: ({given_type}) is not an enum"),
            Self::NoSuchField {
                struct_type,
                field_name,
            } => write!(
                f,
                "Struct: ({struct_type}) does not contain a field called ({field_name})"
            ),
            Self::MissingField {
                struct_type,
                field_name,
            } => write!(f, "Struct: ({struct_type}) is missing field ({field_name})"),
            Self::NoSuchVariant {
                enum_type,
                variant_name,
            } => write!(
                f,
                "Enum: ({enum_type}) does not contain a variant called ({variant_name})"
            ),
            Self::NonExhaustiveMatch { enum_type, missing } => write!(
                f,
                "Match on enum: ({enum_type}) is missing variants ({})",
                missing.join(", ")
            ),
            Self::DuplicateIdentifiers(ident) => write!(f, "Identifier ({ident}) already exists"),
            Self::UnknownType(name) => write!(f, "Unknown type ({name})"),
            Self::CannotInferGeneric(name) => write!(f, "Cannot infer generic type {name}"),
            Self::RecursiveStruct(name) => write!(
                f,
                "Recursive struct ({name}) has infinite size; use (*{name}) instead"
            ),
            Self::NotDerefable(t) => write!(f, "Type: ({t}) cannot be dereferenced"),
            Self::NotIndexable(t) => write!(f, "Type: ({t}) cannot be indexed"),
            Self::SignedIntoUnsigned(t) => {
                write!(f, "Cannot coerce signed int into unsigned int ({t})")
            }
            Self::BranchTypeMismatch { expected, got } => write!(
                f,
                "Branches have mismatched types: expected ({expected}), got ({got})"
            ),
        }
    }
}
