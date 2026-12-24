mod evaluation_error;
mod primitive;
mod scope;

pub use evaluation_error::{EvaluationError, EvaluationErrorKind};
pub use primitive::{Cuboid, Primitive, Sphere};

use crate::{
    ast::{
        AtomType, BinaryOp, Expression, ExpressionKind, Program, Statement, StatementOrExpression,
    },
    builtins::Builtin,
    error::At,
    evaluation::scope::Scope,
    types::Span,
};

/// What an expression works out to
#[derive(Debug, Clone, PartialEq, derive_more::From)]
pub enum Value {
    Number(f32),
    Primitive(Primitive),
}

impl Program {
    pub fn evaluate(&self) -> Result<Value, EvaluationError> {
        let mut scope = Scope::default();
        let mut last = None;
        for child in &self.block.children {
            if let Some(value) = child.evaluate(&mut scope)? {
                last = Some(value);
            }
        }

        last.ok_or_else(|| EvaluationErrorKind::DidNotExport.at(Span::default()))
    }
}

impl StatementOrExpression {
    /// Returns the value if this is an export
    pub fn evaluate(&self, scope: &mut Scope) -> Result<Option<Value>, EvaluationError> {
        match self {
            StatementOrExpression::Statement(statement) => match statement.as_ref() {
                Statement::Export(export) => export.value.evaluate(scope).map(Some),
                Statement::Assignment(_) => todo!(),
                Statement::Declaration(_) => todo!(),
                Statement::ForLoop(_) => todo!(),
                Statement::FunctionDefinition(_) => todo!(),
                Statement::StructDefinition(_) => todo!(),
                Statement::EnumDefinition(_) => todo!(),
                Statement::Return(_) => todo!(),
                Statement::WhileLoop(_) => todo!(),
                Statement::Break(_) => todo!(),
                Statement::Continue(_) => todo!(),
            },
            StatementOrExpression::Expression(expression) => {
                expression.evaluate(scope)?;
                Ok(None)
            }
        }
    }
}

impl Expression {
    pub fn evaluate(&self, scope: &mut Scope) -> Result<Value, EvaluationError> {
        match &self.kind {
            ExpressionKind::FunctionCall(function_name, args) => {
                let args = args
                    .iter()
                    .map(|arg| arg.evaluate(scope))
                    .collect::<Result<Vec<_>, _>>()?;
                match Builtin::find(function_name) {
                    Some(builtin) => Ok((builtin.call)(&args)),
                    None => todo!("call {function_name}"),
                }
            }
            ExpressionKind::Atom(AtomType::Number(n)) => Ok(Value::Number(*n)),
            ExpressionKind::Atom(_) => todo!(),
            ExpressionKind::Variable { .. } => todo!(),
            ExpressionKind::Binary(op, lhs, rhs) => {
                match (op, lhs.evaluate(scope)?, rhs.evaluate(scope)?) {
                    (BinaryOp::Union, Value::Primitive(a), Value::Primitive(b)) => {
                        Ok(Primitive::Union(Box::new(a), Box::new(b)).into())
                    }
                    (BinaryOp::Intersection, Value::Primitive(a), Value::Primitive(b)) => {
                        Ok(Primitive::Intersection(Box::new(a), Box::new(b)).into())
                    }
                    _ => todo!(),
                }
            }
            ExpressionKind::Unary(_, _) => todo!(),
            ExpressionKind::Postfix(_, _) => todo!(),
            ExpressionKind::StructInstantiation { .. } => todo!(),
            ExpressionKind::StructAccess { .. } => todo!(),
            ExpressionKind::EnumVariant { .. } => todo!(),
            ExpressionKind::If(_) => todo!(),
            ExpressionKind::Match(_) => todo!(),
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        evaluation::{Cuboid, Primitive, Sphere, Value},
        lex::lex,
        parse::parse,
        type_check::check_types,
    };

    fn compile(input: &str) -> Value {
        let mut program = parse(lex(input, 0).unwrap()).unwrap();
        check_types(&mut program).unwrap();
        program.evaluate().unwrap()
    }

    #[test]
    fn calls_builtins() {
        let cuboid = Primitive::Cuboid(Cuboid::new(1.0, 2.5, 3.0));
        assert_eq!(
            compile("export sphere(10);"),
            Value::Primitive(Primitive::Sphere(Sphere { radius: 10.0 }))
        );
        assert_eq!(
            compile("export box(1, 2.5, 3);"),
            Value::Primitive(cuboid.clone())
        );
    }

    #[test]
    fn combines_solids() {
        assert_eq!(
            compile("export sphere(10) & box(1, 2, 3);"),
            Value::Primitive(Primitive::Intersection(
                Box::new(Primitive::Sphere(Sphere { radius: 10.0 })),
                Box::new(Primitive::Cuboid(Cuboid::new(1.0, 2.0, 3.0))),
            ))
        );
        assert_eq!(
            compile("export sphere(10) | box(1, 2, 3);"),
            Value::Primitive(Primitive::Union(
                Box::new(Primitive::Sphere(Sphere { radius: 10.0 })),
                Box::new(Primitive::Cuboid(Cuboid::new(1.0, 2.0, 3.0))),
            ))
        );
    }
}
