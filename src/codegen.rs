//! Code generator: walks the AST and emits C using GNU extensions, which is
//! then compiled with the system's gcc/clang to produce a native binary.

use crate::ast::*;
use crate::optimize;
use crate::runtime;
use crate::ssa_opt::SsaPassReport;
use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt::Write;

/// One lexical scope: (name, type) pairs in declaration order. The type is
/// `None` for arrays, which debugger snapshots skip.
type LocalScope = Vec<(String, Option<Type>)>;

thread_local! {
    /// fn name -> default-argument expressions per parameter (for HolyC default args).
    static FN_DEFAULTS: RefCell<HashMap<String, Vec<Option<Expr>>>> = RefCell::new(HashMap::new());
    /// User function name -> parameter types (Spawn trampolines, paren-less calls).
    static FN_PARAMS: RefCell<HashMap<String, Vec<Type>>> = RefCell::new(HashMap::new());
    /// Global variable names (a bare `Name;` statement is only a paren-less
    /// call when the name is a function, not a variable).
    static GLOBALS: RefCell<std::collections::HashSet<String>> =
        RefCell::new(std::collections::HashSet::new());
    /// Lexical local scopes of the function currently being emitted.
    static LOCAL_SCOPES: RefCell<Vec<LocalScope>> =
        const { RefCell::new(Vec::new()) };
    /// Debugger instrumentation on/off for this generation.
    static DEBUG: RefCell<bool> = const { RefCell::new(false) };
    /// Class name -> declaration, for flattening inherited fields.
    static CLASSES: RefCell<HashMap<String, ClassDecl>> = RefCell::new(HashMap::new());
    /// Enclosing try/loop/switch frames, so `return`/`break`/`continue`/`goto`
    /// can pop exception handlers they jump across.
    static FRAMES: RefCell<Vec<Frame>> = const { RefCell::new(Vec::new()) };
    static TRY_COUNTER: RefCell<usize> = const { RefCell::new(0) };
}

#[derive(Clone)]
enum Frame {
    Try(String),
    Loop,
    Switch,
    Lock,
}

fn is_local(name: &str) -> bool {
    LOCAL_SCOPES.with(|scopes| {
        scopes
            .borrow()
            .iter()
            .any(|s| s.iter().any(|(n, _)| n == name))
    })
}

fn debug_enabled() -> bool {
    DEBUG.with(|d| *d.borrow())
}

fn is_global(name: &str) -> bool {
    GLOBALS.with(|g| g.borrow().contains(name))
}

fn is_user_fn(name: &str) -> bool {
    FN_PARAMS.with(|m| m.borrow().contains_key(name))
}

/// C statements that unwind every try handler / `lock` the upcoming jump
/// crosses. `stop_at_loop`/`stop_at_switch` limit unwinding to frames
/// entered inside the innermost loop/switch (for break/continue);
/// return/goto unwind all.
fn handler_pops(stop_at_loop: bool, stop_at_switch: bool) -> String {
    FRAMES.with(|frames| {
        let frames = frames.borrow();
        let mut pops = String::new();
        for frame in frames.iter().rev() {
            match frame {
                Frame::Try(var) => {
                    pops.push_str(&format!("holycc_except_top = {var}.prev; "));
                }
                Frame::Lock => pops.push_str("holycc_lock_release(); "),
                Frame::Loop if stop_at_loop => break,
                Frame::Switch if stop_at_switch => break,
                _ => {}
            }
        }
        pops
    })
}

/// Unlocks a `throw` must perform: only `lock`s entered *inside* the
/// innermost enclosing `try` (the catch for that try sits outside them).
/// Locks outside the try stay held while its catch runs, matching the
/// lexical nesting. With no enclosing try, every lock is released.
fn throw_unlocks() -> String {
    FRAMES.with(|frames| {
        let frames = frames.borrow();
        let mut pops = String::new();
        for frame in frames.iter().rev() {
            match frame {
                Frame::Try(_) => break,
                Frame::Lock => pops.push_str("holycc_lock_release(); "),
                _ => {}
            }
        }
        pops
    })
}

/// Code generation switches. The default matches plain `generate`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GenOptions {
    /// Run the opt-in SSA scalar optimizer over straight-line `I64` code.
    pub ssa_opt: bool,
    /// Debugger instrumentation: before each statement, snapshot in-scope
    /// locals/params via `holycc_dbg_var*` and call `holycc_dbg_hit(line)`
    /// with the HolyC source line. Off = byte-identical to plain codegen.
    pub debug: bool,
}

fn collect_decl_names(stmts: &[Stmt], names: &mut std::collections::BTreeSet<String>) {
    for st in stmts {
        match &st.kind {
            StmtKind::VarDecl { name, .. } => {
                names.insert(name.clone());
            }
            StmtKind::If {
                then_branch,
                else_branch,
                ..
            } => {
                collect_decl_names(then_branch, names);
                if let Some(b) = else_branch {
                    collect_decl_names(b, names);
                }
            }
            StmtKind::While { body, .. }
            | StmtKind::DoWhile { body, .. }
            | StmtKind::Block(body)
            | StmtKind::Lock(body) => collect_decl_names(body, names),
            StmtKind::For { init, body, .. } => {
                if let Some(i) = init {
                    collect_decl_names(std::slice::from_ref(i.as_ref()), names);
                }
                collect_decl_names(body, names);
            }
            StmtKind::Switch { cases, .. } => {
                for (_, body) in cases {
                    collect_decl_names(body, names);
                }
            }
            StmtKind::Try { body, catch_body } => {
                collect_decl_names(body, names);
                collect_decl_names(catch_body, names);
            }
            _ => {}
        }
    }
}

/// True if the embedded runtime header has `#define name` (object- or function-like).
fn runtime_defines_macro(name: &str) -> bool {
    runtime::PRELUDE.lines().any(|l| {
        l.trim_start().strip_prefix("#define").is_some_and(|rest| {
            let rest = rest.trim_start();
            rest.strip_prefix(name)
                .is_some_and(|t| !t.starts_with(|c: char| c.is_alphanumeric() || c == '_'))
        })
    })
}

pub fn generate(program: &[TopLevel]) -> String {
    generate_with_options(program, &GenOptions::default()).0
}

pub fn generate_with_options(
    program: &[TopLevel],
    options: &GenOptions,
) -> (String, SsaPassReport) {
    let program = optimize::fold_constants_program(program.to_vec());
    let (program, ssa_report) = if options.ssa_opt {
        crate::ssa_opt::optimize_program(program)
    } else {
        (program, SsaPassReport::default())
    };
    let program = &program;

    FN_DEFAULTS.with(|m| {
        let mut m = m.borrow_mut();
        m.clear();
        for item in program {
            if let TopLevel::Fn(f) = item {
                let defs: Vec<Option<Expr>> = f.params.iter().map(|p| p.default.clone()).collect();
                if defs.iter().any(|d| d.is_some()) || !m.contains_key(&f.name) {
                    m.insert(f.name.clone(), defs);
                }
            }
        }
    });
    FN_PARAMS.with(|m| {
        let mut m = m.borrow_mut();
        m.clear();
        for item in program {
            if let TopLevel::Fn(f) = item {
                m.entry(f.name.clone())
                    .or_insert_with(|| f.params.iter().map(|p| p.ty.clone()).collect());
            }
        }
    });
    GLOBALS.with(|g| {
        let mut g = g.borrow_mut();
        g.clear();
        for item in program {
            if let TopLevel::Global { name, .. } = item {
                g.insert(name.clone());
            }
        }
    });
    LOCAL_SCOPES.with(|scopes| scopes.borrow_mut().clear());
    FRAMES.with(|frames| frames.borrow_mut().clear());
    TRY_COUNTER.with(|c| *c.borrow_mut() = 0);
    DEBUG.with(|d| *d.borrow_mut() = options.debug);
    CLASSES.with(|m| {
        let mut m = m.borrow_mut();
        m.clear();
        for item in program {
            if let TopLevel::Class(c) = item {
                m.entry(c.name.clone()).or_insert_with(|| c.clone());
            }
        }
    });

    let mut out = String::new();
    out.push_str("/* Generated by holycc - do not edit directly */\n");
    out.push_str("#include <stdio.h>\n#include <stdlib.h>\n#include <string.h>\n#include <stdint.h>\n#include <stdbool.h>\n\n");
    // HolyC's signature type names, as aliases over <stdint.h> types, so the
    // runtime shim macros below (and user code) can use I64/U32/etc. as if
    // this were real HolyC.
    out.push_str(
        "typedef uint8_t  U8;  typedef uint16_t U16; typedef uint32_t U32; typedef uint64_t U64;\n\
         typedef int8_t   I8;  typedef int16_t  I16; typedef int32_t  I32; typedef int64_t  I64;\n\
         typedef double F64;\n\n",
    );
    out.push_str(runtime::PRELUDE);
    out.push('\n');
    // User identifiers (functions, globals, classes, fields, parameters, locals)
    // may reuse the name of a runtime helper macro (e.g. `Swap`). Drop the macro
    // so the user's definition and uses are not macro-expanded.
    let mut names = std::collections::BTreeSet::new();
    for item in program {
        match item {
            TopLevel::Fn(f) => {
                names.insert(f.name.clone());
                names.extend(f.params.iter().map(|p| p.name.clone()));
                collect_decl_names(&f.body, &mut names);
            }
            TopLevel::Class(c) => {
                names.insert(c.name.clone());
                names.extend(c.fields.iter().map(|f| f.name.clone()));
            }
            TopLevel::Global { name, .. } => {
                names.insert(name.clone());
            }
            TopLevel::Import(_) => {}
        }
    }
    for name in &names {
        if runtime_defines_macro(name) {
            writeln!(out, "#undef {name}").unwrap();
        }
    }

    if program_contains_lock(program) {
        // `lock { ... }`: one global recursive mutex. The `holycc_lock`
        // marker (in `holycc_lock_acquire(`) is what the CLI/editor scan
        // for to add `-pthread`, alongside `holycc_spawn(`.
        out.push_str(
            "#include <pthread.h>\n\
             static pthread_mutex_t holycc_stmt_lock_mutex;\n\
             static pthread_once_t holycc_stmt_lock_once = PTHREAD_ONCE_INIT;\n\
             static void holycc_stmt_lock_init(void) {\n\
             \x20   pthread_mutexattr_t holycc_attr;\n\
             \x20   pthread_mutexattr_init(&holycc_attr);\n\
             \x20   pthread_mutexattr_settype(&holycc_attr, PTHREAD_MUTEX_RECURSIVE);\n\
             \x20   pthread_mutex_init(&holycc_stmt_lock_mutex, &holycc_attr);\n\
             \x20   pthread_mutexattr_destroy(&holycc_attr);\n\
             }\n\
             static void holycc_lock_acquire(void) { /* holycc_lock */\n\
             \x20   pthread_once(&holycc_stmt_lock_once, holycc_stmt_lock_init);\n\
             \x20   pthread_mutex_lock(&holycc_stmt_lock_mutex);\n\
             }\n\
             static void holycc_lock_release(void) {\n\
             \x20   pthread_mutex_unlock(&holycc_stmt_lock_mutex);\n\
             }\n\n",
        );
    }
    if options.debug {
        // Debugger hooks, implemented by the runtime header. Declare any
        // the header does not already provide so debug C always compiles.
        for (name, proto) in [
            (
                "holycc_dbg_var",
                "void holycc_dbg_var(const char *name, long long value);",
            ),
            (
                "holycc_dbg_var_f",
                "void holycc_dbg_var_f(const char *name, double value);",
            ),
            (
                "holycc_dbg_var_s",
                "void holycc_dbg_var_s(const char *name, const char *value);",
            ),
            ("holycc_dbg_hit", "void holycc_dbg_hit(long long line);"),
        ] {
            if !runtime::PRELUDE.contains(name) {
                writeln!(out, "{proto}").unwrap();
            }
        }
        out.push('\n');
    }

    // Declare all named aggregate types before function prototypes. This lets
    // a function signature mention a class declared later in the HolyC file.
    for item in program {
        if let TopLevel::Class(c) = item {
            let kw = if c.is_union { "union" } else { "struct" };
            writeln!(out, "typedef {} {} {};", kw, c.name, c.name).unwrap();
        }
    }
    out.push('\n');

    // Emit aggregate definitions before globals and functions so ordinary
    // by-value variables can use classes declared anywhere in the source.
    for item in program {
        if let TopLevel::Class(c) = item {
            emit_class(&mut out, c);
        }
    }

    // Forward-declare every function so HolyC's "no prototypes needed" rule
    // (functions may be called before their textual definition) works in C.
    for item in program {
        if let TopLevel::Fn(f) = item {
            if !f.is_extern || f.body.is_empty() {
                writeln!(out, "{};", fn_signature(f)).unwrap();
            }
        }
    }
    out.push('\n');

    // One pthread trampoline per Spawn target.
    for target in spawn_targets(program) {
        let params = FN_PARAMS.with(|m| m.borrow().get(&target).cloned().unwrap_or_default());
        writeln!(
            out,
            "static void *holycc_spawn_trampoline_{target}(void *holycc_arg) {{"
        )
        .unwrap();
        match params.first() {
            Some(ty) => {
                writeln!(out, "    {target}(({}) (intptr_t)holycc_arg);", c_type(ty)).unwrap()
            }
            None => {
                writeln!(out, "    (void)holycc_arg;").unwrap();
                writeln!(out, "    {target}();").unwrap();
            }
        }
        out.push_str("    return NULL;\n}\n\n");
    }

    for item in program {
        match item {
            TopLevel::Class(_) => { /* definitions were emitted in the prepass */ }
            TopLevel::Global {
                ty,
                name,
                array_len,
                init,
            } => {
                write!(out, "{} {}", c_type(ty), name).unwrap();
                if let Some(n) = array_len {
                    write!(out, "[{}]", n).unwrap();
                }
                if let Some(e) = init {
                    write!(out, " = {}", emit_expr(e)).unwrap();
                }
                out.push_str(";\n");
            }
            TopLevel::Import(_) => { /* no-op: single translation unit */ }
            TopLevel::Fn(f) => {
                if f.is_extern && f.body.is_empty() {
                    continue;
                }
                emit_fn(&mut out, f);
            }
        }
    }
    (out, ssa_report)
}

/// True if any function body contains a `lock` statement.
fn program_contains_lock(program: &[TopLevel]) -> bool {
    fn scan(stmts: &[Stmt]) -> bool {
        stmts.iter().any(|st| match &st.kind {
            StmtKind::Lock(_) => true,
            StmtKind::If {
                then_branch,
                else_branch,
                ..
            } => scan(then_branch) || else_branch.as_deref().is_some_and(scan),
            StmtKind::While { body, .. }
            | StmtKind::DoWhile { body, .. }
            | StmtKind::Block(body) => scan(body),
            StmtKind::For { init, body, .. } => {
                init.as_deref()
                    .is_some_and(|i| scan(std::slice::from_ref(i)))
                    || scan(body)
            }
            StmtKind::Switch { cases, .. } => cases.iter().any(|(_, b)| scan(b)),
            StmtKind::Try { body, catch_body } => scan(body) || scan(catch_body),
            _ => false,
        })
    }
    program.iter().any(|item| match item {
        TopLevel::Fn(f) => scan(&f.body),
        _ => false,
    })
}

/// Every user function named by a `Spawn(...)` anywhere in the program.
fn spawn_targets(program: &[TopLevel]) -> std::collections::BTreeSet<String> {
    fn scan_expr(e: &Expr, out: &mut std::collections::BTreeSet<String>) {
        match e {
            ExprKind::Spawn(name, arg) => {
                out.insert(name.clone());
                if let Some(a) = arg {
                    scan_expr(a, out);
                }
            }
            ExprKind::Unary(_, a)
            | ExprKind::PostIncDec(a, _)
            | ExprKind::AddrOf(a)
            | ExprKind::Deref(a)
            | ExprKind::Field(a, _)
            | ExprKind::ArrowField(a, _)
            | ExprKind::Cast(_, a)
            | ExprKind::SizeOfExpr(a) => scan_expr(a, out),
            ExprKind::Binary(_, a, b)
            | ExprKind::Assign(a, b)
            | ExprKind::CompoundAssign(_, a, b)
            | ExprKind::Index(a, b) => {
                scan_expr(a, out);
                scan_expr(b, out);
            }
            ExprKind::Ternary(a, b, c) => {
                scan_expr(a, out);
                scan_expr(b, out);
                scan_expr(c, out);
            }
            ExprKind::Call(_, args) => {
                for a in args {
                    scan_expr(a, out);
                }
            }
            _ => {}
        }
    }
    fn scan_stmts(stmts: &[Stmt], out: &mut std::collections::BTreeSet<String>) {
        for st in stmts {
            match &st.kind {
                StmtKind::ExprStmt(e) | StmtKind::Return(Some(e)) => scan_expr(e, out),
                StmtKind::VarDecl { init: Some(e), .. } => scan_expr(e, out),
                StmtKind::If {
                    cond,
                    then_branch,
                    else_branch,
                } => {
                    scan_expr(cond, out);
                    scan_stmts(then_branch, out);
                    if let Some(b) = else_branch {
                        scan_stmts(b, out);
                    }
                }
                StmtKind::While { cond, body } => {
                    scan_expr(cond, out);
                    scan_stmts(body, out);
                }
                StmtKind::DoWhile { body, cond } => {
                    scan_stmts(body, out);
                    scan_expr(cond, out);
                }
                StmtKind::For {
                    init,
                    cond,
                    step,
                    body,
                } => {
                    if let Some(i) = init {
                        scan_stmts(std::slice::from_ref(i.as_ref()), out);
                    }
                    if let Some(c) = cond {
                        scan_expr(c, out);
                    }
                    if let Some(st) = step {
                        scan_expr(st, out);
                    }
                    scan_stmts(body, out);
                }
                StmtKind::Block(body) | StmtKind::Lock(body) => scan_stmts(body, out),
                StmtKind::Switch { subject, cases } => {
                    scan_expr(subject, out);
                    for (_, body) in cases {
                        scan_stmts(body, out);
                    }
                }
                StmtKind::Try { body, catch_body } => {
                    scan_stmts(body, out);
                    scan_stmts(catch_body, out);
                }
                StmtKind::Throw(Some(e)) => scan_expr(e, out),
                _ => {}
            }
        }
    }
    let mut out = std::collections::BTreeSet::new();
    for item in program {
        match item {
            TopLevel::Fn(f) => {
                for p in &f.params {
                    if let Some(d) = &p.default {
                        scan_expr(d, &mut out);
                    }
                }
                scan_stmts(&f.body, &mut out);
            }
            TopLevel::Global { init: Some(e), .. } => scan_expr(e, &mut out),
            _ => {}
        }
    }
    out
}

fn fn_signature(f: &FnDecl) -> String {
    let params: Vec<String> = f
        .params
        .iter()
        .map(|p| format!("{} {}", c_type(&p.ty), p.name))
        .collect();
    let params_str = if params.is_empty() {
        "void".to_string()
    } else {
        params.join(", ")
    };
    format!("{} {}({})", c_type(&f.ret), f.name, params_str)
}

fn emit_fn(out: &mut String, f: &FnDecl) {
    writeln!(out, "{} {{", fn_signature(f)).unwrap();
    LOCAL_SCOPES.with(|scopes| {
        scopes.borrow_mut().push(
            f.params
                .iter()
                .map(|p| (p.name.clone(), Some(p.ty.clone())))
                .collect(),
        )
    });
    for s in &f.body {
        emit_stmt(out, s, 1);
    }
    LOCAL_SCOPES.with(|scopes| {
        scopes.borrow_mut().pop();
    });
    out.push_str("}\n\n");
}

/// Emit a nested statement list inside its own lexical scope.
fn emit_scoped(out: &mut String, stmts: &[Stmt], level: usize) {
    LOCAL_SCOPES.with(|scopes| scopes.borrow_mut().push(Default::default()));
    for st in stmts {
        emit_stmt(out, st, level);
    }
    LOCAL_SCOPES.with(|scopes| {
        scopes.borrow_mut().pop();
    });
}

/// All fields of a class with ancestors flattened in front (root first),
/// so the parent layout is a prefix of the child. Cycle-safe: semantic
/// validation rejects cycles, but codegen also stands alone in tests.
fn flattened_fields(c: &ClassDecl) -> Vec<Field> {
    fn collect(c: &ClassDecl, seen: &mut std::collections::HashSet<String>, out: &mut Vec<Field>) {
        if !seen.insert(c.name.clone()) {
            return;
        }
        if let Some(parent) = &c.parent {
            let parent_decl = CLASSES.with(|m| m.borrow().get(parent).cloned());
            if let Some(parent_decl) = parent_decl {
                collect(&parent_decl, seen, out);
            }
        }
        out.extend(c.fields.iter().cloned());
    }
    let mut fields = Vec::new();
    collect(c, &mut std::collections::HashSet::new(), &mut fields);
    fields
}

fn emit_class(out: &mut String, c: &ClassDecl) {
    let kw = if c.is_union { "union" } else { "struct" };
    writeln!(out, "{} {} {{", kw, c.name).unwrap();
    for field in &flattened_fields(c) {
        write!(out, "    {} {}", c_type(&field.ty), field.name).unwrap();
        if let Some(n) = field.array_len {
            write!(out, "[{}]", n).unwrap();
        }
        out.push_str(";\n");
    }
    out.push_str("};\n\n");
}

fn indent(out: &mut String, level: usize) {
    for _ in 0..level {
        out.push_str("    ");
    }
}

/// Debugger prologue for one statement: snapshot every in-scope
/// local/parameter (innermost declaration wins on shadowing), then report
/// the HolyC source line. Aggregates and arrays are skipped.
fn emit_debug_prologue(out: &mut String, line: u32, level: usize) {
    let mut vars: Vec<(String, Option<Type>)> = Vec::new();
    LOCAL_SCOPES.with(|scopes| {
        for scope in scopes.borrow().iter() {
            for (name, ty) in scope {
                if let Some(slot) = vars.iter_mut().find(|(n, _)| n == name) {
                    slot.1 = ty.clone();
                } else {
                    vars.push((name.clone(), ty.clone()));
                }
            }
        }
    });
    for (name, ty) in &vars {
        let call = match ty {
            Some(Type::F64) => Some(format!("holycc_dbg_var_f(\"{name}\", (double)({name}));")),
            Some(Type::Ptr(inner)) if matches!(**inner, Type::U8 | Type::I8) => Some(format!(
                "holycc_dbg_var_s(\"{name}\", (const char *)({name}));"
            )),
            Some(Type::Ptr(_)) => Some(format!(
                "holycc_dbg_var(\"{name}\", (long long)(intptr_t)({name}));"
            )),
            Some(
                Type::U8
                | Type::U16
                | Type::U32
                | Type::U64
                | Type::I8
                | Type::I16
                | Type::I32
                | Type::I64
                | Type::Bool,
            ) => Some(format!("holycc_dbg_var(\"{name}\", (long long)({name}));")),
            _ => None,
        };
        if let Some(call) = call {
            indent(out, level);
            writeln!(out, "{call}").unwrap();
        }
    }
    indent(out, level);
    writeln!(out, "holycc_dbg_hit({line});").unwrap();
}

fn emit_stmt(out: &mut String, s: &Stmt, level: usize) {
    if debug_enabled() && s.line > 0 {
        emit_debug_prologue(out, s.line, level);
    }
    indent(out, level);
    match &s.kind {
        StmtKind::ExprStmt(e) => {
            // HolyC shell style: a bare `Foo;` calls Foo when Foo is a user
            // function (semantic checks it needs no arguments) and is not
            // shadowed by a local or global variable.
            if let ExprKind::Ident(name) = e {
                if is_user_fn(name) && !is_local(name) && !is_global(name) {
                    writeln!(
                        out,
                        "{};",
                        emit_expr(&ExprKind::Call(name.clone(), Vec::new()))
                    )
                    .unwrap();
                    return;
                }
            }
            writeln!(out, "{};", emit_expr(e)).unwrap();
        }
        StmtKind::VarDecl {
            ty,
            name,
            array_len,
            init,
        } => {
            LOCAL_SCOPES.with(|scopes| {
                if let Some(top) = scopes.borrow_mut().last_mut() {
                    top.push((
                        name.clone(),
                        if array_len.is_some() {
                            None
                        } else {
                            Some(ty.clone())
                        },
                    ));
                }
            });
            write!(out, "{} {}", c_type(ty), name).unwrap();
            if let Some(n) = array_len {
                write!(out, "[{}]", n).unwrap();
            }
            if let Some(e) = init {
                write!(out, " = {}", emit_expr(e)).unwrap();
            } else if debug_enabled() && array_len.is_none() {
                // Deterministic snapshots: debug builds zero-init locals
                // instead of reporting uninitialized garbage.
                match ty {
                    Type::Named(_) => out.push_str(" = {0}"),
                    Type::U0 | Type::I0 => {}
                    _ => out.push_str(" = 0"),
                }
            }
            out.push_str(";\n");
        }
        StmtKind::If {
            cond,
            then_branch,
            else_branch,
        } => {
            writeln!(out, "if ({}) {{", emit_expr(cond)).unwrap();
            emit_scoped(out, then_branch, level + 1);
            indent(out, level);
            if let Some(eb) = else_branch {
                out.push_str("} else {\n");
                emit_scoped(out, eb, level + 1);
                indent(out, level);
                out.push_str("}\n");
            } else {
                out.push_str("}\n");
            }
        }
        StmtKind::While { cond, body } => {
            writeln!(out, "while ({}) {{", emit_expr(cond)).unwrap();
            FRAMES.with(|f| f.borrow_mut().push(Frame::Loop));
            emit_scoped(out, body, level + 1);
            FRAMES.with(|f| {
                f.borrow_mut().pop();
            });
            indent(out, level);
            out.push_str("}\n");
        }
        StmtKind::DoWhile { body, cond } => {
            out.push_str("do {\n");
            FRAMES.with(|f| f.borrow_mut().push(Frame::Loop));
            emit_scoped(out, body, level + 1);
            FRAMES.with(|f| {
                f.borrow_mut().pop();
            });
            indent(out, level);
            writeln!(out, "}} while ({});", emit_expr(cond)).unwrap();
        }
        StmtKind::For {
            init,
            cond,
            step,
            body,
        } => {
            LOCAL_SCOPES.with(|scopes| scopes.borrow_mut().push(Default::default()));
            if let Some(init) = init {
                if let StmtKind::VarDecl {
                    ty,
                    name,
                    array_len,
                    ..
                } = &init.kind
                {
                    LOCAL_SCOPES.with(|scopes| {
                        if let Some(top) = scopes.borrow_mut().last_mut() {
                            top.push((
                                name.clone(),
                                if array_len.is_some() {
                                    None
                                } else {
                                    Some(ty.clone())
                                },
                            ));
                        }
                    });
                }
            }
            let init_s = init
                .as_ref()
                .map(|s| emit_stmt_inline(s))
                .unwrap_or_default();
            let cond_s = cond.as_ref().map(emit_expr).unwrap_or_default();
            let step_s = step.as_ref().map(emit_expr).unwrap_or_default();
            writeln!(out, "for ({}; {}; {}) {{", init_s, cond_s, step_s).unwrap();
            FRAMES.with(|f| f.borrow_mut().push(Frame::Loop));
            emit_scoped(out, body, level + 1);
            FRAMES.with(|f| {
                f.borrow_mut().pop();
            });
            indent(out, level);
            out.push_str("}\n");
            LOCAL_SCOPES.with(|scopes| {
                scopes.borrow_mut().pop();
            });
        }
        StmtKind::Return(val) => {
            let pops = handler_pops(false, false);
            match val {
                // Evaluate the value while handlers are still installed (it
                // may throw), then pop them on the way out.
                Some(e) if !pops.is_empty() => {
                    let n = TRY_COUNTER.with(|c| {
                        let mut c = c.borrow_mut();
                        *c += 1;
                        *c
                    });
                    writeln!(
                        out,
                        "{{ __typeof__({0}) holycc_ret_{n} = {0}; {pops}return holycc_ret_{n}; }}",
                        emit_expr(e)
                    )
                    .unwrap();
                }
                Some(e) => writeln!(out, "return {};", emit_expr(e)).unwrap(),
                None => writeln!(out, "{pops}return;").unwrap(),
            }
        }
        StmtKind::Break => {
            writeln!(out, "{}break;", handler_pops(true, true)).unwrap();
        }
        StmtKind::Continue => {
            writeln!(out, "{}continue;", handler_pops(true, false)).unwrap();
        }
        StmtKind::Goto(name) => {
            // Conservative: pop every handler in this function. Jumping
            // *into* a try body from outside is therefore not supported.
            writeln!(out, "{}goto {};", handler_pops(false, false), name).unwrap();
        }
        StmtKind::Label(name) => {
            writeln!(out, "{}: ;", name).unwrap();
        }
        StmtKind::Block(stmts) => {
            out.push_str("{\n");
            emit_scoped(out, stmts, level + 1);
            indent(out, level);
            out.push_str("}\n");
        }
        StmtKind::Switch { subject, cases } => {
            writeln!(out, "switch ({}) {{", emit_expr(subject)).unwrap();
            FRAMES.with(|f| f.borrow_mut().push(Frame::Switch));
            LOCAL_SCOPES.with(|scopes| scopes.borrow_mut().push(Default::default()));
            // Like C and HolyC, cases fall through unless the body ends in `break`.
            // The empty statement after the label keeps a following declaration legal.
            let mut index = 0;
            while index < cases.len() {
                let (label, body) = &cases[index];
                indent(out, level);
                match label {
                    Some(start) => {
                        let mut end = *start;
                        while index + 1 < cases.len() {
                            match &cases[index + 1] {
                                (Some(next), next_body)
                                    if end.checked_add(1) == Some(*next) && next_body == body =>
                                {
                                    end = *next;
                                    index += 1;
                                }
                                _ => break,
                            }
                        }
                        if end == *start {
                            writeln!(out, "case {}: ;", start).unwrap();
                        } else {
                            writeln!(out, "case {} ... {}: ;", start, end).unwrap();
                        }
                    }
                    None => writeln!(out, "default: ;").unwrap(),
                }
                for st in body {
                    emit_stmt(out, st, level + 1);
                }
                index += 1;
            }
            indent(out, level);
            out.push_str("}\n");
            LOCAL_SCOPES.with(|scopes| {
                scopes.borrow_mut().pop();
            });
            FRAMES.with(|f| {
                f.borrow_mut().pop();
            });
        }
        StmtKind::Try { body, catch_body } => {
            let n = TRY_COUNTER.with(|c| {
                let mut c = c.borrow_mut();
                *c += 1;
                *c
            });
            let var = format!("holycc_ex_{n}");
            writeln!(out, "{{").unwrap();
            indent(out, level + 1);
            writeln!(out, "HolyCCExcept {var};").unwrap();
            indent(out, level + 1);
            writeln!(out, "{var}.prev = holycc_except_top;").unwrap();
            indent(out, level + 1);
            writeln!(out, "holycc_except_top = &{var};").unwrap();
            indent(out, level + 1);
            writeln!(out, "if (setjmp({var}.buf) == 0) {{").unwrap();
            FRAMES.with(|f| f.borrow_mut().push(Frame::Try(var.clone())));
            emit_scoped(out, body, level + 2);
            FRAMES.with(|f| {
                f.borrow_mut().pop();
            });
            indent(out, level + 2);
            writeln!(out, "holycc_except_top = {var}.prev;").unwrap();
            indent(out, level + 1);
            writeln!(out, "}} else {{").unwrap();
            indent(out, level + 2);
            writeln!(out, "holycc_except_top = {var}.prev;").unwrap();
            indent(out, level + 2);
            writeln!(out, "{{").unwrap();
            indent(out, level + 3);
            writeln!(out, "I64 except_argv = holycc_except_value;").unwrap();
            // except_argv is a real local in the catch scope.
            LOCAL_SCOPES.with(|scopes| {
                scopes
                    .borrow_mut()
                    .push(vec![("except_argv".to_string(), Some(Type::I64))])
            });
            for st in catch_body {
                emit_stmt(out, st, level + 3);
            }
            LOCAL_SCOPES.with(|scopes| {
                scopes.borrow_mut().pop();
            });
            indent(out, level + 2);
            writeln!(out, "}}").unwrap();
            indent(out, level + 1);
            writeln!(out, "}}").unwrap();
            indent(out, level);
            writeln!(out, "}}").unwrap();
        }
        StmtKind::Throw(value) => {
            let unlocks = throw_unlocks();
            match value {
                Some(e) => writeln!(
                    out,
                    "{unlocks}holycc_throw((I64)(intptr_t)({}));",
                    emit_expr(e)
                )
                .unwrap(),
                None => writeln!(out, "{unlocks}holycc_throw(holycc_except_value);").unwrap(),
            }
        }
        StmtKind::Lock(body) => {
            out.push_str("{ holycc_lock_acquire(); /* holycc_lock */\n");
            FRAMES.with(|f| f.borrow_mut().push(Frame::Lock));
            emit_scoped(out, body, level + 1);
            FRAMES.with(|f| {
                f.borrow_mut().pop();
            });
            indent(out, level + 1);
            out.push_str("holycc_lock_release();\n");
            indent(out, level);
            out.push_str("}\n");
        }
        StmtKind::Asm(parts) => {
            // GNU inline-asm passthrough on the architectures TempleOS
            // people actually run; a no-op elsewhere so programs still build.
            out.push_str("#if defined(__x86_64__) || defined(__aarch64__)\n");
            for part in parts {
                indent(out, level);
                writeln!(out, "__asm__ volatile(\"{}\");", escape_c_string(part)).unwrap();
            }
            indent(out, level);
            out.push_str("#endif\n");
        }
    }
}

/// Used for the init-clause of a `for` loop, which must render as a
/// semicolon-free fragment rather than a full indented statement.
fn emit_stmt_inline(s: &Stmt) -> String {
    match &s.kind {
        StmtKind::VarDecl {
            ty,
            name,
            array_len,
            init,
        } => {
            let mut s = format!("{} {}", c_type(ty), name);
            if let Some(n) = array_len {
                s.push_str(&format!("[{}]", n));
            }
            if let Some(e) = init {
                s.push_str(&format!(" = {}", emit_expr(e)));
            } else if debug_enabled() && array_len.is_none() && !matches!(ty, Type::U0 | Type::I0) {
                s.push_str(if matches!(ty, Type::Named(_)) {
                    " = {0}"
                } else {
                    " = 0"
                });
            }
            s
        }
        StmtKind::ExprStmt(e) => emit_expr(e),
        _ => String::new(),
    }
}

fn emit_expr(e: &Expr) -> String {
    match e {
        ExprKind::IntLit(n) => emit_int(*n),
        ExprKind::FloatLit(f) => emit_float(*f),
        ExprKind::StrLit(s) => format!("\"{}\"", escape_c_string(s)),
        ExprKind::BoolLit(b) => {
            if *b {
                "true".into()
            } else {
                "false".into()
            }
        }
        ExprKind::Ident(s) => s.clone(),
        ExprKind::Unary(op, e) => {
            let sym = match op {
                UnOp::Neg => "-",
                UnOp::Not => "!",
                UnOp::BitNot => "~",
            };
            format!("({}{})", sym, emit_expr(e))
        }
        ExprKind::PostIncDec(e, is_inc) => {
            format!("({}{})", emit_expr(e), if *is_inc { "++" } else { "--" })
        }
        ExprKind::Binary(BinOp::Pow, l, r) => format!("HC_POW({}, {})", emit_expr(l), emit_expr(r)),
        ExprKind::Binary(op, l, r) => {
            format!("({} {} {})", emit_expr(l), binop_sym(*op), emit_expr(r))
        }
        ExprKind::Assign(l, r) => format!("({} = {})", emit_expr(l), emit_expr(r)),
        ExprKind::CompoundAssign(op, l, r) => {
            format!("({} {}= {})", emit_expr(l), binop_sym(*op), emit_expr(r))
        }
        ExprKind::Call(name, args) => {
            if name == "Print" {
                if let Some(rewritten) = emit_print_call(args) {
                    return rewritten;
                }
            }
            let mut a: Vec<String> = args.iter().map(emit_expr).collect();
            // fill in omitted trailing arguments from the callee's defaults
            FN_DEFAULTS.with(|m| {
                if let Some(defs) = m.borrow().get(name) {
                    for d in defs.iter().skip(a.len()) {
                        match d {
                            Some(e) => a.push(emit_expr(e)),
                            None => break,
                        }
                    }
                }
            });
            format!("{}({})", name, a.join(", "))
        }
        ExprKind::Index(e, i) => format!("{}[{}]", emit_expr(e), emit_expr(i)),
        ExprKind::Field(e, name) => format!("{}.{}", emit_expr(e), name),
        ExprKind::ArrowField(e, name) => format!("{}->{}", emit_expr(e), name),
        ExprKind::AddrOf(e) => format!("(&{})", emit_expr(e)),
        ExprKind::Deref(e) => format!("(*{})", emit_expr(e)),
        ExprKind::Ternary(c, t, f) => {
            format!("({} ? {} : {})", emit_expr(c), emit_expr(t), emit_expr(f))
        }
        ExprKind::Cast(ty, e) => format!("(({}){})", c_type(ty), emit_expr(e)),
        ExprKind::Spawn(name, arg) => {
            let arg = arg
                .as_ref()
                .map(|a| emit_expr(a))
                .unwrap_or_else(|| "0".to_string());
            format!("holycc_spawn(holycc_spawn_trampoline_{name}, (I64)(intptr_t)({arg}))")
        }
        ExprKind::SizeOf(ty) => format!("((I64)sizeof({}))", c_type(ty)),
        ExprKind::SizeOfExpr(e) => format!("((I64)sizeof({}))", emit_expr(e)),
    }
}

/// `-9223372036854775808` is not a valid C literal (the positive part overflows).
fn emit_int(n: i64) -> String {
    if n == i64::MIN {
        "(-9223372036854775807LL - 1)".to_string()
    } else {
        n.to_string()
    }
}

/// Render an F64 literal as a C `double` literal. Rust's `to_string()` prints
/// `4.0` as `4`, which C would read as an integer (so `10 / 4.0` became `10 / 4`).
fn emit_float(f: f64) -> String {
    if f.is_nan() {
        "(0.0 / 0.0)".to_string()
    } else if f.is_infinite() {
        if f > 0.0 {
            "(1.0 / 0.0)".to_string()
        } else {
            "(-1.0 / 0.0)".to_string()
        }
    } else {
        // `{:?}` always keeps a `.0` or an exponent, both valid C double literals.
        format!("{:?}", f)
    }
}

fn binop_sym(op: BinOp) -> &'static str {
    match op {
        BinOp::Add => "+",
        BinOp::Sub => "-",
        BinOp::Mul => "*",
        BinOp::Div => "/",
        BinOp::Mod => "%",
        BinOp::Eq => "==",
        BinOp::Ne => "!=",
        BinOp::Lt => "<",
        BinOp::Gt => ">",
        BinOp::Le => "<=",
        BinOp::Ge => ">=",
        BinOp::And => "&&",
        BinOp::Or => "||",
        BinOp::BitAnd => "&",
        BinOp::BitOr => "|",
        BinOp::BitXor => "^",
        BinOp::Shl => "<<",
        BinOp::Shr => ">>",
        BinOp::Pow => "**", // never emitted directly: Pow goes through HC_POW
    }
}

fn c_type(t: &Type) -> String {
    match t {
        Type::U0 => "void".into(),
        Type::U8 => "U8".into(),
        Type::U16 => "U16".into(),
        Type::U32 => "U32".into(),
        Type::U64 => "U64".into(),
        Type::I0 => "void".into(),
        Type::I8 => "I8".into(),
        Type::I16 => "I16".into(),
        Type::I32 => "I32".into(),
        Type::I64 => "I64".into(),
        Type::F64 => "F64".into(),
        Type::Bool => "bool".into(),
        Type::Ptr(inner) => format!("{}*", c_type(inner)),
        Type::Array(inner, n) => format!("{}[{}]", c_type(inner), n),
        Type::Named(name) => name.clone(),
    }
}

fn escape_c_string(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            // Other control characters (including NUL) become 3-digit octal escapes,
            // which can never swallow a following digit the way `\x..` can.
            c if (c as u32) < 0x20 => write!(out, "\\{:03o}", c as u32).unwrap(),
            other => out.push(other),
        }
    }
    out
}

/// printf's `%d` reads a 32-bit `int`, but every HolyC integer is 64-bit.
/// When Print's format is a string literal we can see each conversion, so we
/// widen integer conversions to `long long` and cast the matching argument.
/// Anything unusual (`*`, `l`/`h` modifiers, an arg-count mismatch) leaves the
/// call exactly as written.
fn emit_print_call(args: &[Expr]) -> Option<String> {
    let fmt = match args.first() {
        Some(ExprKind::StrLit(s)) => s,
        _ => return None,
    };
    let chars: Vec<char> = fmt.chars().collect();
    let mut new_fmt = String::new();
    let mut casts: Vec<Option<&'static str>> = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c != '%' {
            new_fmt.push(c);
            i += 1;
            continue;
        }
        if chars.get(i + 1) == Some(&'%') {
            new_fmt.push_str("%%");
            i += 2;
            continue;
        }
        let mut spec = String::from("%");
        i += 1;
        while i < chars.len() && "-+ #0'".contains(chars[i]) {
            spec.push(chars[i]);
            i += 1;
        }
        if chars.get(i) == Some(&'*') {
            spec.push('*');
            casts.push(Some("int"));
            i += 1;
            if i < chars.len() && chars[i].is_ascii_digit() {
                return None;
            }
        } else {
            while i < chars.len() && chars[i].is_ascii_digit() {
                spec.push(chars[i]);
                i += 1;
            }
        }
        if chars.get(i) == Some(&'.') {
            spec.push('.');
            i += 1;
            if chars.get(i) == Some(&'*') {
                spec.push('*');
                casts.push(Some("int"));
                i += 1;
                if i < chars.len() && chars[i].is_ascii_digit() {
                    return None;
                }
            } else {
                while i < chars.len() && chars[i].is_ascii_digit() {
                    spec.push(chars[i]);
                    i += 1;
                }
            }
        }
        let mut modifiers = String::new();
        while i < chars.len() && "hlzjt".contains(chars[i]) {
            modifiers.push(chars[i]);
            i += 1;
        }
        if i >= chars.len() {
            return None;
        }
        let conv = chars[i];
        i += 1;
        let narrow = modifiers.starts_with('h');
        match conv {
            'd' | 'i' if narrow => {
                spec.push_str(&modifiers);
                spec.push(conv);
                casts.push(Some("int"));
            }
            'u' | 'x' | 'X' | 'o' if narrow => {
                spec.push_str(&modifiers);
                spec.push(conv);
                casts.push(Some("int"));
            }
            'd' | 'i' => {
                spec.push_str("lld");
                casts.push(Some("long long"));
            }
            'u' | 'x' | 'X' | 'o' => {
                spec.push_str("ll");
                spec.push(conv);
                casts.push(Some("unsigned long long"));
            }
            'c' => {
                spec.push(conv);
                casts.push(Some("int"));
            }
            's' => {
                spec.push(conv);
                casts.push(Some("char *"));
            }
            'f' | 'e' | 'g' | 'E' | 'G' => {
                spec.push(conv);
                casts.push(Some("double"));
            }
            'p' => {
                spec.push(conv);
                casts.push(Some("void *"));
            }
            _ => return None,
        }
        new_fmt.push_str(&spec);
    }
    if casts.len() != args.len() - 1 {
        return None;
    }
    let mut out = vec![format!("\"{}\"", escape_c_string(&new_fmt))];
    for (cast, arg) in casts.iter().zip(&args[1..]) {
        out.push(match cast {
            Some(t) => format!("(({}){})", t, emit_expr(arg)),
            None => emit_expr(arg),
        });
    }
    Some(format!("Print({})", out.join(", ")))
}

#[cfg(test)]
mod tests {
    use super::generate;
    use crate::ast::{ClassDecl, ExprKind, Field, FnDecl, StmtKind, TopLevel, Type};

    #[test]
    fn aggregate_types_are_defined_before_function_prototypes() {
        let program = vec![
            TopLevel::Fn(FnDecl {
                name: "GetPoint".into(),
                ret: Type::Named("Point".into()),
                params: vec![],
                body: vec![],
                is_extern: true,
            }),
            TopLevel::Class(ClassDecl {
                name: "Point".into(),
                fields: vec![Field {
                    ty: Type::I64,
                    name: "x".into(),
                    array_len: None,
                }],
                is_union: false,
                parent: None,
            }),
        ];
        let c = generate(&program);
        let definition = c.find("struct Point {").unwrap();
        let prototype = c.find("Point GetPoint(void);").unwrap();
        assert!(definition < prototype);
    }

    #[test]
    fn print_widens_explicit_long_modifiers() {
        let args = vec![
            ExprKind::StrLit("%lld %ld %zu\n".into()),
            ExprKind::IntLit(1),
            ExprKind::IntLit(2),
            ExprKind::IntLit(3),
        ];
        let out = super::emit_print_call(&args).unwrap();
        assert!(out.contains("%lld %lld %llu"), "{out}");
        assert!(out.contains("((long long)1)"), "{out}");
    }

    #[test]
    fn print_converts_variadic_arguments_to_the_expected_c_types() {
        let args = vec![
            ExprKind::StrLit("%hd %c %f %s %p\n".into()),
            ExprKind::IntLit(1),
            ExprKind::IntLit(2),
            ExprKind::IntLit(3),
            ExprKind::StrLit("text".into()),
            ExprKind::Ident("ptr".into()),
        ];
        let out = super::emit_print_call(&args).unwrap();
        assert!(out.contains("((int)1)"), "{out}");
        assert!(out.contains("((int)2)"), "{out}");
        assert!(out.contains("((double)3)"), "{out}");
        assert!(out.contains("((char *)\"text\")"), "{out}");
        assert!(out.contains("((void *)ptr)"), "{out}");
    }

    #[test]
    fn print_casts_dynamic_width_and_precision_to_int() {
        let args = vec![
            ExprKind::StrLit("%*.*f".into()),
            ExprKind::IntLit(8),
            ExprKind::IntLit(2),
            ExprKind::FloatLit(1.25),
        ];
        let out = super::emit_print_call(&args).unwrap();
        assert!(out.contains("\"%*.*f\""), "{out}");
        assert!(out.contains("((int)8), ((int)2), ((double)1.25)"), "{out}");
    }

    #[test]
    fn float_literals_keep_a_decimal_point() {
        let program = vec![TopLevel::Global {
            ty: Type::F64,
            name: "x".into(),
            array_len: None,
            init: Some(ExprKind::FloatLit(4.0)),
        }];
        let c = generate(&program);
        assert!(c.contains("F64 x = 4.0;"), "{c}");
    }

    #[test]
    fn character_constants_are_emitted_as_integer_values() {
        assert_eq!(super::emit_expr(&ExprKind::IntLit(0x434241)), "4407873");
    }

    #[test]
    fn switch_cases_fall_through_without_implicit_break() {
        let program = vec![TopLevel::Fn(FnDecl {
            name: "f".into(),
            ret: Type::I64,
            params: vec![],
            body: vec![StmtKind::Switch {
                subject: ExprKind::Ident("v".into()),
                cases: vec![
                    (Some(1), vec![]),
                    (Some(2), vec![StmtKind::Break.into()]),
                    (None, vec![]),
                ],
            }
            .into()],
            is_extern: false,
        })];
        let c = generate(&program);
        assert!(c.contains("case 1: ;"), "{c}");
        // Only count inside the generated function; the runtime preamble has its own `break;`s.
        let body = &c[c.find("I64 f(void) {").expect("function emitted")..];
        assert_eq!(body.matches("break;").count(), 1, "{c}");
    }

    #[test]
    fn user_names_that_shadow_runtime_macros_are_undefined() {
        let program = vec![
            TopLevel::Global {
                ty: Type::I64,
                name: "Swap".into(),
                array_len: None,
                init: None,
            },
            TopLevel::Fn(FnDecl {
                name: "g".into(),
                ret: Type::U0,
                params: vec![crate::ast::Param {
                    ty: Type::I64,
                    name: "Free".into(),
                    default: None,
                }],
                body: vec![StmtKind::VarDecl {
                    ty: Type::I64,
                    name: "Print".into(),
                    array_len: None,
                    init: None,
                }
                .into()],
                is_extern: false,
            }),
        ];
        let c = generate(&program);
        for n in ["Swap", "Free", "Print"] {
            assert!(c.contains(&format!("#undef {n}\n")), "{n}: {c}");
        }
        assert!(!c.contains("#undef StrLen"));
    }

    #[test]
    fn nul_and_control_characters_are_escaped_in_strings() {
        let program = vec![TopLevel::Fn(FnDecl {
            name: "f".into(),
            ret: Type::U0,
            params: vec![],
            body: vec![StmtKind::ExprStmt(ExprKind::Call(
                "Print".into(),
                vec![ExprKind::StrLit("a\0b".into())],
            ))
            .into()],
            is_extern: false,
        })];
        let c = generate(&program);
        assert!(c.contains("a\\000b"), "{c}");
    }
}

#[cfg(test)]
mod int_literal_tests {
    use super::*;

    #[test]
    fn i64_min_is_a_valid_c_expression() {
        assert_eq!(
            emit_expr(&ExprKind::IntLit(i64::MIN)),
            "(-9223372036854775807LL - 1)"
        );
        assert_eq!(emit_expr(&ExprKind::IntLit(-5)), "-5");
        assert_eq!(
            emit_expr(&ExprKind::IntLit(i64::MAX)),
            "9223372036854775807"
        );
    }

    #[test]
    fn generate_with_default_options_matches_generate() {
        let program = vec![TopLevel::Fn(FnDecl {
            name: "main".into(),
            ret: Type::I32,
            params: vec![],
            body: vec![StmtKind::Return(Some(ExprKind::IntLit(0))).into()],
            is_extern: false,
        })];
        let (c, report) = generate_with_options(&program, &GenOptions::default());
        assert_eq!(c, generate(&program));
        assert_eq!(report, SsaPassReport::default());
    }
}
