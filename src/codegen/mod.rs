mod codegen_error;
mod object;
mod scope;

pub use codegen_error::{CodegenError, CodegenErrorKind};
pub use object::Object;

use crate::{
    ast::{AtomType, Expression, ExpressionKind, Program, Statement, StatementOrExpression},
    builtins::Builtin,
    codegen::scope::Scope,
    error::At,
    types::Span,
};

/// What an expression works out to
#[derive(Clone)]
pub enum Value {
    Number(f64),
    Solid(Object),
}

impl Program {
    pub fn compile(&self) -> Result<Object, CodegenError> {
        let mut scope = Scope::default();
        let mut last = None;
        for child in &self.block.children {
            if let Some(object) = child.compile(&mut scope)? {
                last = Some(object);
            }
        }

        last.ok_or_else(|| CodegenErrorKind::DidNotExport.at(Span::default()))
    }
}

impl StatementOrExpression {
    /// Returns the object if this is an export
    fn compile(&self, scope: &mut Scope) -> Result<Option<Object>, CodegenError> {
        match self {
            StatementOrExpression::Statement(statement) => match statement.as_ref() {
                Statement::Export(e) => match e.value.compile(scope)? {
                    Value::Solid(object) => Ok(Some(object)),
                    Value::Number(_) => todo!("error: can only export a solid"),
                },
                Statement::Assignment(_) => todo!(),
                Statement::Declaration(d) => {
                    let value = d.value.compile(scope)?;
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

            StatementOrExpression::Expression(_) => todo!(),
        }
    }
}

impl Expression {
    fn compile(&self, scope: &mut Scope) -> Result<Value, CodegenError> {
        match &self.kind {
            ExpressionKind::Atom(AtomType::Number(n)) => Ok(Value::Number(*n)),
            ExpressionKind::Variable { name } => match scope.lookup(name) {
                Some(value) => Ok(value.clone()),
                None => todo!("function {name} used as a value"),
            },
            ExpressionKind::FunctionCall(name, args) => {
                let args = args
                    .iter()
                    .map(|arg| arg.compile(scope))
                    .collect::<Result<Vec<_>, _>>()?;
                match Builtin::find(name) {
                    Some(builtin) => Ok((builtin.call)(&args)),
                    None => todo!("call {name}"),
                }
            }
            _ => todo!("compile {self}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{codegen::Object, lex::lex, parse::parse, type_check::check_types};

    fn compile(input: &str) -> Object {
        let mut program = parse(lex(input, 0).unwrap()).unwrap();
        check_types(&mut program).unwrap();
        program.compile().unwrap()
    }

    /// The corner of a box opposite the origin
    fn size(object: &Object) -> [f64; 3] {
        let corner = &object.vertices[6];
        [corner.x, corner.y, corner.z]
    }

    #[test]
    #[allow(clippy::float_cmp)]
    fn declarations() {
        for (input, expected) in [
            ("let cube = box(4, 12, 4); export cube;", [4.0, 12.0, 4.0]),
            (
                "let a = 1.5; let b = a; export box(a, b, 2);",
                [1.5, 1.5, 2.0],
            ),
            (
                "let a = 1; let a = 2; export box(a, a, a);",
                [2.0, 2.0, 2.0],
            ),
        ] {
            assert_eq!(size(&compile(input)), expected, "{input}");
        }
    }
}
