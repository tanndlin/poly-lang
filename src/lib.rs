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
    evaluation::Object,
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

/// An object that the program exported
pub struct CompiledObject {
    pub name: Option<String>,
    pub sdf: SDFProgram,
}

pub fn compile(file: u32, sources: &mut SourceMap) -> Result<Vec<CompiledObject>, CompilerError> {
    let tokens = lex(&sources.get(file).text, file)?;
    let mut ast = parse(tokens)?;
    resolve_imports(&mut ast, file, sources)?;
    check_types(&mut ast)?;

    ast.evaluate()?
        .into_iter()
        .map(|Object { name, shape }| {
            let sdf = generate(&shape)?;
            Ok(CompiledObject { name, sdf })
        })
        .collect()
}
