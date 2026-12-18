//! `import "file.HC";` resolution, shared by the CLI and the library/tests.
use crate::{ast, lexer, parser};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Recursively expands `import` items into the imported file's own items.
/// Lookup order: the importing file's directory, then each `-I` directory.
/// Duplicate and cyclic imports are included once.
pub fn resolve_imports(
    program: Vec<ast::TopLevel>,
    base_dir: &Path,
    include_dirs: &[PathBuf],
    visited: &mut HashSet<PathBuf>,
) -> anyhow::Result<Vec<ast::TopLevel>> {
    let mut out = Vec::with_capacity(program.len());
    for item in program {
        let ast::TopLevel::Import(path_str) = item else {
            out.push(item);
            continue;
        };
        let requested = PathBuf::from(&path_str);
        let mut candidates = vec![base_dir.join(&requested)];
        candidates.extend(include_dirs.iter().map(|dir| dir.join(&requested)));
        let path = candidates
            .into_iter()
            .find(|c| c.is_file())
            .ok_or_else(|| {
                anyhow::anyhow!(
                    "import \"{}\" not found (searched relative directory and -I paths)",
                    path_str
                )
            })?;
        let canon = std::fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
        if !visited.insert(canon) {
            continue;
        }
        let src = std::fs::read_to_string(&path)
            .map_err(|e| anyhow::anyhow!("import \"{}\" failed: {e}", path_str))?;
        let src = crate::preprocess::preprocess(&src)?;
        let toks = lexer::Lexer::new(&src).tokenize()?;
        let sub = parser::Parser::new(toks).parse_program()?;
        let sub_dir = path
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| base_dir.to_path_buf());
        out.extend(resolve_imports(sub, &sub_dir, include_dirs, visited)?);
    }
    Ok(out)
}

/// Parse `input`, expand its imports and return the full program.
pub fn load_program(input: &Path, include_dirs: &[PathBuf]) -> anyhow::Result<Vec<ast::TopLevel>> {
    let source = std::fs::read_to_string(input)
        .map_err(|e| anyhow::anyhow!("failed to read {}: {e}", input.display()))?;
    let source = crate::preprocess::preprocess(&source)?;
    let toks = lexer::Lexer::new(&source).tokenize()?;
    let program = parser::Parser::new(toks).parse_program()?;
    let base = input.parent().map(Path::to_path_buf).unwrap_or_default();
    let mut visited = HashSet::new();
    visited.insert(std::fs::canonicalize(input).unwrap_or_else(|_| input.to_path_buf()));
    resolve_imports(program, &base, include_dirs, &mut visited)
}
