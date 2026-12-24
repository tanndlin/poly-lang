use std::{
    fs,
    path::{Path, PathBuf},
    process,
};

use crate::{
    ast::{Program, Statement, StatementOrExpression},
    error::{CompilerError, CompilerErrorKind},
    lex::lex,
    parse::parse,
    preprocess::{PreprocessErrorKind, resolve_imports},
    source_map::SourceMap,
};

const MATH: &str = "
def square(n: number): number { n * n }
def cube(n: number): number { square(n) * n }
def unrelated(): number { 1 }
math_top_level();
";

fn write_files(test: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("poly-lang-preprocess-{}-{test}", process::id()));
    let _ = fs::remove_dir_all(&dir);
    for (name, text) in files {
        let path = dir.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    dir
}

fn resolve(test: &str, files: &[(&str, &str)]) -> (Result<Program, CompilerError>, SourceMap) {
    let dir = write_files(test, files);
    let path = dir.join(files[0].0);
    let mut sources = SourceMap::default();
    let file = sources.add(path.clone(), fs::read_to_string(&path).unwrap());
    let mut program = parse(lex(&sources.get(file).text, file).unwrap()).unwrap();
    let result = resolve_imports(&mut program, file, &mut sources).map(|()| program);
    let _ = fs::remove_dir_all(&dir);
    (result, sources)
}

fn definitions(program: &Program) -> Vec<String> {
    program
        .block
        .children
        .iter()
        .filter_map(|child| match child {
            StatementOrExpression::Statement(s) => match s.as_ref() {
                Statement::FunctionDefinition(d) => Some(d.signature.name.clone()),
                Statement::StructDefinition(d) => Some(d.name.clone()),
                Statement::EnumDefinition(d) => Some(d.name.clone()),
                _ => None,
            },
            StatementOrExpression::Expression(_) => None,
        })
        .collect()
}

fn error_kind(result: Result<Program, CompilerError>) -> PreprocessErrorKind {
    match result {
        Err(CompilerError {
            kind: CompilerErrorKind::Preprocess(kind),
            ..
        }) => kind,
        Err(e) => panic!("expected preprocess error, got {e}"),
        Ok(program) => panic!("expected preprocess error, got {program}"),
    }
}

#[test]
fn imports_requested_function() {
    let (result, _) = resolve(
        "requested",
        &[
            ("main.poly", "use math::{square};\nsquare(2);"),
            ("math.poly", MATH),
        ],
    );
    assert_eq!(definitions(&result.unwrap()), ["square"]);
}

#[test]
fn imports_single_name_without_braces() {
    let (result, _) = resolve(
        "single",
        &[
            ("main.poly", "use math::square;\nsquare(2);"),
            ("math.poly", MATH),
        ],
    );
    assert_eq!(definitions(&result.unwrap()), ["square"]);
}

#[test]
fn imports_transitive_dependencies_in_module_order() {
    let (result, _) = resolve(
        "transitive",
        &[
            ("main.poly", "use math::{cube};\ncube(2);"),
            ("math.poly", MATH),
        ],
    );
    assert_eq!(definitions(&result.unwrap()), ["square", "cube"]);
}

#[test]
fn imports_types_referenced_by_signatures() {
    let lexer = "
enum Token { Number }
struct LexerToken { token_type: Token }
struct Unused { a: number }
def tokenize(path: bool): LexerToken { 0 }
";
    let (result, _) = resolve(
        "types",
        &[
            ("main.poly", "use lexer::{tokenize};\ntokenize(1);"),
            ("lexer.poly", lexer),
        ],
    );
    assert_eq!(
        definitions(&result.unwrap()),
        ["Token", "LexerToken", "tokenize"]
    );
}

#[test]
fn imports_types_referenced_by_generic_arguments() {
    let parse = "
struct Node<T> { value: T }
struct AST { data: number }
struct ASTBlock { children: Node<AST> }
def parse(): ASTBlock { 0 }
";
    let (result, _) = resolve(
        "generic_arguments",
        &[
            (
                "main.poly",
                "use parse::{parse};
parse();",
            ),
            ("parse.poly", parse),
        ],
    );
    assert_eq!(
        definitions(&result.unwrap()),
        ["Node", "AST", "ASTBlock", "parse"]
    );
}

#[test]
fn imports_enum_used_by_variant() {
    let colors = "
enum Color { Red }
def red(): Color { Color::Red }
";
    let (result, _) = resolve(
        "enum_variant",
        &[
            ("main.poly", "use colors::{red};\nred();"),
            ("colors.poly", colors),
        ],
    );
    assert_eq!(definitions(&result.unwrap()), ["Color", "red"]);
}

#[test]
fn drops_top_level_statements_of_module() {
    let (result, _) = resolve(
        "top_level",
        &[("main.poly", "use math::{cube};"), ("math.poly", MATH)],
    );
    assert!(!result.unwrap().to_string().contains("math_top_level"));
}

#[test]
fn imported_items_come_before_own_code() {
    let (result, _) = resolve(
        "order",
        &[
            (
                "main.poly",
                "use math::{square};\ndef own(): number { square(3) }",
            ),
            ("math.poly", MATH),
        ],
    );
    assert_eq!(definitions(&result.unwrap()), ["square", "own"]);
}

#[test]
fn imports_struct_used_by_function() {
    let (result, _) = resolve(
        "structs",
        &[
            ("main.poly", "use shapes::{origin};"),
            (
                "shapes.poly",
                "struct Point { x: number, y: number }\ndef origin(): number { let p = Point { x: 0, y: 0 }; p.x }",
            ),
        ],
    );
    assert_eq!(definitions(&result.unwrap()), ["Point", "origin"]);
}

#[test]
fn resolves_nested_module_paths() {
    let (result, _) = resolve(
        "nested",
        &[
            ("main.poly", "use lib::math::{square};"),
            ("lib/math.poly", MATH),
        ],
    );
    assert_eq!(definitions(&result.unwrap()), ["square"]);
}

#[test]
fn modules_resolve_their_own_imports() {
    let (result, _) = resolve(
        "chained",
        &[
            ("main.poly", "use geometry::{volume};"),
            (
                "geometry.poly",
                "use math::{cube};\ndef volume(n: number): number { cube(n) }",
            ),
            ("math.poly", MATH),
        ],
    );
    assert_eq!(definitions(&result.unwrap()), ["square", "cube", "volume"]);
}

#[test]
fn shared_dependencies_are_included_once() {
    let (result, _) = resolve(
        "diamond",
        &[
            ("main.poly", "use a::{fa};\nuse b::{fb};"),
            (
                "a.poly",
                "use math::{square};\ndef fa(): number { square(1) }",
            ),
            (
                "b.poly",
                "use math::{square};\ndef fb(): number { square(2) }",
            ),
            ("math.poly", MATH),
        ],
    );
    assert_eq!(definitions(&result.unwrap()), ["square", "fa", "fb"]);
}

#[test]
fn error_for_unknown_item() {
    let (result, _) = resolve(
        "unknown",
        &[("main.poly", "use math::{nope};"), ("math.poly", MATH)],
    );
    assert!(matches!(
        error_kind(result),
        PreprocessErrorKind::UnknownItem { name, .. } if name == "nope"
    ));
}

#[test]
fn error_for_missing_module() {
    let (result, _) = resolve("missing", &[("main.poly", "use nowhere::{x};")]);
    assert!(matches!(
        error_kind(result),
        PreprocessErrorKind::CouldNotRead { .. }
    ));
}

#[test]
fn error_for_circular_import() {
    let (result, _) = resolve(
        "circular",
        &[
            ("main.poly", "use a::{fa};"),
            ("a.poly", "use b::{fb};\ndef fa(): number { 1 }"),
            ("b.poly", "use a::{fa};\ndef fb(): number { 2 }"),
        ],
    );
    assert!(matches!(
        error_kind(result),
        PreprocessErrorKind::CircularImport(_)
    ));
}

#[test]
fn error_for_redefining_imported_name() {
    let (result, _) = resolve(
        "redefine",
        &[
            (
                "main.poly",
                "use math::{square};\ndef square(n: number): number { n }",
            ),
            ("math.poly", MATH),
        ],
    );
    assert!(matches!(
        error_kind(result),
        PreprocessErrorKind::DuplicateDefinition(name) if name == "square"
    ));
}

#[test]
fn error_for_conflicting_imports() {
    let (result, _) = resolve(
        "conflict",
        &[
            ("main.poly", "use a::{f};\nuse b::{f};"),
            ("a.poly", "def f(): number { 1 }"),
            ("b.poly", "def f(): number { 2 }"),
        ],
    );
    assert!(matches!(
        error_kind(result),
        PreprocessErrorKind::DuplicateDefinition(name) if name == "f"
    ));
}

#[test]
fn errors_in_modules_point_at_module_file() {
    let (result, sources) = resolve(
        "module_error",
        &[
            ("main.poly", "use bad::{f};"),
            ("bad.poly", "\ndef f(: number { 1 }"),
        ],
    );
    let error = result.unwrap_err();
    assert!(matches!(error.kind, CompilerErrorKind::Parse(_)));
    assert_eq!(
        sources.get(error.span.file).path.file_name(),
        Path::new("bad.poly").file_name()
    );
    assert_eq!(error.span.start.line, 1);
}
