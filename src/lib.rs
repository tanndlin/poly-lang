#![allow(clippy::missing_errors_doc)]

use clap::ValueEnum;

mod ast;
mod builtins;
mod codegen;
pub mod diagnostic;
pub mod error;
mod evaluation;
pub mod generation;
mod lex;
mod parse;
mod preprocess;
pub mod source_map;
mod type_check;
mod types;

use crate::{
    codegen::{SDFProgram, generate},
    error::CompilerError,
    evaluation::Value,
    lex::lex,
    parse::parse,
    preprocess::resolve_imports,
    source_map::SourceMap,
    type_check::check_types,
};

#[allow(clippy::upper_case_acronyms)]
#[derive(Clone, ValueEnum)]
pub enum Emit {
    Tokens,
    AST,
}

pub fn compile(file: u32, sources: &mut SourceMap) -> Result<SDFProgram, CompilerError> {
    let tokens = lex(&sources.get(file).text, file)?;
    let mut ast = parse(tokens)?;
    resolve_imports(&mut ast, file, sources)?;
    check_types(&mut ast)?;

    let shape = ast.evaluate()?;
    let Value::Primitive(p) = shape else {
        unreachable!("Type check SHOULD guarantee a shape is exported");
    };

    Ok(generate(&p)?)
}
