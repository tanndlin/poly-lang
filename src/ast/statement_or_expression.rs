use crate::ast::{Expression, ExpressionKind, Statement};

#[derive(Debug, Clone, derive_more::Display)]
pub enum StatementOrExpression {
    Statement(Box<Statement>),
    Expression(Expression),
}

impl StatementOrExpression {
    pub fn requires_semicolon(&self) -> bool {
        match self {
            StatementOrExpression::Statement(statement) => statement.requires_semicolon(),
            StatementOrExpression::Expression(expression) => {
                !matches!(expression.kind, ExpressionKind::If(_))
            }
        }
    }
}

impl From<Statement> for StatementOrExpression {
    fn from(stmt: Statement) -> Self {
        StatementOrExpression::Statement(Box::new(stmt))
    }
}

impl From<Expression> for StatementOrExpression {
    fn from(expr: Expression) -> Self {
        StatementOrExpression::Expression(expr)
    }
}
