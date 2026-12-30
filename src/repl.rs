//! Interactive HolyC shell (`holycc repl`), in the spirit of Terry's
//! TempleOS command line: type declarations and statements, see them run
//! immediately.
//!
//! The session accumulates top-level declarations (functions, classes,
//! globals, `#define`s) and statements. After each accepted chunk the
//! whole session is recompiled and rerun, and only the *new* output is
//! printed. A chunk that fails to compile or exits nonzero is rolled
//! back, so one bad line never poisons the session.
//!
//! Statements run inside an implicit `main`; don't define your own.
//! A bare expression statement (`x + 1;`) prints its value.

use std::io::{BufRead, IsTerminal, Write};
use std::path::PathBuf;
use std::process::Command;

use crate::ast::{ExprKind, StmtKind, TopLevel};

#[derive(Default)]
struct Session {
    decls: Vec<String>,
    stmts: Vec<String>,
    /// Stdout of the last successful run, to print only the new suffix.
    last_output: String,
}

impl Session {
    fn source(&self) -> String {
        let mut src = String::new();
        for decl in &self.decls {
            src.push_str(decl);
            src.push('\n');
        }
        src.push_str("I32 main()\n{\n");
        for stmt in &self.stmts {
            src.push_str(stmt);
            src.push('\n');
        }
        src.push_str("return 0;\n}\n");
        src
    }
}

/// True for chunks that belong at top level rather than inside `main`.
fn is_declaration(chunk: &str) -> bool {
    let text = chunk.trim_start();
    if text.starts_with('#') {
        return true; // preprocessor directive
    }
    for kw in ["class ", "union ", "import ", "extern ", "public "] {
        if text.starts_with(kw) {
            return true;
        }
    }
    // `Type [*]Name(...) { ... }` is a function definition and
    // `Type [*]Name;` / `Type [*]Name = ...;` / `Type Name[N];` is a
    // global; both start with a type word followed by a name. A statement
    // like `x = F();` or `Foo();` has no type word first.
    let mut words = text.splitn(3, |c: char| c.is_whitespace() || c == '*');
    let Some(first) = words.next() else {
        return false;
    };
    const TYPES: [&str; 13] = [
        "U0", "U8", "U16", "U32", "U64", "I0", "I8", "I16", "I32", "I64", "F64", "Bool", "class",
    ];
    if !TYPES.contains(&first) {
        // Named class type: `Point p;` — capitalised type then a name then
        // `;`, `=` or `[`. Statements starting with a capitalised call
        // (`Print(...);`) have `(` right after the name instead.
        let mut parts = text.split_whitespace();
        let (Some(_ty), Some(rest)) = (parts.next(), parts.next()) else {
            return false;
        };
        let name_len = rest
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .count();
        let after = rest[name_len..].trim_start();
        return first.chars().next().is_some_and(|c| c.is_ascii_uppercase())
            && (after.starts_with(';') || after.starts_with('=') || after.starts_with('['));
    }
    true
}

/// If `chunk` is a single bare expression statement, return it wrapped so
/// its value prints, TempleOS-shell style. Calls, assignments and
/// increments already have visible effects and are left alone, as is a
/// paren-less function call (`Foo;`).
fn print_wrapped(chunk: &str) -> Option<String> {
    let wrapped = format!("I32 main() {{ {chunk} }}");
    let source = crate::preprocess::preprocess(&wrapped).ok()?;
    let tokens = crate::lexer::Lexer::new(&source).tokenize().ok()?;
    let program = crate::parser::Parser::new(tokens).parse_program().ok()?;
    let [TopLevel::Fn(main)] = program.as_slice() else {
        return None;
    };
    let [stmt] = main.body.as_slice() else {
        return None;
    };
    let StmtKind::ExprStmt(expr) = &stmt.kind else {
        return None;
    };
    match expr {
        // Print already prints; other calls print their return value,
        // falling back to the plain statement when the call is void.
        ExprKind::Call(name, _) if name == "Print" => None,
        ExprKind::Assign(..)
        | ExprKind::CompoundAssign(..)
        | ExprKind::PostIncDec(..)
        | ExprKind::Ident(_)
        | ExprKind::StrLit(_) => None,
        _ => {
            let expr_text = chunk.trim().trim_end_matches(';');
            Some(format!("Print(\"%lld\\n\", (I64)({expr_text}));"))
        }
    }
}

/// Brace/paren balance of a chunk, ignoring strings, chars and comments.
/// Positive means "keep reading lines".
fn open_balance(text: &str) -> i64 {
    let chars: Vec<char> = text.chars().collect();
    let mut balance = 0i64;
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            '"' | '\'' => {
                let quote = chars[i];
                i += 1;
                while i < chars.len() {
                    if chars[i] == '\\' {
                        i += 2;
                        continue;
                    }
                    if chars[i] == quote {
                        i += 1;
                        break;
                    }
                    i += 1;
                }
            }
            '/' if chars.get(i + 1) == Some(&'/') => {
                while i < chars.len() && chars[i] != '\n' {
                    i += 1;
                }
            }
            '/' if chars.get(i + 1) == Some(&'*') => {
                i += 2;
                while i + 1 < chars.len() && !(chars[i] == '*' && chars[i + 1] == '/') {
                    i += 1;
                }
                i = (i + 2).min(chars.len());
            }
            '{' | '(' | '[' => {
                balance += 1;
                i += 1;
            }
            '}' | ')' | ']' => {
                balance -= 1;
                i += 1;
            }
            _ => i += 1,
        }
    }
    balance
}

struct Runner {
    dir: PathBuf,
    cc: String,
}

impl Runner {
    fn new(cc: &str) -> anyhow::Result<Runner> {
        let dir = std::env::temp_dir().join(format!("holycc-repl-{}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        Ok(Runner {
            dir,
            cc: cc.to_string(),
        })
    }

    /// Compile and run one session source; returns (stdout, success).
    /// Compile errors are returned as Err with the diagnostic.
    fn run_source(&self, source: &str) -> anyhow::Result<(String, bool, String)> {
        let hc_path = self.dir.join("session.HC");
        std::fs::write(&hc_path, source)?;
        let c_source = crate::compile_file_to_c(&hc_path, &[])?;
        let c_path = self.dir.join("session.c");
        let exe_path = self.dir.join("session");
        std::fs::write(&c_path, &c_source)?;
        let build = Command::new(&self.cc)
            .args(["-std=gnu11", "-w", "-O0"])
            .arg(&c_path)
            .arg("-lm")
            .arg("-pthread")
            .arg("-o")
            .arg(&exe_path)
            .output()
            .map_err(|e| anyhow::anyhow!("could not run C compiler '{}': {e}", self.cc))?;
        if !build.status.success() {
            anyhow::bail!(
                "C compiler failed:\n{}",
                String::from_utf8_lossy(&build.stderr)
            );
        }
        let run = Command::new(&exe_path).output()?;
        Ok((
            String::from_utf8_lossy(&run.stdout).into_owned(),
            run.status.success(),
            String::from_utf8_lossy(&run.stderr).into_owned(),
        ))
    }
}

impl Drop for Runner {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

const HELP: &str = "\
holycc repl — interactive HolyC shell
  Type declarations (functions, classes, globals, #define) and statements;
  each chunk is compiled and run immediately. Bare expressions print.
  Multi-line blocks are fine: keep typing until the braces balance.
  :help    this text
  :reset   forget the whole session
  :quit    leave (also :exit, or Ctrl-D)
";

/// Run the interactive shell on stdin/stdout until `:quit` or EOF.
pub fn run_repl(cc: &str) -> anyhow::Result<()> {
    let stdin = std::io::stdin();
    let interactive = stdin.is_terminal();
    let mut lines = stdin.lock().lines();
    let mut stdout = std::io::stdout().lock();
    let runner = Runner::new(cc)?;
    let mut session = Session::default();

    if interactive {
        writeln!(
            stdout,
            "holycc {} — HolyC shell. :help for commands, :quit to leave.",
            env!("CARGO_PKG_VERSION")
        )?;
    }

    let mut pending = String::new();
    loop {
        if interactive {
            write!(
                stdout,
                "{}",
                if pending.is_empty() {
                    "holycc> "
                } else {
                    "...> "
                }
            )?;
            stdout.flush()?;
        }
        let Some(line) = lines.next() else {
            break; // EOF
        };
        let line = line?;
        if pending.is_empty() {
            match line.trim() {
                ":quit" | ":exit" => break,
                ":help" => {
                    write!(stdout, "{HELP}")?;
                    continue;
                }
                ":reset" => {
                    session = Session::default();
                    if interactive {
                        writeln!(stdout, "(session reset)")?;
                    }
                    continue;
                }
                "" => continue,
                _ => {}
            }
        }
        if !pending.is_empty() {
            pending.push('\n');
        }
        pending.push_str(&line);
        // Keep reading while braces/parens are open, or while the chunk
        // is clearly unfinished (a function header awaiting its body, a
        // statement awaiting its semicolon).
        let trimmed = pending.trim_end();
        if open_balance(&pending) > 0
            || !(trimmed.ends_with(';') || trimmed.ends_with('}') || trimmed.starts_with('#'))
        {
            continue;
        }
        let chunk = std::mem::take(&mut pending);
        if chunk.trim().is_empty() {
            continue;
        }
        accept_chunk(&runner, &mut session, chunk.trim(), &mut stdout)?;
    }
    if interactive {
        writeln!(stdout)?;
    }
    Ok(())
}

/// Try to add one chunk to the session; on any failure the session is
/// left exactly as it was and the error is printed.
fn accept_chunk(
    runner: &Runner,
    session: &mut Session,
    chunk: &str,
    stdout: &mut impl Write,
) -> anyhow::Result<()> {
    let declaration = is_declaration(chunk);
    // A bare expression prints its value; if that form fails to compile
    // (e.g. the value is a float), fall back to the plain statement.
    let mut attempts: Vec<String> = Vec::new();
    if !declaration {
        if let Some(wrapped) = print_wrapped(chunk) {
            attempts.push(wrapped);
        }
    }
    attempts.push(chunk.to_string());

    let mut last_error = String::new();
    for attempt in attempts {
        let mut candidate = Session {
            decls: session.decls.clone(),
            stmts: session.stmts.clone(),
            last_output: session.last_output.clone(),
        };
        if declaration {
            candidate.decls.push(attempt);
        } else {
            candidate.stmts.push(attempt);
        }
        match runner.run_source(&candidate.source()) {
            Ok((output, true, _stderr)) => {
                // Print only what is new since the previous run.
                let fresh = output.strip_prefix(&session.last_output).unwrap_or(&output);
                write!(stdout, "{fresh}")?;
                if !fresh.is_empty() && !fresh.ends_with('\n') {
                    writeln!(stdout)?;
                }
                stdout.flush()?;
                candidate.last_output = output;
                *session = candidate;
                return Ok(());
            }
            Ok((output, false, stderr)) => {
                // Ran but exited nonzero (e.g. uncaught throw): show what
                // it printed, then roll the chunk back.
                let fresh = output.strip_prefix(&session.last_output).unwrap_or(&output);
                write!(stdout, "{fresh}")?;
                if !stderr.trim().is_empty() {
                    writeln!(stdout, "{}", stderr.trim_end())?;
                }
                writeln!(stdout, "(chunk rolled back: program exited nonzero)")?;
                stdout.flush()?;
                return Ok(());
            }
            Err(e) => {
                last_error = format!("{e}");
            }
        }
    }
    writeln!(stdout, "error: {last_error}")?;
    stdout.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{is_declaration, open_balance, print_wrapped};

    #[test]
    fn classifies_declarations_and_statements() {
        assert!(is_declaration("I64 Add(I64 a, I64 b) { return a + b; }"));
        assert!(is_declaration("I64 counter = 0;"));
        assert!(is_declaration("class Point { I64 x; };"));
        assert!(is_declaration("#define N 10"));
        assert!(is_declaration("U8 *name;"));
        assert!(!is_declaration("counter = 5;"));
        assert!(!is_declaration("Print(\"hi\\n\");"));
        assert!(!is_declaration("Add(1, 2);"));
        assert!(!is_declaration("\"bare string\\n\";"));
        assert!(!is_declaration("try { throw(1); } catch { }"));
    }

    #[test]
    fn balance_ignores_strings_and_comments() {
        assert_eq!(open_balance("I64 F() {"), 1);
        assert_eq!(open_balance("Print(\"{\"); // }"), 0);
        assert_eq!(open_balance("}"), -1);
    }

    #[test]
    fn bare_expressions_print_but_calls_do_not() {
        assert!(print_wrapped("1 + 2;").is_some());
        assert!(print_wrapped("x * 3;").is_some());
        // Calls print their return value (void calls fall back at runtime);
        // Print itself is excluded so it does not print its byte count.
        assert!(print_wrapped("Foo();").is_some());
        assert!(print_wrapped("Print(\"hi\\n\");").is_none());
        assert!(print_wrapped("Foo;").is_none());
        assert!(print_wrapped("x = 5;").is_none());
        assert!(print_wrapped("\"hi\\n\";").is_none());
    }
}
