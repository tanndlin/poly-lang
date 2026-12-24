mod codegen_error;
mod object;

pub use codegen_error::{CodegenError, CodegenErrorKind};
pub use object::Object;

use crate::{
    ast::{AtomType, Expression, ExpressionKind, Program, Statement, StatementOrExpression},
    builtins::Builtin,
    error::At,
    types::Span,
};

/// What an expression works out to
pub enum Value {
    Number(f64),
    Solid(Object),
}

impl Program {
    pub fn compile(&self) -> Result<Object, CodegenError> {
        let mut last = None;
        for child in &self.block.children {
            if let Some(object) = child.compile()? {
                last = Some(object);
            }
        }

        last.ok_or_else(|| CodegenErrorKind::DidNotExport.at(Span::default()))
    }
}

impl StatementOrExpression {
    /// Returns the object if this is an export
    fn compile(&self) -> Result<Option<Object>, CodegenError> {
        match self {
            StatementOrExpression::Statement(statement) => match statement.as_ref() {
                Statement::Export(e) => match e.value.compile()? {
                    Value::Solid(object) => Ok(Some(object)),
                    Value::Number(_) => todo!("error: can only export a solid"),
                },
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

            StatementOrExpression::Expression(_) => todo!(),
        }
    }
}

impl Expression {
    fn compile(&self) -> Result<Value, CodegenError> {
        match &self.kind {
            #[allow(clippy::cast_precision_loss)]
            ExpressionKind::Atom(AtomType::Number(n)) => Ok(Value::Number(*n as f64)),
            ExpressionKind::FunctionCall(name, args) => {
                let args = args
                    .iter()
                    .map(Expression::compile)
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
