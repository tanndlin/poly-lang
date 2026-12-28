mod evaluation_error;
mod primitive;
mod scope;
mod shape;
mod symbol_table;

pub use evaluation_error::{EvaluationError, EvaluationErrorKind};
pub use primitive::{Cuboid, Cylinder, Primitive, Sphere};
pub use shape::Shape;

use std::rc::Rc;

use crate::{
    ast::{
        AssignOp, Assignment, AtomType, BinaryOp, Block, ExportStatement, Expression,
        ExpressionKind, FunctionDefinition, Program, ReturnStatement, Statement,
        StatementOrExpression, UnaryOp,
    },
    builtins::Builtin,
    error::{At, ResultAt},
    evaluation::{scope::Scope, symbol_table::SymbolTable},
    types::Span,
};

/// What an expression works out to
#[derive(Debug, Clone, PartialEq, derive_more::From)]
pub enum Value {
    Number(f32),
    Shape(Shape),
    /// What a function without a return type gives back
    #[from(skip)]
    Unit,
}

/// A shape that the program exported
#[derive(Debug)]
pub struct Object {
    pub name: Option<String>,
    pub shape: Shape,
}

/// What to do after running a statement
enum Flow {
    Next,
    /// Leave the function with this value
    Return(Value),
}

impl Program {
    pub fn evaluate(&self) -> Result<Vec<Object>, EvaluationError> {
        let mut symbols = SymbolTable::default();
        self.block.discover(&mut symbols);

        let mut scope = Scope::new(symbols);
        self.block.evaluate(&mut scope)?;
        if scope.exported.is_empty() {
            return Err(EvaluationErrorKind::DidNotExport.at(Span::default()));
        }
        Ok(scope.exported)
    }
}

impl Block {
    fn evaluate(&self, scope: &mut Scope) -> Result<Flow, EvaluationError> {
        scope.with_block(|scope| {
            for child in &self.children {
                if let Flow::Return(value) = child.evaluate(scope)? {
                    return Ok(Flow::Return(value));
                }
            }
            Ok(Flow::Next)
        })
    }
}

impl StatementOrExpression {
    fn evaluate(&self, scope: &mut Scope) -> Result<Flow, EvaluationError> {
        match self {
            StatementOrExpression::Statement(statement) => statement.evaluate(scope),
            StatementOrExpression::Expression(expression) => {
                expression.evaluate(scope)?;
                Ok(Flow::Next)
            }
        }
    }
}

impl Statement {
    fn evaluate(&self, scope: &mut Scope) -> Result<Flow, EvaluationError> {
        match self {
            Statement::Export(export) => export.evaluate(scope)?,
            Statement::Assignment(assignment) => assignment.evaluate(scope)?,
            Statement::Declaration(d) => {
                let value = d.value.evaluate(scope)?;
                scope.insert(d.ident.clone(), value);
            }
            // Already found by `discover`
            Statement::FunctionDefinition(_) => {}
            Statement::Return(statement) => return statement.evaluate(scope).map(Flow::Return),
            Statement::ForLoop(_) => todo!(),
            Statement::StructDefinition(_) => todo!(),
            Statement::EnumDefinition(_) => todo!(),
            Statement::WhileLoop(_) => todo!(),
            Statement::Break(_) => todo!(),
            Statement::Continue(_) => todo!(),
        }
        Ok(Flow::Next)
    }
}

impl ExportStatement {
    fn evaluate(&self, scope: &mut Scope) -> Result<(), EvaluationError> {
        let Value::Shape(shape) = self.value.evaluate(scope)? else {
            unreachable!("type checker only allows exporting solids");
        };

        // Names end up in file names, which ignore case on some systems
        let key = |name: &Option<String>| name.as_ref().map(|name| name.to_lowercase());
        let is_duplicate = scope
            .exported
            .iter()
            .any(|object| key(&object.name) == key(&self.name));
        if is_duplicate {
            return Err(EvaluationErrorKind::DuplicateExport(self.name.clone()).at(self.span));
        }

        scope.exported.push(Object {
            name: self.name.clone(),
            shape,
        });
        Ok(())
    }
}

impl ReturnStatement {
    fn evaluate(&self, scope: &mut Scope) -> Result<Value, EvaluationError> {
        if !scope.in_function() {
            return Err(EvaluationErrorKind::OutsideFunction.at(self.span));
        }
        match &self.expr {
            Some(expr) => expr.evaluate(scope),
            None => Ok(Value::Unit),
        }
    }
}

impl FunctionDefinition {
    fn call(
        &self,
        args: Vec<Value>,
        span: Span,
        scope: &mut Scope,
    ) -> Result<Value, EvaluationError> {
        let names = self.signature.args.iter().map(|arg| arg.name.clone());
        let flow = scope
            .with_function(names.zip(args).collect(), |scope| self.body.evaluate(scope))
            .at(span)??;
        Ok(match flow {
            Flow::Return(value) => value,
            Flow::Next => Value::Unit,
        })
    }
}

fn undeclared_variable(name: &str, scope: &Scope) -> EvaluationErrorKind {
    let is_function = scope.symbols.functions.contains_key(name) || Builtin::find(name).is_some();
    if scope.in_function() && !is_function {
        EvaluationErrorKind::NotInFunction(name.to_string())
    } else {
        EvaluationErrorKind::NotAVariable(name.to_string())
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

        match scope.lookup_mut(name) {
            Some(variable) => *variable = value,
            None => return Err(undeclared_variable(name, scope).at(self.lhs.span)),
        }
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
                // The program's own functions come first, so that they can replace builtins
                if let Some(def) = scope.symbols.functions.get(function_name) {
                    return Rc::clone(def).call(args, self.span, scope);
                }
                let builtin = Builtin::find(function_name)
                    .expect("type checker only allows calling functions that exist");
                Ok((builtin.call)(&args))
            }
            ExpressionKind::Atom(AtomType::Number(n)) => Ok(Value::Number(*n)),
            ExpressionKind::Atom(_) => todo!(),
            ExpressionKind::Variable { name } => scope
                .lookup(name)
                .cloned()
                .ok_or_else(|| undeclared_variable(name, scope).at(self.span)),
            ExpressionKind::Binary(op, lhs, rhs) => {
                let lhs = lhs.evaluate(scope)?;
                let rhs = rhs.evaluate(scope)?;
                Ok(evaluate_binary(*op, lhs, rhs))
            }
            ExpressionKind::Unary(UnaryOp::Negate, inner) => match inner.evaluate(scope)? {
                Value::Number(n) => Ok(Value::Number(-n)),
                Value::Shape(_) | Value::Unit => {
                    unreachable!("type checker only allows negating numbers")
                }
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
        evaluation::{
            Cuboid, Cylinder, EvaluationError, EvaluationErrorKind, Object, Primitive, Shape,
            Sphere, Value,
        },
        generation::Vertex,
        lex::lex,
        parse::parse,
        type_check::check_types,
    };

    fn evaluate(input: &str) -> Result<Vec<Object>, EvaluationError> {
        let mut program = parse(lex(input, 0).unwrap()).unwrap();
        check_types(&mut program).unwrap();
        program.evaluate()
    }

    fn compile(input: &str) -> Value {
        let [object] = <[Object; 1]>::try_from(evaluate(input).unwrap()).unwrap();
        Value::Shape(object.shape)
    }

    #[test]
    fn exports_many_objects() {
        let objects =
            evaluate("export sphere(1); export a = sphere(2); export b = sphere(3);").unwrap();
        let objects: Vec<_> = objects
            .into_iter()
            .map(|Object { name, shape }| (name, Value::Shape(shape)))
            .collect();
        assert_eq!(
            objects,
            [
                (None, sphere(1.0)),
                (Some("a".to_string()), sphere(2.0)),
                (Some("b".to_string()), sphere(3.0)),
            ]
        );
    }

    #[test]
    fn error_for_duplicate_exports() {
        for (input, expected) in [
            ("export sphere(1); export sphere(2);", None),
            ("export a = sphere(1); export a = sphere(2);", Some("a")),
            ("export a = sphere(1); export A = sphere(2);", Some("A")),
            ("def f() { export a = sphere(1); } f(); f();", Some("a")),
        ] {
            let err = evaluate(input).unwrap_err();
            assert!(
                matches!(err.kind, EvaluationErrorKind::DuplicateExport(ref name) if name.as_deref() == expected),
                "{input}: {err}"
            );
        }
    }

    #[test]
    fn error_for_no_exports() {
        let err = evaluate("let a = 1;").unwrap_err();
        assert!(
            matches!(err.kind, EvaluationErrorKind::DidNotExport),
            "{err}"
        );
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
        assert_eq!(
            compile("export cylinder(3, 6);"),
            Value::Shape(
                Primitive::Cylinder(Cylinder {
                    radius: 3.0,
                    length: 6.0
                })
                .into()
            )
        );
    }

    #[test]
    fn rotates_solids() {
        assert_eq!(
            compile("export box(1, 2, 3) => rotate(90, 0, -45);"),
            Value::Shape(Shape::Rotation {
                shape: Box::new(Primitive::Cuboid(Cuboid::new(1.0, 2.0, 3.0)).into()),
                degrees: Vertex {
                    x: 90.0,
                    y: 0.0,
                    z: -45.0,
                },
            })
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

    #[test]
    fn calls_functions() {
        for (input, expected) in [
            ("def f(r: number): solid { sphere(r) } export f(3);", 3.0),
            (
                "def f(r: number): solid { return sphere(r); } export f(3);",
                3.0,
            ),
            ("def f(): number { 4 } export sphere(f() + 1);", 5.0),
            (
                "def sub(a: number, b: number): number { a - b } export sphere(sub(5, 2));",
                3.0,
            ),
            ("def f(s: solid): solid { s } export sphere(2) => f();", 2.0),
        ] {
            assert_eq!(compile(input), sphere(expected), "{input}");
        }
    }

    #[test]
    fn functions_can_be_called_before_definition() {
        assert_eq!(
            compile(
                "export f(1); def f(r: number): solid { g(r + 1) } def g(r: number): solid { sphere(r) }"
            ),
            sphere(2.0)
        );
    }

    #[test]
    fn return_skips_rest_of_function() {
        assert_eq!(
            compile("def f(): number { return 1; return 2; } export sphere(f());"),
            sphere(1.0)
        );
    }

    #[test]
    fn functions_can_replace_builtins() {
        assert_eq!(
            compile("def box(n: number): solid { sphere(n) } export box(2);"),
            sphere(2.0)
        );
    }

    #[test]
    fn functions_have_their_own_variables() {
        assert_eq!(
            compile(
                "def f(r: number): number { let x = 9; r = r + x; r } let r = 1; let x = 2; f(r); export sphere(r + x);"
            ),
            sphere(3.0)
        );
    }

    #[test]
    fn functions_cannot_use_outside_variables() {
        for input in [
            "let r = 1; def f(): solid { sphere(r) } export f();",
            "let r = 1; def f() { r = 2; } f(); export sphere(r);",
        ] {
            let err = evaluate(input).unwrap_err();
            assert!(
                matches!(err.kind, EvaluationErrorKind::NotInFunction(ref name) if name == "r"),
                "{input}: {err}"
            );
        }
    }

    #[test]
    fn error_for_endless_recursion() {
        let err =
            evaluate("def f(n: number): number { f(n + 1) } export sphere(f(0));").unwrap_err();
        assert!(
            matches!(err.kind, EvaluationErrorKind::TooManyCalls),
            "{err}"
        );
    }

    #[test]
    fn error_for_return_outside_function() {
        let err = evaluate("return 1;").unwrap_err();
        assert!(
            matches!(err.kind, EvaluationErrorKind::OutsideFunction),
            "{err}"
        );
    }
}
