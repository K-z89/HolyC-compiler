//! holycc as a library: lexer, parser, semantic checks, optimizer and GNU C backend.
//! The `holycc` binary is a thin CLI over these modules.
pub mod ast;
pub mod cfg;
pub mod codegen;
pub mod editor;
pub mod imports;
pub mod lexer;
pub mod optimize;
pub mod parser;
pub mod preprocess;
pub mod repl;
pub mod runtime;
pub mod semantic;
pub mod ssa;
pub mod ssa_opt;
pub mod typecheck;

/// Compile one self-contained HolyC source (no `#include`/imports) to GNU-compatible C.
pub fn compile_to_c(source: &str) -> anyhow::Result<String> {
    let source = preprocess::preprocess(source)?;
    let tokens = lexer::Lexer::new(&source).tokenize()?;
    let program = parser::Parser::new(tokens).parse_program()?;
    semantic::validate(&program)?;
    typecheck::validate(&program)?;
    Ok(codegen::generate(&program))
}

/// Compile a HolyC file (with `import` support) to GNU-compatible C.
pub fn compile_file_to_c(
    input: &std::path::Path,
    include_dirs: &[std::path::PathBuf],
) -> anyhow::Result<String> {
    let program = imports::load_program(input, include_dirs)?;
    semantic::validate(&program)?;
    typecheck::validate(&program)?;
    Ok(codegen::generate(&program))
}

/// Like [`compile_file_to_c`], with explicit code generation options.
pub fn compile_file_to_c_with_options(
    input: &std::path::Path,
    include_dirs: &[std::path::PathBuf],
    options: &codegen::GenOptions,
) -> anyhow::Result<String> {
    let program = imports::load_program(input, include_dirs)?;
    semantic::validate(&program)?;
    typecheck::validate(&program)?;
    Ok(codegen::generate_with_options(&program, options).0)
}
