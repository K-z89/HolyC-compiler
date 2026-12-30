use holyc_compiler::{ast, codegen, imports, lexer, parser, semantic, typecheck};

use clap::{Parser as ClapParser, Subcommand};
use std::path::PathBuf;
use std::process::Command;
use std::time::Instant;

const RESET: &str = "\x1b[0m";
const BOLD: &str = "\x1b[1m";
const CYAN: &str = "\x1b[36m";
const GREEN: &str = "\x1b[32m";
const YELLOW: &str = "\x1b[33m";
const MAGENTA: &str = "\x1b[35m";
const DIM: &str = "\x1b[2m";

fn banner() {
    println!("{MAGENTA}{BOLD}");
    println!("  _           _      _____ ");
    println!(" | |__   ___ | |_   / ____|");
    println!(" | '_ \\ / _ \\| | | | |     ");
    println!(" | | | | (_) | | |_| |____ ");
    println!(
        " |_| |_|\\___/|_|\\__|\\_____|   holycc {} — a HolyC compiler",
        env!("CARGO_PKG_VERSION")
    );
    println!("{RESET}{DIM}  multi-stage frontend -> semantic checks -> GNU C backend -> native toolchain{RESET}\n");
}

/// holycc: a from-scratch HolyC compiler.
/// Pipeline: HolyC source -> lex -> parse -> AST -> generate GNU-compatible C -> invoke
/// the system C compiler (gcc/clang) to produce a native binary.
#[derive(ClapParser, Debug)]
#[command(
    name = "holycc",
    version,
    about,
    args_conflicts_with_subcommands = true
)]
struct Args {
    #[command(subcommand)]
    command: Option<Command_>,

    /// Input .HC (HolyC) source file (or `holycc repl` / `holycc editor`)
    input: Option<PathBuf>,

    /// Output binary path (default: input file name without extension)
    #[arg(short, long)]
    output: Option<PathBuf>,

    /// Only emit the generated C file, don't invoke the C compiler
    #[arg(long)]
    emit_c_only: bool,

    /// Run preprocessing only; print the expanded source to stdout
    #[arg(long, conflicts_with_all = ["emit_c_only", "emit_asm", "emit_obj", "run", "check", "emit_tokens", "emit_ast"])]
    preprocess_only: bool,

    /// Write preprocessed source to a file (requires --preprocess-only)
    #[arg(long, requires = "preprocess_only")]
    preprocess_output: Option<PathBuf>,

    /// Write a machine-readable JSON build report to PATH
    #[arg(long, value_name = "PATH")]
    build_report: Option<PathBuf>,

    /// Keep the intermediate .c file instead of deleting it after compiling
    #[arg(long)]
    keep_c: bool,

    /// C compiler to invoke (default: cc)
    #[arg(long, default_value = "cc")]
    cc: String,

    /// Suppress the banner and stage timings
    #[arg(short, long)]
    quiet: bool,

    /// Run the resulting binary immediately after a successful build
    #[arg(short, long)]
    run: bool,

    /// Dump the raw token stream (debugging aid) and stop
    #[arg(long)]
    emit_tokens: bool,

    /// Dump the parsed AST (debugging aid) and stop
    #[arg(long)]
    emit_ast: bool,

    /// Print each function's control-flow graph in Graphviz DOT format and stop
    #[arg(long, conflicts_with_all = ["emit_c_only", "emit_asm", "emit_obj", "run", "check"])]
    emit_cfg_dot: bool,

    /// Skip the C compiler when the generated C and all compiler flags are unchanged
    /// since the last build (a `<output>.holycc-cache` sidecar stores the hash)
    #[arg(long, conflicts_with = "run")]
    cache: bool,

    /// Validate source, syntax and imports without generating C or invoking a compiler
    #[arg(long, conflicts_with = "run")]
    check: bool,

    /// Emit assembly instead of linking an executable
    #[arg(long, conflicts_with_all = ["emit_c_only", "emit_obj", "run", "check"])]
    emit_asm: bool,

    /// Compile to an object file instead of linking an executable
    #[arg(long, conflicts_with_all = ["emit_c_only", "emit_asm", "run", "check"])]
    emit_obj: bool,

    /// C compiler optimization level: 0, 1, 2, 3, s, or z
    #[arg(short = 'O', long = "opt-level", default_value = "2")]
    opt_level: String,

    /// Include debug symbols (does not override the selected -O level)
    #[arg(long)]
    debug: bool,

    /// Enable compiler sanitizers (address, undefined, leak, thread; comma-separated)
    #[arg(long)]
    sanitize: Option<String>,

    /// Additional directory searched for HolyC imports (repeatable)
    #[arg(short = 'I', long = "include-dir", value_name = "DIR")]
    include_dirs: Vec<PathBuf>,

    /// Additional library to link (repeatable; passed as -lNAME)
    #[arg(long = "link-lib", value_name = "NAME")]
    link_libs: Vec<String>,

    /// Extra argument forwarded to the C compiler (repeatable)
    #[arg(long = "cc-arg", value_name = "ARG")]
    cc_args: Vec<String>,

    /// Run the opt-in SSA scalar optimizer over straight-line I64 code before generating C
    #[arg(long)]
    ssa_opt: bool,

    /// Like --ssa-opt, and always print a detailed optimizer report (even with --quiet)
    #[arg(long)]
    ssa_report: bool,
}

#[derive(Subcommand, Debug)]
enum Command_ {
    /// Interactive HolyC shell: type declarations and statements, see them run
    Repl {
        /// C compiler to invoke (default: cc)
        #[arg(long, default_value = "cc")]
        cc: String,
    },
    /// Web editor: serve the embedded Liquid Glass editor on localhost
    Editor {
        /// Port to listen on (127.0.0.1 only)
        #[arg(long, default_value_t = 7777)]
        port: u16,
        /// Don't open the browser automatically
        #[arg(long)]
        no_open: bool,
        /// C compiler to invoke (default: cc)
        #[arg(long, default_value = "cc")]
        cc: String,
    },
}

fn stage<T>(quiet: bool, label: &str, f: impl FnOnce() -> anyhow::Result<T>) -> anyhow::Result<T> {
    let t0 = Instant::now();
    let result = f();
    if !quiet {
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        match &result {
            Ok(_) => println!("  {GREEN}✓{RESET} {label:<28} {DIM}{ms:>7.2} ms{RESET}"),
            Err(_) => println!("  {YELLOW}✗{RESET} {label:<28} {DIM}{ms:>7.2} ms{RESET}"),
        }
    }
    result
}

fn main() {
    let args = Args::parse();
    if let Err(e) = run(args) {
        eprintln!("\x1b[31m\x1b[1merror:\x1b[0m {e}");
        std::process::exit(1);
    }
}

fn run(args: Args) -> anyhow::Result<()> {
    match &args.command {
        Some(Command_::Repl { cc }) => return holyc_compiler::repl::run_repl(cc),
        Some(Command_::Editor { port, no_open, cc }) => {
            return holyc_compiler::editor::run_editor(*port, *no_open, cc);
        }
        None => {}
    }
    let Some(input) = args.input.clone() else {
        anyhow::bail!("missing input file; usage: holycc <file.HC> [options], `holycc repl` for the interactive shell, or `holycc editor` for the web editor");
    };
    // From here on `args.input` is known present; shadow with the path.
    let args = Args {
        input: Some(input),
        ..args
    };
    if !args.quiet {
        banner();
    }

    let overall = Instant::now();

    let source = stage(args.quiet, "read source", || {
        std::fs::read_to_string(args.input.as_ref().unwrap()).map_err(|e| {
            anyhow::anyhow!(
                "failed to read {}: {e}",
                args.input.as_ref().unwrap().display()
            )
        })
    })?;
    let line_count = holyc_compiler::preprocess::source_line_count(&source);
    let source = stage(args.quiet, "preprocess", || {
        holyc_compiler::preprocess::preprocess(&source)
    })?;

    if args.preprocess_only {
        if let Some(path) = &args.preprocess_output {
            std::fs::write(path, &source)
                .map_err(|e| anyhow::anyhow!("failed to write {}: {e}", path.display()))?;
            if !args.quiet {
                println!("Wrote preprocessed source to {}", path.display());
            }
        } else {
            print!("{source}");
        }
        return Ok(());
    }

    let toks = stage(args.quiet, "lex", || lexer::Lexer::new(&source).tokenize())?;
    let tok_count = toks.len();

    if args.emit_tokens {
        for (tok, line) in &toks {
            println!("{DIM}{line:>5}{RESET}  {tok:?}");
        }
        return Ok(());
    }

    let program = stage(args.quiet, "parse", || {
        parser::Parser::new(toks.clone()).parse_program()
    })?;

    if args.emit_ast {
        for item in &program {
            println!("{item:#?}");
        }
        return Ok(());
    }

    // Resolve `import "other.HC"` by recursively lexing/parsing the
    // referenced file (relative to the importing file's own directory) and
    // splicing its top-level items in. A visited-set guards against import
    // cycles and re-importing the same file twice.
    let base_dir = args
        .input
        .as_ref()
        .unwrap()
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_default();
    let mut visited = std::collections::HashSet::new();
    visited.insert(
        std::fs::canonicalize(args.input.as_ref().unwrap())
            .unwrap_or_else(|_| args.input.clone().unwrap()),
    );
    let program = stage(args.quiet, "resolve imports", || {
        imports::resolve_imports(program, &base_dir, &args.include_dirs, &mut visited)
    })?;

    stage(args.quiet, "semantic validation", || {
        semantic::validate(&program)
    })?;
    stage(args.quiet, "type check", || typecheck::validate(&program))?;

    if args.emit_cfg_dot {
        for item in &program {
            if let ast::TopLevel::Fn(f) = item {
                print!(
                    "{}",
                    holyc_compiler::cfg::ControlFlowGraph::from_function(f).to_dot(&f.name)
                );
            }
        }
        return Ok(());
    }

    if args.check {
        if !args.quiet {
            println!("\n{GREEN}{BOLD}✓ source is valid{RESET} {DIM}(syntax, imports and semantic rules checked; no binary generated){RESET}");
        } else {
            println!("Valid");
        }
        return Ok(());
    }

    let fn_count = program
        .iter()
        .filter(|t| matches!(t, ast::TopLevel::Fn(_)))
        .count();

    let ssa_on = args.ssa_opt || args.ssa_report;
    let gen_options = codegen::GenOptions {
        ssa_opt: ssa_on,
        debug: false,
    };
    let stage_label = if ssa_on {
        "ssa optimize + codegen"
    } else {
        "optimize + codegen"
    };
    let (c_source, ssa_report) = stage(args.quiet, stage_label, || {
        Ok(codegen::generate_with_options(&program, &gen_options))
    })?;
    if args.ssa_report {
        println!("ssa-report:");
        println!("  functions seen:          {}", ssa_report.functions_seen);
        println!("  straight-line runs:      {}", ssa_report.runs_considered);
        println!("  runs rewritten:          {}", ssa_report.runs_rewritten);
        println!(
            "  constants folded:        {}",
            ssa_report.stats.constants_folded
        );
        println!(
            "  copies propagated:       {}",
            ssa_report.stats.copies_propagated
        );
        println!(
            "  phis simplified:         {}",
            ssa_report.stats.phis_simplified
        );
        println!(
            "  common subexpressions:   {}",
            ssa_report.stats.common_subexpressions
        );
        println!(
            "  strength reduced:        {}",
            ssa_report.stats.strength_reduced
        );
        println!(
            "  dead instructions:       {}",
            ssa_report.stats.dead_instructions_removed
        );
    } else if args.ssa_opt && !args.quiet {
        println!(
            "  {DIM}ssa-opt: {} of {} straight-line runs rewritten across {} functions ({} folded, {} CSE, {} dead){RESET}",
            ssa_report.runs_rewritten, ssa_report.runs_considered, ssa_report.functions_seen,
            ssa_report.stats.constants_folded, ssa_report.stats.common_subexpressions, ssa_report.stats.dead_instructions_removed
        );
    }

    if let Some(report_path) = &args.build_report {
        let report = format!(
            "{{\n  \"holycc_version\": \"{}\",\n  \"input\": \"{}\",\n  \"backend\": \"gnu-c11\",\n  \"c_compiler\": \"{}\",\n  \"source_lines\": {},\n  \"tokens\": {},\n  \"functions\": {},\n  \"generated_c_bytes\": {}\n}}\n",
            env!("CARGO_PKG_VERSION"), json_escape(&args.input.as_ref().unwrap().display().to_string()),
            json_escape(&args.cc), line_count, tok_count, fn_count, c_source.len()
        );
        std::fs::write(report_path, report).map_err(|e| {
            anyhow::anyhow!(
                "failed to write build report {}: {e}",
                report_path.display()
            )
        })?;
    }

    let c_path = args.input.as_ref().unwrap().with_extension("gen.c");
    stage(args.quiet, "write generated C", || {
        std::fs::write(&c_path, &c_source).map_err(|e| anyhow::anyhow!("{e}"))
    })?;

    if !args.quiet {
        println!(
            "\n  {CYAN}{} lines → {} tokens → {} functions → {} bytes of C{RESET}\n",
            line_count,
            tok_count,
            fn_count,
            c_source.len()
        );
    }

    if args.emit_c_only {
        println!("Wrote generated C to {}", c_path.display());
        return Ok(());
    }

    let out_path = args.output.unwrap_or_else(|| {
        let stem = args.input.as_ref().unwrap().file_stem().unwrap_or_default();
        match (args.emit_asm, args.emit_obj) {
            (true, _) => PathBuf::from(stem).with_extension("s"),
            (_, true) => PathBuf::from(stem).with_extension("o"),
            _ => PathBuf::from(stem),
        }
    });

    if !matches!(args.opt_level.as_str(), "0" | "1" | "2" | "3" | "s" | "z") {
        anyhow::bail!(
            "invalid optimization level '{}'; use 0, 1, 2, 3, s, or z",
            args.opt_level
        );
    }
    let sanitizer = if let Some(value) = &args.sanitize {
        let parts: Vec<&str> = value.split(',').map(str::trim).collect();
        if parts.is_empty()
            || parts
                .iter()
                .any(|s| !matches!(*s, "address" | "undefined" | "leak" | "thread"))
        {
            anyhow::bail!(
                "unsupported sanitizer '{}'; supported: address, undefined, leak, thread",
                value
            );
        }
        let mut unique = std::collections::HashSet::new();
        if parts.iter().any(|part| !unique.insert(*part)) {
            anyhow::bail!("sanitizer list contains duplicates: '{}'", value);
        }
        Some(parts.join(","))
    } else {
        None
    };
    let mut command = Command::new(&args.cc);
    command.arg(&c_path);
    if args.emit_asm {
        command.arg("-S").arg("-o").arg(&out_path);
    } else if args.emit_obj {
        command.arg("-c").arg("-o").arg(&out_path);
    } else {
        command.arg("-o").arg(&out_path);
    }
    command.arg(format!("-O{}", args.opt_level));
    if args.debug {
        command.arg("-g");
    }
    if let Some(sanitizer) = &sanitizer {
        command.arg(format!("-fsanitize={sanitizer}"));
        if !args.emit_asm && !args.emit_obj {
            command.arg("-fno-omit-frame-pointer");
        }
    }
    if !args.emit_asm && !args.emit_obj {
        command.arg("-lm");
        if c_source.contains("holycc_spawn(") || c_source.contains("holycc_lock_acquire(") {
            command.arg("-pthread");
        }
        for lib in &args.link_libs {
            if lib.is_empty()
                || !lib
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
            {
                anyhow::bail!("invalid library name '{lib}'");
            }
            command.arg(format!("-l{lib}"));
        }
    }
    for arg in &args.cc_args {
        command.arg(arg);
    }

    let cache_path = {
        let mut name = out_path.as_os_str().to_owned();
        name.push(".holycc-cache");
        PathBuf::from(name)
    };
    let cache_key = if args.cache {
        // FNV-1a over the generated C plus every flag that affects the artifact.
        let mut h: u64 = 0xcbf29ce484222325;
        let mut feed = |bytes: &[u8]| {
            for b in bytes.iter().chain(&[0xffu8]) {
                h = (h ^ *b as u64).wrapping_mul(0x100000001b3);
            }
        };
        feed(c_source.as_bytes());
        for part in command.get_args() {
            // the temporary .c path differs per input; its content is already hashed
            if part != c_path.as_os_str() {
                feed(part.as_encoded_bytes());
            }
        }
        feed(args.cc.as_bytes());
        Some(format!("{h:016x}"))
    } else {
        None
    };
    if let Some(key) = &cache_key {
        if out_path.exists()
            && std::fs::read_to_string(&cache_path)
                .map(|v| v.trim() == key)
                .unwrap_or(false)
        {
            if !args.keep_c {
                let _ = std::fs::remove_file(&c_path);
            }
            println!("Up to date {} (cache hit)", out_path.display());
            return Ok(());
        }
    }

    let status = stage(args.quiet, &format!("invoke {}", args.cc), || {
        command
            .status()
            .map_err(|e| anyhow::anyhow!("failed to invoke C compiler '{}': {e}", args.cc))
    })?;

    if !args.keep_c {
        let _ = std::fs::remove_file(&c_path);
    }

    if !status.success() {
        anyhow::bail!("C compiler failed with status {status}");
    }
    if let Some(key) = &cache_key {
        let _ = std::fs::write(&cache_path, key);
    }

    let artifact_kind = if args.emit_asm {
        "assembly"
    } else if args.emit_obj {
        "object file"
    } else {
        "binary"
    };
    if !args.quiet {
        let total_ms = overall.elapsed().as_secs_f64() * 1000.0;
        println!(
            "\n{GREEN}{BOLD}✓ built {artifact_kind} {}{RESET} {DIM}in {:.2} ms total{RESET}",
            out_path.display(),
            total_ms
        );
    } else {
        println!("Built {artifact_kind} {}", out_path.display());
    }

    if args.run {
        if !args.quiet {
            println!("{DIM}── running {} ──{RESET}", out_path.display());
        }
        let abs_out = if out_path.is_absolute() {
            out_path.clone()
        } else {
            std::env::current_dir()?.join(&out_path)
        };
        let run_status = Command::new(&abs_out)
            .status()
            .map_err(|e| anyhow::anyhow!("failed to run {}: {e}", abs_out.display()))?;
        if !args.quiet {
            println!(
                "{DIM}── exited with status {} ──{RESET}",
                run_status.code().unwrap_or(-1)
            );
        }
        if !run_status.success() {
            std::process::exit(run_status.code().unwrap_or(1));
        }
    }
    Ok(())
}

/// Escape a string for safe inclusion in a JSON string value.
fn json_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}
