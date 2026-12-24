use clap::Parser;
use std::{
    fmt::Write,
    fs,
    io::{IsTerminal, stderr},
    path::Path,
    thread,
    time::Instant,
};

use poly_lang::{Emit, compile, diagnostic::Style, generation::generate, source_map::SourceMap};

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
    let CliArgs { file, .. } = CliArgs::parse();
    let start = Instant::now();

    let file_as_string = fs::read_to_string(&file)
        .map_err(|e| style.message(format!("could not read {file}: {e}")))?;

    let path: &Path = file.as_ref();
    let mut sources = SourceMap::default();
    let file_id = sources.add(path.to_path_buf(), file_as_string);
    let ir = compile(file_id, &mut sources).map_err(|e| style.render(&e, &sources))?;

    // Ops refer to each other by position, so each line starts with its own
    let mut text = String::new();
    for (i, op) in ir.ops.iter().enumerate() {
        writeln!(text, "v{i} = {op}").expect("writing to a String cannot fail");
    }
    writeln!(text, "ret {}\n\nbounds: {}", ir.result, ir.bounds)
        .expect("writing to a String cannot fail");

    let ir_path = path.with_extension("sdfir");
    fs::write(&ir_path, text)
        .map_err(|e| style.message(format!("could not write {}: {e}", ir_path.display())))?;

    let object = generate(&ir);
    let obj_path = path.with_extension("obj");
    fs::write(&obj_path, object.to_string())
        .map_err(|e| style.message(format!("could not write {}: {e}", obj_path.display())))?;

    println!("Wrote {} in {:.2?}", obj_path.display(), start.elapsed());
    Ok(())
}
