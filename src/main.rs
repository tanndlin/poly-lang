use clap::Parser;
use std::{
    fmt::Write,
    fs,
    io::{IsTerminal, stderr},
    path::Path,
    thread,
    time::Instant,
};

use poly_lang::{
    CompiledObject, Emit, STACK_SIZE, compile_file,
    diagnostic::Style,
    generation::{march, sample, simplify},
    source_map::SourceMap,
};

#[derive(Parser)]
struct CliArgs {
    file: String,
    #[arg(short, long, ignore_case = true)]
    emit: Option<Emit>,
    /// Size of the mesh's grid cells. Smaller is more detailed, but slower
    #[arg(short, long, default_value_t = 0.25, value_parser = parse_cell_size)]
    cell_size: f32,
    /// Show the shape in a window that updates when the file changes, instead of writing a mesh
    #[arg(short, long)]
    preview: bool,
}

fn parse_cell_size(s: &str) -> Result<f32, String> {
    match s.parse::<f32>() {
        Ok(size) if size.is_finite() && size > 0.0 => Ok(size),
        _ => Err("must be a number above 0".to_string()),
    }
}

fn main() {
    let style = Style::new(stderr().is_terminal());
    let args = CliArgs::parse();
    let result = if args.preview {
        preview(args.file, style)
    } else {
        build(args, style)
    };
    if let Err(e) = result {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

#[cfg(feature = "preview")]
fn preview(file: String, style: Style) -> Result<(), String> {
    poly_lang::preview::run(file.into(), style)
}

#[cfg(not(feature = "preview"))]
#[allow(clippy::needless_pass_by_value)]
fn preview(_: String, style: Style) -> Result<(), String> {
    Err(style.message("this was built without the preview. Add `--features preview` to cargo"))
}

/// Runs [`run`] on a thread with a big enough stack
fn build(args: CliArgs, style: Style) -> Result<(), String> {
    thread::Builder::new()
        .stack_size(STACK_SIZE)
        .spawn(move || run(&args, &style))
        .expect("failed to spawn compiler thread")
        .join()
        .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
}

fn run(args: &CliArgs, style: &Style) -> Result<(), String> {
    let start = Instant::now();

    let path: &Path = args.file.as_ref();
    let objects = compile_file(path, &mut SourceMap::default(), style)?;

    for object in &objects {
        write_object(object, path, args.cell_size, style)?;
    }

    println!("Finished in {:.2?}", start.elapsed());
    Ok(())
}

/// Meshes the object and writes it next to the source file at `path`. If it has a name, that's
/// added to the file name, like `shape.lid.obj`
fn write_object(
    CompiledObject { name, sdf: ir }: &CompiledObject,
    path: &Path,
    cell_size: f32,
    style: &Style,
) -> Result<(), String> {
    let output_path = |extension: &str| match name {
        Some(name) => path.with_extension(format!("{name}.{extension}")),
        None => path.with_extension(extension),
    };

    // Ops refer to each other by position, so each line starts with its own
    let mut text = String::new();
    for (i, op) in ir.ops.iter().enumerate() {
        writeln!(text, "v{i} = {op}").expect("writing to a String cannot fail");
    }
    writeln!(text, "ret {}\n\nbounds: {}", ir.result, ir.bounds)
        .expect("writing to a String cannot fail");

    let ir_path = output_path("sdfir");
    fs::write(&ir_path, text)
        .map_err(|e| style.message(format!("could not write {}: {e}", ir_path.display())))?;

    let sample_start = Instant::now();
    let grid = sample(ir, cell_size);
    println!("Sampled distances in {:.2?}", sample_start.elapsed());

    let march_start = Instant::now();
    let object = march(&grid);
    println!("Marched cubes in {:.2?}", march_start.elapsed());

    let simplify_start = Instant::now();
    let marched_faces = object.faces.len();
    let object = simplify(&object, cell_size);
    println!(
        "Simplified {marched_faces} triangles to {} in {:.2?}",
        object.faces.len(),
        simplify_start.elapsed()
    );

    let obj_path = output_path("obj");
    fs::write(&obj_path, object.to_string())
        .map_err(|e| style.message(format!("could not write {}: {e}", obj_path.display())))?;

    println!("Wrote {}", obj_path.display());
    Ok(())
}
