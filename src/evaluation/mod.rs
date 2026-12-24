mod evaluation_error;
mod primitive;
mod scope;
mod shape;

pub use evaluation_error::{EvaluationError, EvaluationErrorKind};
pub use primitive::{Cuboid, Primitive, Sphere};
pub use shape::Shape;

use crate::{
    ast::{
        AssignOp, Assignment, AtomType, BinaryOp, Expression, ExpressionKind, Program, Statement,
        StatementOrExpression, UnaryOp,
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
    Shape(Shape),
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
                Statement::Assignment(assignment) => assignment.evaluate(scope).map(|()| None),
                Statement::Declaration(d) => {
                    let value = d.value.evaluate(scope)?;
                    scope.insert(d.ident.clone(), value);
                    Ok(None)
                }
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

impl Assignment {
    pub fn evaluate(&self, scope: &mut Scope) -> Result<(), EvaluationError> {
        let ExpressionKind::Variable { name } = &self.lhs.kind else {
            todo!("assign to a struct field");
        };

        let value = match self.op {
            AssignOp::Assign => self.expression.evaluate(scope)?,
            AssignOp::Compound(op) => {
                let current = self.lhs.evaluate(scope)?;
                evaluate_binary(op, current, self.expression.evaluate(scope)?)
            }
        };

        let variable = scope
            .lookup_mut(name)
            .ok_or_else(|| EvaluationErrorKind::NotAVariable(name.clone()).at(self.lhs.span))?;
        *variable = value;
        Ok(())
    }
}

fn evaluate_binary(op: BinaryOp, lhs: Value, rhs: Value) -> Value {
    match (lhs, rhs) {
        (Value::Number(a), Value::Number(b)) => match op {
            BinaryOp::Add => a + b,
            BinaryOp::Subtract => a - b,
            BinaryOp::Multiply => a * b,
            BinaryOp::Divide => a / b,
            BinaryOp::Modulo => a % b,
            _ => todo!("{op} on numbers"),
        }
        .into(),
        (Value::Shape(a), Value::Shape(b)) => match op {
            BinaryOp::Union => Shape::Union(Box::new(a), Box::new(b)),
            BinaryOp::Intersection => Shape::Intersection(Box::new(a), Box::new(b)),
            BinaryOp::Subtract => Shape::Difference(Box::new(a), Box::new(b)),
            _ => unreachable!("{op} on solids was rejected by the type checker"),
        }
        .into(),
        _ => unreachable!("mixed operands were rejected by the type checker"),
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
            ExpressionKind::Variable { name } => scope
                .lookup(name)
                .cloned()
                .ok_or_else(|| EvaluationErrorKind::NotAVariable(name.clone()).at(self.span)),
            ExpressionKind::Binary(op, lhs, rhs) => {
                let lhs = lhs.evaluate(scope)?;
                let rhs = rhs.evaluate(scope)?;
                Ok(evaluate_binary(*op, lhs, rhs))
            }
            ExpressionKind::Unary(UnaryOp::Negate, inner) => match inner.evaluate(scope)? {
                Value::Number(n) => Ok(Value::Number(-n)),
                Value::Shape(_) => unreachable!("type checker only allows negating numbers"),
            },
            ExpressionKind::Unary(UnaryOp::Not, _) => todo!(),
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
        evaluation::{Cuboid, Primitive, Shape, Sphere, Value},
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
        let cuboid: Shape = Primitive::Cuboid(Cuboid::new(1.0, 2.5, 3.0)).into();
        assert_eq!(
            compile("export sphere(10);"),
            Value::Shape(Primitive::Sphere(Sphere { radius: 10.0 }).into())
        );
        assert_eq!(
            compile("export box(1, 2.5, 3);"),
            Value::Shape(cuboid.clone())
        );
    }

    #[test]
    fn combines_solids() {
        assert_eq!(
            compile("export sphere(10) - box(1, 2, 3);"),
            Value::Shape(Shape::Difference(
                Box::new(Primitive::Sphere(Sphere { radius: 10.0 }).into()),
                Box::new(Primitive::Cuboid(Cuboid::new(1.0, 2.0, 3.0)).into()),
            ))
        );
        assert_eq!(
            compile("export sphere(10) & box(1, 2, 3);"),
            Value::Shape(Shape::Intersection(
                Box::new(Primitive::Sphere(Sphere { radius: 10.0 }).into()),
                Box::new(Primitive::Cuboid(Cuboid::new(1.0, 2.0, 3.0)).into()),
            ))
        );
        assert_eq!(
            compile("export sphere(10) | box(1, 2, 3);"),
            Value::Shape(Shape::Union(
                Box::new(Primitive::Sphere(Sphere { radius: 10.0 }).into()),
                Box::new(Primitive::Cuboid(Cuboid::new(1.0, 2.0, 3.0)).into()),
            ))
        );
    }

    fn sphere(radius: f32) -> Value {
        Value::Shape(Primitive::Sphere(Sphere { radius }).into())
    }

    #[test]
    fn declares_variables() {
        assert_eq!(compile("let s = sphere(10); export s;"), sphere(10.0));
        assert_eq!(
            compile("let r: number = 2; let d = r * 3 + 1; export sphere(d);"),
            sphere(7.0)
        );
        assert_eq!(
            compile("let b = box(1, 2, 3); let s = sphere(4); export b | s;"),
            compile("export box(1, 2, 3) | sphere(4);")
        );
    }

    #[test]
    fn redeclaring_can_use_old_value() {
        assert_eq!(
            compile("let r = 1; let r = r + 1; export sphere(r);"),
            sphere(2.0)
        );
    }

    #[test]
    fn assigns_variables() {
        assert_eq!(
            compile("let r = 1; r = r + 4; export sphere(r);"),
            sphere(5.0)
        );
        // Values are copied, so `s` keeps the old radius
        assert_eq!(
            compile("let r = 1; let s = sphere(r); r = 2; export s;"),
            sphere(1.0)
        );
        assert_eq!(
            compile("let s = sphere(1); s = s | sphere(2); export s;"),
            compile("export sphere(1) | sphere(2);")
        );
    }

    #[test]
    fn compound_assigns() {
        for (op, expected) in [("+", 9.0), ("-", 5.0), ("*", 14.0), ("/", 3.5), ("%", 1.0)] {
            assert_eq!(
                compile(&format!("let r = 7; r {op}= 2; export sphere(r);")),
                sphere(expected),
                "{op}="
            );
        }
    }

    #[test]
    fn negates_numbers() {
        for (input, expected) in [
            ("-5", -5.0),
            ("-(-5)", 5.0),
            ("2 - -3", 5.0),
            ("-2 * 3 + 1", -5.0),
        ] {
            assert_eq!(
                compile(&format!("let r = {input}; export sphere(r);")),
                sphere(expected),
                "{input}"
            );
        }
    }

    #[test]
    fn moves_by_negative_amount() {
        let Value::Shape(shape) = compile("export box(1, 2, 3) => move(-5, 0, 1);") else {
            panic!("expected a shape");
        };
        assert_eq!(
            shape.get_bounds().to_string(),
            "(-5.5, -1, -0.5) to (-4.5, 1, 2.5)"
        );
    }
}
