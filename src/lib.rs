#![allow(clippy::missing_errors_doc)]

use std::{fs, path::Path};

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
#[cfg(feature = "preview")]
pub mod preview;
pub mod source_map;
mod type_check;
mod types;

use crate::{
    codegen::{SDFProgram, generate},
    diagnostic::Style,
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

/// The stack that threads need to compile or trace a shape. Enough for `MAX_CALL_DEPTH` calls, even
/// when each one is deeply nested
pub const STACK_SIZE: usize = 64 * 1024 * 1024;

/// Compiles the program at `path`. Adds the files it's made of to `sources`, even if it fails. The
/// errors are ready to be printed
pub fn compile_file(
    path: &Path,
    sources: &mut SourceMap,
    style: &Style,
) -> Result<Vec<CompiledObject>, String> {
    let text = fs::read_to_string(path)
        .map_err(|e| style.message(format!("could not read {}: {e}", path.display())))?;
    let file = sources.add(path.to_path_buf(), text);
    compile(file, sources).map_err(|e| style.render(&e, sources))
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
