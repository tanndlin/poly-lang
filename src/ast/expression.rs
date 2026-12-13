use std::fmt;

use crate::{
    ast::{AtomType, BinaryOp, IfStatement, MatchStatement, PostfixOp, UnaryOp},
    type_check::Type,
    types::{NumberType, Span},
};

#[derive(Debug, Clone)]
pub struct Expression {
    pub kind: ExpressionKind,
    pub span: Span,
    etype: Option<Box<Type>>,
}

impl Expression {
    pub fn new(kind: ExpressionKind, span: Span) -> Self {
        Self {
            kind,
            span,
            etype: None,
        }
    }

    pub fn is_place(&self) -> bool {
        matches!(
            self.kind,
            ExpressionKind::Variable { .. }
                | ExpressionKind::Index(_, _)
                | ExpressionKind::StructAccess { .. }
                | ExpressionKind::Unary(UnaryOp::Deref, _)
        )
    }

    pub fn etype(&self) -> &Type {
        self.etype.as_deref().expect("expression has no type")
    }

    pub fn set_etype(&mut self, t: Type) {
        self.etype = Some(Box::new(t));
    }

    pub fn try_etype(&self) -> Option<&Type> {
        self.etype.as_deref()
    }
}

impl fmt::Display for Expression {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.kind)
    }
}

#[derive(Debug, Clone)]
pub enum ExpressionKind {
    Atom(AtomType),
    Variable {
        name: String,
        binding: Option<usize>,
    },
    Binary(BinaryOp, Box<Expression>, Box<Expression>),
    Unary(UnaryOp, Box<Expression>),
    Postfix(PostfixOp, Box<Expression>),
    FunctionCall(String, Vec<Expression>),
    Index(Box<Expression>, Box<Expression>),
    Cast(Box<Expression>, Type),
    SizeOf(Type),
    StructInstantiation {
        struct_type_name: String,
        concrete_generics: Vec<Type>,
        fields: Vec<(String, Expression)>,
    },
    StructAccess {
        base: Box<Expression>,
        field_name: String,
    },
    EnumVariant {
        enum_name: String,
        variant_name: String,
    },
    If(Box<IfStatement>),
    Match(Box<MatchStatement>),
}

impl ExpressionKind {
    pub fn binary(op: BinaryOp, lhs: Expression, rhs: Expression) -> Self {
        Self::Binary(op, Box::new(lhs), Box::new(rhs))
    }

    pub fn unary(op: UnaryOp, operand: Expression) -> Self {
        Self::Unary(op, Box::new(operand))
    }

    pub fn postfix(op: PostfixOp, operand: Expression) -> Self {
        Self::Postfix(op, Box::new(operand))
    }

    pub fn index(base: Expression, index: Expression) -> Self {
        Self::Index(Box::new(base), Box::new(index))
    }

    pub fn cast(expr: Expression, target: Type) -> Self {
        Self::Cast(Box::new(expr), target)
    }

    pub fn struct_access(base: Expression, field_name: String) -> Self {
        Self::StructAccess {
            base: Box::new(base),
            field_name,
        }
    }
}

impl fmt::Display for ExpressionKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ExpressionKind::Atom(i) => write!(f, "{i}"),
            ExpressionKind::Variable { name, .. } => write!(f, "{name}"),
            ExpressionKind::Binary(op, left, right) => write!(f, "({op} {left} {right})"),
            ExpressionKind::Unary(op, child) => write!(f, "({op} {child})"),
            ExpressionKind::Postfix(op, identifier) => write!(f, "({op} {identifier})"),
            ExpressionKind::FunctionCall(name, expressions) => write!(
                f,
                "{}({})",
                name,
                expressions
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<String>>()
                    .join(", ")
            ),
            ExpressionKind::Index(lhs, index) => write!(f, "({lhs}[{index}])"),
            ExpressionKind::Cast(expression, cast_type) => {
                write!(f, "({expression} as {cast_type})")
            }
            ExpressionKind::SizeOf(t) => write!(f, "sizeof({t})"),
            ExpressionKind::StructInstantiation {
                struct_type_name,
                concrete_generics,
                fields,
            } => {
                let generics = if concrete_generics.is_empty() {
                    String::new()
                } else {
                    format!(
                        "<{}>",
                        concrete_generics
                            .iter()
                            .map(ToString::to_string)
                            .collect::<Vec<_>>()
                            .join(", ")
                    )
                };
                write!(
                    f,
                    "{struct_type_name}{generics} {{ {} }}",
                    fields
                        .iter()
                        .map(|(field_name, field_expr)| format!("{field_name}: {field_expr}"))
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            }
            ExpressionKind::StructAccess { base, field_name } => {
                write!(f, "{base}.{field_name}")
            }
            ExpressionKind::EnumVariant {
                enum_name,
                variant_name,
            } => write!(f, "{enum_name}::{variant_name}"),
            ExpressionKind::If(if_expression) => write!(f, "{if_expression}"),
            ExpressionKind::Match(match_expression) => write!(f, "{match_expression}"),
        }
    }
}

impl From<(u64, Span)> for Expression {
    fn from((n, span): (u64, Span)) -> Self {
        let atom = AtomType::Number(NumberType::Coercible(n));
        let etype = Type::from(&atom);
        Self {
            kind: ExpressionKind::Atom(atom),
            span,
            etype: Some(Box::new(etype)),
        }
    }
}
