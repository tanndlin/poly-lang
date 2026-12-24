use clap::Parser;
use std::{
    fs,
    io::{IsTerminal, stderr},
    path::Path,
    thread,
};

use poly_lang::{Emit, compile, diagnostic::Style, source_map::SourceMap};

#[derive(Parser)]
struct CliArgs {
    file: String,
    #[arg(short, long, ignore_case = true)]
    emit: Option<Emit>,
}

const STACK_SIZE: usize = 8 * 1024 * 1024;

fn main() {
    let style = Style::new(stderr().is_terminal());
    let result = thread::Builder::new()
        .stack_size(STACK_SIZE)
        .spawn(move || run(&style))
        .expect("failed to spawn compiler thread")
        .join()
        .unwrap_or_else(|panic| std::panic::resume_unwind(panic));

    if let Err(e) = result {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

fn run(style: &Style) -> Result<(), String> {
    let CliArgs { file, emit } = CliArgs::parse();

    let file_as_string = fs::read_to_string(&file)
        .map_err(|e| style.message(format!("could not read {file}: {e}")))?;

    let path: &Path = file.as_ref();
    let mut sources = SourceMap::default();
    let file_id = sources.add(path.to_path_buf(), file_as_string);
    let code =
        compile(file_id, &mut sources, emit.as_ref()).map_err(|e| style.render(&e, &sources))?;

    if emit.is_some() {
        print!("{code}");
        return Ok(());
    }

    todo!("write the compiled mesh to an OBJ or STL file")
}
