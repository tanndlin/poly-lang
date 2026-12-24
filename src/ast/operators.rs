use std::fmt;

use crate::ast::OperatorType;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinaryOp {
    Add,
    Subtract,
    Multiply,
    Divide,
    Modulo,
    LessThan,
    LessOrEqual,
    GreaterThan,
    GreaterOrEqual,
    Equal,
    NotEqual,
    Or,
    And,
    /// Joins two solids into one
    Union,
    /// Keeps only the part that two solids share
    Intersection,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnaryOp {
    Negate,
    Not,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AssignOp {
    Assign,
    /// `+=` and friends, holding the arithmetic they apply
    Compound(BinaryOp),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PostfixOp {
    Increment,
    Decrement,
}

impl BinaryOp {
    pub fn from_token(op: &OperatorType) -> Option<BinaryOp> {
        Some(match op {
            OperatorType::Add => BinaryOp::Add,
            OperatorType::Subtract => BinaryOp::Subtract,
            OperatorType::Multiply => BinaryOp::Multiply,
            OperatorType::Divide => BinaryOp::Divide,
            OperatorType::Modulo => BinaryOp::Modulo,
            OperatorType::LessThan => BinaryOp::LessThan,
            OperatorType::LessOrEqual => BinaryOp::LessOrEqual,
            OperatorType::GreaterThan => BinaryOp::GreaterThan,
            OperatorType::GreaterOrEqual => BinaryOp::GreaterOrEqual,
            OperatorType::Equal => BinaryOp::Equal,
            OperatorType::NotEqual => BinaryOp::NotEqual,
            OperatorType::Or => BinaryOp::Or,
            OperatorType::And => BinaryOp::And,
            OperatorType::Union => BinaryOp::Union,
            OperatorType::Intersection => BinaryOp::Intersection,
            _ => return None,
        })
    }

    pub fn binding_power(self) -> (u8, u8) {
        match self {
            // Looser than a pipe, so that `a | b => move(1, 0, 0)` only moves `b`
            BinaryOp::Union => (1, 2),
            BinaryOp::Intersection => (3, 4),
            // 5 is `PIPE_BINDING_POWER`
            BinaryOp::And | BinaryOp::Or => (6, 7),
            BinaryOp::Equal | BinaryOp::NotEqual => (8, 9),
            BinaryOp::LessThan
            | BinaryOp::LessOrEqual
            | BinaryOp::GreaterThan
            | BinaryOp::GreaterOrEqual => (10, 11),
            BinaryOp::Add | BinaryOp::Subtract => (12, 13),
            BinaryOp::Multiply | BinaryOp::Divide | BinaryOp::Modulo => (14, 15),
        }
    }

    pub fn returns_boolean(self) -> bool {
        matches!(
            self,
            BinaryOp::LessThan
                | BinaryOp::LessOrEqual
                | BinaryOp::GreaterThan
                | BinaryOp::GreaterOrEqual
                | BinaryOp::Equal
                | BinaryOp::NotEqual
                | BinaryOp::Or
                | BinaryOp::And
        )
    }

    fn symbol(self) -> &'static str {
        match self {
            BinaryOp::Add => "+",
            BinaryOp::Subtract => "-",
            BinaryOp::Multiply => "*",
            BinaryOp::Divide => "/",
            BinaryOp::Modulo => "%",
            BinaryOp::LessThan => "<",
            BinaryOp::LessOrEqual => "<=",
            BinaryOp::GreaterThan => ">",
            BinaryOp::GreaterOrEqual => ">=",
            BinaryOp::Equal => "==",
            BinaryOp::NotEqual => "!=",
            BinaryOp::Or => "||",
            BinaryOp::And => "&&",
            BinaryOp::Union => "|",
            BinaryOp::Intersection => "&",
        }
    }
}

impl TryFrom<OperatorType> for UnaryOp {
    type Error = OperatorType;

    fn try_from(op: OperatorType) -> Result<Self, Self::Error> {
        Ok(match op {
            OperatorType::Subtract => UnaryOp::Negate,
            OperatorType::Not => UnaryOp::Not,
            other => return Err(other),
        })
    }
}

impl UnaryOp {
    pub const BINDING_POWER: u8 = 16;

    fn symbol(self) -> &'static str {
        match self {
            UnaryOp::Negate => "-",
            UnaryOp::Not => "!",
        }
    }
}

impl PostfixOp {
    pub fn from_token(op: &OperatorType) -> Option<PostfixOp> {
        Some(match op {
            OperatorType::Increment => PostfixOp::Increment,
            OperatorType::Decrement => PostfixOp::Decrement,
            _ => return None,
        })
    }

    pub const BINDING_POWER: u8 = 16;

    fn symbol(self) -> &'static str {
        match self {
            PostfixOp::Increment => "++",
            PostfixOp::Decrement => "--",
        }
    }
}

impl OperatorType {
    pub fn as_assign(&self) -> Option<AssignOp> {
        Some(match self {
            OperatorType::Assign => AssignOp::Assign,
            OperatorType::AddAssign => AssignOp::Compound(BinaryOp::Add),
            OperatorType::SubAssign => AssignOp::Compound(BinaryOp::Subtract),
            OperatorType::MulAssign => AssignOp::Compound(BinaryOp::Multiply),
            OperatorType::DivAssign => AssignOp::Compound(BinaryOp::Divide),
            OperatorType::ModAssign => AssignOp::Compound(BinaryOp::Modulo),
            _ => return None,
        })
    }
}

impl fmt::Display for BinaryOp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.symbol())
    }
}

impl fmt::Display for UnaryOp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.symbol())
    }
}

impl fmt::Display for PostfixOp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.symbol())
    }
}
