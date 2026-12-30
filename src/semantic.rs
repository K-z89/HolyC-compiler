//! Semantic validation performed after parsing and import expansion.
//! This pass intentionally checks only facts represented reliably by the
//! current AST; it does not pretend to provide full C/HolyC type inference.
use crate::ast::*;
use anyhow::{bail, Result};
use std::collections::{HashMap, HashSet};

pub fn validate(program: &[TopLevel]) -> Result<()> {
    let mut symbols: HashMap<&str, &'static str> = HashMap::new();
    let mut types = HashSet::new();
    let mut fns: HashMap<&str, &FnDecl> = HashMap::new();
    let mut defined: HashSet<&str> = HashSet::new();

    for item in program {
        match item {
            TopLevel::Class(c) => {
                if !types.insert(c.name.as_str()) {
                    bail!("duplicate type declaration '{}'", c.name);
                }
                register(&mut symbols, &c.name, "type")?;
                let mut fields = HashSet::new();
                for field in &c.fields {
                    if !fields.insert(field.name.as_str()) {
                        bail!("type '{}': duplicate field '{}'", c.name, field.name);
                    }
                    if field.array_len == Some(0) {
                        bail!(
                            "type '{}': field '{}' has a zero-length array",
                            c.name,
                            field.name
                        );
                    }
                }
            }
            TopLevel::Fn(f) => {
                // A prototype (`U0 F();` or `extern`) may be followed by one definition,
                // but two definitions, or declarations that disagree, are errors.
                let is_definition = !(f.is_extern && f.body.is_empty());
                match symbols.get(f.name.as_str()).copied() {
                    Some("function") => {
                        let first = fns[f.name.as_str()];
                        if first.ret != f.ret
                            || first.params.len() != f.params.len()
                            || first
                                .params
                                .iter()
                                .zip(&f.params)
                                .any(|(a, b)| a.ty != b.ty)
                        {
                            bail!("function '{}': conflicting declarations", f.name);
                        }
                        if is_definition && !defined.insert(f.name.as_str()) {
                            bail!(
                                "duplicate symbol '{}': function defined more than once",
                                f.name
                            );
                        }
                    }
                    Some(previous) => {
                        bail!(
                            "duplicate symbol '{}': declared as both {} and function",
                            f.name,
                            previous
                        );
                    }
                    None => {
                        symbols.insert(f.name.as_str(), "function");
                        fns.insert(f.name.as_str(), f);
                        if is_definition {
                            defined.insert(f.name.as_str());
                        }
                    }
                }
                let mut params = HashSet::new();
                let mut saw_default = false;
                for p in &f.params {
                    if !params.insert(p.name.as_str()) {
                        bail!("function '{}': duplicate parameter '{}'", f.name, p.name);
                    }
                    if p.default.is_some() {
                        saw_default = true;
                    } else if saw_default {
                        bail!("function '{}': parameter '{}' is required after a parameter with a default value", f.name, p.name);
                    }
                }
            }
            TopLevel::Global {
                name, array_len, ..
            } => {
                register(&mut symbols, name, "global")?;
                if array_len == &Some(0) {
                    bail!("global '{}': zero-length arrays are not supported", name);
                }
            }
            TopLevel::Import(_) => {}
        }
    }

    // Resolve named aggregate types only after collecting all declarations,
    // so forward declarations and import order do not affect validity.
    for item in program {
        match item {
            TopLevel::Class(c) => {
                for f in &c.fields {
                    check_type(&f.ty, &types)?;
                }
            }
            TopLevel::Fn(f) => {
                check_type(&f.ret, &types)?;
                for p in &f.params {
                    check_type(&p.ty, &types)?;
                }
            }
            TopLevel::Global { ty, .. } => check_type(ty, &types)?,
            TopLevel::Import(_) => {}
        }
    }

    validate_inheritance(program)?;

    for item in program {
        if let TopLevel::Fn(f) = item {
            let mut loop_depth = 0usize;
            let mut switch_depth = 0usize;
            validate_goto_targets(&f.body, &f.name)?;
            validate_stmts(&f.body, &f.name, &mut loop_depth, &mut switch_depth)?;
            let mut scopes = vec![f
                .params
                .iter()
                .map(|p| p.name.clone())
                .collect::<HashSet<_>>()];
            validate_local_scopes(&f.body, &f.name, &mut scopes)?;
        }
    }

    for item in program {
        match item {
            TopLevel::Fn(f) => {
                for param in &f.params {
                    if let Some(default) = &param.default {
                        check_expr_types(default, &types)?;
                    }
                }
                check_stmt_types(&f.body, &types)?;
            }
            TopLevel::Global {
                init: Some(expr), ..
            } => check_expr_types(expr, &types)?,
            _ => {}
        }
    }

    // Names visible everywhere: functions, globals and runtime-provided identifiers.
    let mut known: HashSet<String> = runtime_names();
    for item in program {
        match item {
            TopLevel::Fn(f) => {
                known.insert(f.name.clone());
            }
            TopLevel::Global { name, .. } => {
                known.insert(name.clone());
            }
            _ => {}
        }
    }
    for item in program {
        match item {
            TopLevel::Fn(f) => {
                let mut scopes = vec![f
                    .params
                    .iter()
                    .map(|p| p.name.clone())
                    .collect::<HashSet<_>>()];
                for p in &f.params {
                    if let Some(d) = &p.default {
                        check_expr_idents(d, &f.name, &scopes, &known, &fns)?;
                    }
                }
                check_stmt_idents(&f.body, &f.name, &mut scopes, &known, &fns)?;
            }
            TopLevel::Global {
                init: Some(e),
                name,
                ..
            } => check_expr_idents(e, name, &[], &known, &fns)?,
            _ => {}
        }
    }
    Ok(())
}

/// Identifiers that the embedded runtime header or the C library provide.
fn runtime_names() -> HashSet<String> {
    let mut names: HashSet<String> = [
        "NULL", "stdin", "stdout", "stderr", "EOF", "RAND_MAX", "TRUE", "FALSE",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    for line in crate::runtime::PRELUDE.lines() {
        let line = line.trim_start();
        if let Some(rest) = line.strip_prefix("#define ") {
            let name: String = rest
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            if !name.is_empty() {
                names.insert(name);
            }
        } else if line.starts_with("static inline") {
            if let Some(open) = line.find('(') {
                let head = line[..open].trim_end();
                let name: String = head
                    .chars()
                    .rev()
                    .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                    .collect::<String>()
                    .chars()
                    .rev()
                    .collect();
                if !name.is_empty() {
                    names.insert(name);
                }
            }
        }
    }
    names
}

fn is_declared(name: &str, scopes: &[HashSet<String>], known: &HashSet<String>) -> bool {
    scopes.iter().any(|s| s.contains(name)) || known.contains(name)
}

fn check_expr_idents(
    e: &Expr,
    function: &str,
    scopes: &[HashSet<String>],
    known: &HashSet<String>,
    fns: &HashMap<&str, &FnDecl>,
) -> Result<()> {
    let rec = |x: &Expr| check_expr_idents(x, function, scopes, known, fns);
    match e {
        ExprKind::Ident(n) => {
            if !is_declared(n, scopes, known) {
                bail!(
                    "function '{}': use of undeclared identifier '{}'",
                    function,
                    n
                );
            }
            Ok(())
        }
        ExprKind::Unary(_, a)
        | ExprKind::PostIncDec(a, _)
        | ExprKind::AddrOf(a)
        | ExprKind::Deref(a)
        | ExprKind::Field(a, _)
        | ExprKind::ArrowField(a, _)
        | ExprKind::Cast(_, a)
        | ExprKind::SizeOfExpr(a) => rec(a),
        ExprKind::Binary(_, a, b)
        | ExprKind::Assign(a, b)
        | ExprKind::CompoundAssign(_, a, b)
        | ExprKind::Index(a, b) => {
            rec(a)?;
            rec(b)
        }
        ExprKind::Ternary(a, b, c) => {
            rec(a)?;
            rec(b)?;
            rec(c)
        }
        ExprKind::Spawn(name, arg) => {
            let Some(target) = fns.get(name.as_str()) else {
                bail!(
                    "function '{}': Spawn target '{}' is not a user-defined function",
                    function,
                    name
                );
            };
            if target.params.len() > 1 {
                bail!(
                    "function '{}': Spawn target '{}' takes {} parameters; Spawn passes at most one argument",
                    function,
                    name,
                    target.params.len()
                );
            }
            if let Some(param) = target.params.first() {
                if param.ty == Type::F64 {
                    bail!(
                        "function '{}': Spawn target '{}' takes an F64 parameter; the Spawn argument is an I64",
                        function,
                        name
                    );
                }
                if arg.is_none() && param.default.is_none() {
                    bail!(
                        "function '{}': Spawn target '{}' requires an argument: Spawn({}, value)",
                        function,
                        name,
                        name
                    );
                }
            }
            if let Some(a) = arg {
                rec(a)?;
            }
            Ok(())
        }
        ExprKind::Call(name, args) => {
            if !is_declared(name, scopes, known) {
                bail!(
                    "function '{}': call to undeclared function '{}'",
                    function,
                    name
                );
            }
            for a in args {
                rec(a)?;
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

fn check_stmt_idents(
    stmts: &[Stmt],
    function: &str,
    scopes: &mut Vec<HashSet<String>>,
    known: &HashSet<String>,
    fns: &HashMap<&str, &FnDecl>,
) -> Result<()> {
    for stmt in stmts {
        match &stmt.kind {
            StmtKind::ExprStmt(e) => {
                // Paren-less call `Foo;`: only meaningful for a user function
                // that needs no arguments and is not shadowed by a variable.
                if let ExprKind::Ident(name) = e {
                    let is_var = scopes.iter().any(|s| s.contains(name))
                        || (known.contains(name) && !fns.contains_key(name.as_str()));
                    if !is_var {
                        if let Some(target) = fns.get(name.as_str()) {
                            let required = target
                                .params
                                .iter()
                                .take_while(|p| p.default.is_none())
                                .count();
                            if required > 0 {
                                bail!(
                                    "function '{}': paren-less call '{};' needs {} argument(s); write {}(...) with arguments",
                                    function,
                                    name,
                                    required,
                                    name
                                );
                            }
                        }
                    }
                }
                check_expr_idents(e, function, scopes, known, fns)?;
            }
            StmtKind::Try { body, catch_body } => {
                scopes.push(HashSet::new());
                check_stmt_idents(body, function, scopes, known, fns)?;
                scopes.pop();
                // `except_argv` (I64) is predefined inside catch.
                scopes.push(["except_argv".to_string()].into_iter().collect());
                check_stmt_idents(catch_body, function, scopes, known, fns)?;
                scopes.pop();
            }
            StmtKind::Throw(Some(e)) => check_expr_idents(e, function, scopes, known, fns)?,
            StmtKind::Lock(body) => {
                scopes.push(HashSet::new());
                check_stmt_idents(body, function, scopes, known, fns)?;
                scopes.pop();
            }
            StmtKind::VarDecl { name, init, .. } => {
                // As in C, the declared name is already visible inside its own initializer.
                scopes
                    .last_mut()
                    .expect("function scope always exists")
                    .insert(name.clone());
                if let Some(e) = init {
                    check_expr_idents(e, function, scopes, known, fns)?;
                }
            }
            StmtKind::If {
                cond,
                then_branch,
                else_branch,
            } => {
                check_expr_idents(cond, function, scopes, known, fns)?;
                scopes.push(HashSet::new());
                check_stmt_idents(then_branch, function, scopes, known, fns)?;
                scopes.pop();
                if let Some(other) = else_branch {
                    scopes.push(HashSet::new());
                    check_stmt_idents(other, function, scopes, known, fns)?;
                    scopes.pop();
                }
            }
            StmtKind::While { cond, body } => {
                check_expr_idents(cond, function, scopes, known, fns)?;
                scopes.push(HashSet::new());
                check_stmt_idents(body, function, scopes, known, fns)?;
                scopes.pop();
            }
            StmtKind::DoWhile { body, cond } => {
                scopes.push(HashSet::new());
                check_stmt_idents(body, function, scopes, known, fns)?;
                scopes.pop();
                check_expr_idents(cond, function, scopes, known, fns)?;
            }
            StmtKind::For {
                init,
                cond,
                step,
                body,
            } => {
                scopes.push(HashSet::new());
                if let Some(i) = init {
                    check_stmt_idents(
                        std::slice::from_ref(i.as_ref()),
                        function,
                        scopes,
                        known,
                        fns,
                    )?;
                }
                if let Some(c) = cond {
                    check_expr_idents(c, function, scopes, known, fns)?;
                }
                if let Some(st) = step {
                    check_expr_idents(st, function, scopes, known, fns)?;
                }
                scopes.push(HashSet::new());
                check_stmt_idents(body, function, scopes, known, fns)?;
                scopes.pop();
                scopes.pop();
            }
            StmtKind::Return(Some(e)) => check_expr_idents(e, function, scopes, known, fns)?,
            StmtKind::Block(body) => {
                scopes.push(HashSet::new());
                check_stmt_idents(body, function, scopes, known, fns)?;
                scopes.pop();
            }
            StmtKind::Switch { subject, cases } => {
                check_expr_idents(subject, function, scopes, known, fns)?;
                scopes.push(HashSet::new());
                for (_, body) in cases {
                    check_stmt_idents(body, function, scopes, known, fns)?;
                }
                scopes.pop();
            }
            _ => {}
        }
    }
    Ok(())
}

/// Validate `class Child : Parent`: parent must be a declared class (not a
/// union, and unions cannot inherit), the chain must be acyclic, and no
/// field may collide with an ancestor field.
fn validate_inheritance(program: &[TopLevel]) -> Result<()> {
    let classes: HashMap<&str, &ClassDecl> = program
        .iter()
        .filter_map(|item| match item {
            TopLevel::Class(c) => Some((c.name.as_str(), c)),
            _ => None,
        })
        .collect();
    for item in program {
        let TopLevel::Class(c) = item else { continue };
        let Some(parent_name) = &c.parent else {
            continue;
        };
        if c.is_union {
            bail!("union '{}' cannot inherit from '{}'", c.name, parent_name);
        }
        let mut ancestor_fields: HashSet<&str> = HashSet::new();
        let mut seen: HashSet<&str> = [c.name.as_str()].into_iter().collect();
        let mut current = parent_name.as_str();
        loop {
            let Some(parent) = classes.get(current) else {
                bail!(
                    "class '{}': parent '{}' is not a declared class",
                    c.name,
                    current
                );
            };
            if parent.is_union {
                bail!(
                    "class '{}': parent '{}' is a union; only classes can be inherited",
                    c.name,
                    current
                );
            }
            if !seen.insert(current) {
                bail!(
                    "class '{}': inheritance cycle through '{}'",
                    c.name,
                    current
                );
            }
            ancestor_fields.extend(parent.fields.iter().map(|f| f.name.as_str()));
            match &parent.parent {
                Some(next) => current = next.as_str(),
                None => break,
            }
        }
        for field in &c.fields {
            if ancestor_fields.contains(field.name.as_str()) {
                bail!(
                    "class '{}': field '{}' collides with an inherited field",
                    c.name,
                    field.name
                );
            }
        }
    }
    Ok(())
}

fn register<'a>(
    map: &mut HashMap<&'a str, &'static str>,
    name: &'a str,
    kind: &'static str,
) -> Result<()> {
    if let Some(previous) = map.insert(name, kind) {
        bail!(
            "duplicate symbol '{}': declared as both {} and {}",
            name,
            previous,
            kind
        );
    }
    Ok(())
}

fn check_type(ty: &Type, types: &HashSet<&str>) -> Result<()> {
    match ty {
        Type::Named(name) if !types.contains(name.as_str()) => {
            bail!("unknown type '{}'; declare it with class or union", name)
        }
        Type::Ptr(inner) => check_type(inner, types),
        Type::Array(_, 0) => bail!("zero-length array types are not supported"),
        Type::Array(inner, _) => check_type(inner, types),
        _ => Ok(()),
    }
}

fn check_expr_types(expr: &Expr, types: &HashSet<&str>) -> Result<()> {
    let rec = |e: &Expr| check_expr_types(e, types);
    match expr {
        ExprKind::Cast(ty, inner) => {
            check_type(ty, types)?;
            rec(inner)
        }
        ExprKind::SizeOf(ty) => check_type(ty, types),
        ExprKind::Unary(_, inner)
        | ExprKind::PostIncDec(inner, _)
        | ExprKind::AddrOf(inner)
        | ExprKind::Deref(inner)
        | ExprKind::Field(inner, _)
        | ExprKind::ArrowField(inner, _)
        | ExprKind::SizeOfExpr(inner) => rec(inner),
        ExprKind::Binary(_, left, right)
        | ExprKind::Assign(left, right)
        | ExprKind::CompoundAssign(_, left, right)
        | ExprKind::Index(left, right) => {
            rec(left)?;
            rec(right)
        }
        ExprKind::Ternary(cond, yes, no) => {
            rec(cond)?;
            rec(yes)?;
            rec(no)
        }
        ExprKind::Call(_, args) => {
            for arg in args {
                rec(arg)?;
            }
            Ok(())
        }
        ExprKind::Spawn(_, Some(a)) => rec(a),
        _ => Ok(()),
    }
}

fn check_stmt_types(stmts: &[Stmt], types: &HashSet<&str>) -> Result<()> {
    for stmt in stmts {
        match &stmt.kind {
            StmtKind::ExprStmt(expr) | StmtKind::Return(Some(expr)) => {
                check_expr_types(expr, types)?
            }
            StmtKind::VarDecl {
                init: Some(expr), ..
            } => check_expr_types(expr, types)?,
            StmtKind::If {
                cond,
                then_branch,
                else_branch,
            } => {
                check_expr_types(cond, types)?;
                check_stmt_types(then_branch, types)?;
                if let Some(branch) = else_branch {
                    check_stmt_types(branch, types)?;
                }
            }
            StmtKind::While { cond, body } | StmtKind::DoWhile { cond, body } => {
                check_expr_types(cond, types)?;
                check_stmt_types(body, types)?;
            }
            StmtKind::For {
                init,
                cond,
                step,
                body,
            } => {
                if let Some(init) = init {
                    check_stmt_types(std::slice::from_ref(init.as_ref()), types)?;
                }
                if let Some(cond) = cond {
                    check_expr_types(cond, types)?;
                }
                if let Some(step) = step {
                    check_expr_types(step, types)?;
                }
                check_stmt_types(body, types)?;
            }
            StmtKind::Block(body) => check_stmt_types(body, types)?,
            StmtKind::Try { body, catch_body } => {
                check_stmt_types(body, types)?;
                check_stmt_types(catch_body, types)?;
            }
            StmtKind::Throw(Some(expr)) => check_expr_types(expr, types)?,
            StmtKind::Lock(body) => check_stmt_types(body, types)?,
            StmtKind::Switch { subject, cases } => {
                check_expr_types(subject, types)?;
                for (_, body) in cases {
                    check_stmt_types(body, types)?;
                }
            }
            _ => {}
        }
    }
    Ok(())
}

/// Check duplicate local declarations within lexical scopes. Nested blocks may
/// shadow outer names, while parameters and function-body locals share a scope.
fn validate_local_scopes(
    stmts: &[Stmt],
    function: &str,
    scopes: &mut Vec<HashSet<String>>,
) -> Result<()> {
    for stmt in stmts {
        match &stmt.kind {
            StmtKind::VarDecl { name, .. } => {
                let scope = scopes.last_mut().expect("function scope always exists");
                if !scope.insert(name.clone()) {
                    bail!(
                        "function '{}': duplicate local declaration '{}' in the same scope",
                        function,
                        name
                    );
                }
            }
            StmtKind::Block(body) | StmtKind::Lock(body) => {
                scopes.push(HashSet::new());
                validate_local_scopes(body, function, scopes)?;
                scopes.pop();
            }
            StmtKind::If {
                then_branch,
                else_branch,
                ..
            } => {
                scopes.push(HashSet::new());
                validate_local_scopes(then_branch, function, scopes)?;
                scopes.pop();
                if let Some(other) = else_branch {
                    scopes.push(HashSet::new());
                    validate_local_scopes(other, function, scopes)?;
                    scopes.pop();
                }
            }
            StmtKind::While { body, .. } | StmtKind::DoWhile { body, .. } => {
                scopes.push(HashSet::new());
                validate_local_scopes(body, function, scopes)?;
                scopes.pop();
            }
            StmtKind::For { init, body, .. } => {
                // As in C99, the init clause has its own scope and the body is a nested block.
                scopes.push(HashSet::new());
                if let Some(init_stmt) = init {
                    validate_local_scopes(
                        std::slice::from_ref(init_stmt.as_ref()),
                        function,
                        scopes,
                    )?;
                }
                scopes.push(HashSet::new());
                validate_local_scopes(body, function, scopes)?;
                scopes.pop();
                scopes.pop();
            }
            StmtKind::Switch { cases, .. } => {
                // All cases of one switch share a single scope, exactly as in C.
                scopes.push(HashSet::new());
                for (_, body) in cases {
                    validate_local_scopes(body, function, scopes)?;
                }
                scopes.pop();
            }
            StmtKind::Try { body, catch_body } => {
                scopes.push(HashSet::new());
                validate_local_scopes(body, function, scopes)?;
                scopes.pop();
                // except_argv is predefined here; redeclaring it is a duplicate.
                scopes.push(["except_argv".to_string()].into_iter().collect());
                validate_local_scopes(catch_body, function, scopes)?;
                scopes.pop();
            }
            _ => {}
        }
    }
    Ok(())
}

fn collect_goto_names(
    stmts: &[Stmt],
    labels: &mut HashSet<String>,
    gotos: &mut HashSet<String>,
    function: &str,
) -> Result<()> {
    for stmt in stmts {
        match &stmt.kind {
            StmtKind::Label(name) => {
                if !labels.insert(name.clone()) {
                    bail!("function '{}': duplicate label '{}'", function, name);
                }
            }
            StmtKind::Goto(name) => {
                gotos.insert(name.clone());
            }
            StmtKind::While { body, .. }
            | StmtKind::DoWhile { body, .. }
            | StmtKind::Block(body)
            | StmtKind::Lock(body) => {
                collect_goto_names(body, labels, gotos, function)?;
            }
            StmtKind::For { init, body, .. } => {
                if let Some(init) = init {
                    collect_goto_names(
                        std::slice::from_ref(init.as_ref()),
                        labels,
                        gotos,
                        function,
                    )?;
                }
                collect_goto_names(body, labels, gotos, function)?;
            }
            StmtKind::If {
                then_branch,
                else_branch,
                ..
            } => {
                collect_goto_names(then_branch, labels, gotos, function)?;
                if let Some(other) = else_branch {
                    collect_goto_names(other, labels, gotos, function)?;
                }
            }
            StmtKind::Switch { cases, .. } => {
                for (_, body) in cases {
                    collect_goto_names(body, labels, gotos, function)?;
                }
            }
            StmtKind::Try { body, catch_body } => {
                collect_goto_names(body, labels, gotos, function)?;
                collect_goto_names(catch_body, labels, gotos, function)?;
            }
            _ => {}
        }
    }
    Ok(())
}

fn validate_goto_targets(stmts: &[Stmt], function: &str) -> Result<()> {
    let mut labels = HashSet::new();
    let mut gotos = HashSet::new();
    collect_goto_names(stmts, &mut labels, &mut gotos, function)?;
    for target in gotos {
        if !labels.contains(&target) {
            bail!(
                "function '{}': goto targets undefined label '{}'",
                function,
                target
            );
        }
    }
    Ok(())
}

fn validate_stmts(
    stmts: &[Stmt],
    function: &str,
    loops: &mut usize,
    switches: &mut usize,
) -> Result<()> {
    for stmt in stmts {
        match &stmt.kind {
            StmtKind::While { body, .. } | StmtKind::DoWhile { body, .. } => {
                *loops += 1;
                validate_stmts(body, function, loops, switches)?;
                *loops -= 1;
            }
            StmtKind::For { init, body, .. } => {
                if let Some(StmtKind::VarDecl {
                    name,
                    array_len: Some(0),
                    ..
                }) = init.as_ref().map(|init| &init.kind)
                {
                    bail!(
                        "function '{}': local '{}' has a zero-length array",
                        function,
                        name
                    );
                }
                *loops += 1;
                validate_stmts(body, function, loops, switches)?;
                *loops -= 1;
            }
            StmtKind::Block(body) | StmtKind::Lock(body) => {
                validate_stmts(body, function, loops, switches)?
            }
            StmtKind::Try { body, catch_body } => {
                validate_stmts(body, function, loops, switches)?;
                validate_stmts(catch_body, function, loops, switches)?;
            }
            StmtKind::If {
                then_branch,
                else_branch,
                ..
            } => {
                validate_stmts(then_branch, function, loops, switches)?;
                if let Some(other) = else_branch {
                    validate_stmts(other, function, loops, switches)?;
                }
            }
            StmtKind::Switch { cases, .. } => {
                let mut has_default = false;
                let mut values = HashSet::new();
                *switches += 1;
                for (label, body) in cases {
                    match label {
                        None if std::mem::replace(&mut has_default, true) => {
                            bail!(
                                "function '{}': switch contains more than one default label",
                                function
                            );
                        }
                        Some(value) if !values.insert(*value) => {
                            bail!(
                                "function '{}': switch contains duplicate case value {}",
                                function,
                                value
                            );
                        }
                        _ => {}
                    }
                    validate_stmts(body, function, loops, switches)?;
                }
                *switches -= 1;
            }
            StmtKind::Break if *loops == 0 && *switches == 0 => bail!(
                "function '{}': break used outside a loop or switch",
                function
            ),
            StmtKind::Continue if *loops == 0 => {
                bail!("function '{}': continue used outside a loop", function)
            }
            StmtKind::VarDecl {
                name,
                array_len: Some(0),
                ..
            } => {
                bail!(
                    "function '{}': local '{}' has a zero-length array",
                    function,
                    name
                );
            }
            _ => {}
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn function(body: Vec<StmtKind>) -> TopLevel {
        TopLevel::Fn(FnDecl {
            name: "Main".into(),
            ret: Type::I64,
            params: vec![],
            body: body.into_iter().map(Stmt::from).collect(),
            is_extern: false,
        })
    }
    #[test]
    fn rejects_undeclared_identifier() {
        let p = vec![function(vec![StmtKind::Return(Some(ExprKind::Ident(
            "y".into(),
        )))])];
        let err = validate(&p).unwrap_err().to_string();
        assert!(err.contains("undeclared identifier 'y'"), "{err}");
    }

    #[test]
    fn accepts_declared_local_and_runtime_names() {
        let p = vec![function(vec![
            var("x"),
            StmtKind::ExprStmt(ExprKind::Assign(
                Box::new(ExprKind::Ident("x".into())),
                Box::new(ExprKind::Ident("NULL".into())),
            )),
        ])];
        assert!(validate(&p).is_ok());
    }

    #[test]
    fn runtime_names_include_inline_functions_with_spacing_before_parameters() {
        let names = runtime_names();
        for name in ["Bt", "Bts", "Btr", "Btc", "holycc_bit_test"] {
            assert!(names.contains(name), "runtime name {name} is missing");
        }
    }

    #[test]
    fn rejects_duplicate_top_level_symbols() {
        let p = vec![function(vec![]), function(vec![])];
        assert!(validate(&p)
            .unwrap_err()
            .to_string()
            .contains("duplicate symbol"));
    }
    #[test]
    fn rejects_break_outside_loop_or_switch() {
        let p = vec![function(vec![StmtKind::Break])];
        assert!(validate(&p)
            .unwrap_err()
            .to_string()
            .contains("break used outside"));
    }
    #[test]
    fn accepts_break_inside_loop() {
        let p = vec![function(vec![StmtKind::While {
            cond: ExprKind::BoolLit(true),
            body: vec![StmtKind::Break.into()],
        }])];
        assert!(validate(&p).is_ok());
    }

    #[test]
    fn accepts_goto_to_function_label() {
        let p = vec![function(vec![
            StmtKind::Goto("done".into()),
            StmtKind::Label("done".into()),
            StmtKind::Return(Some(ExprKind::IntLit(0))),
        ])];
        assert!(validate(&p).is_ok());
    }

    #[test]
    fn rejects_undefined_and_duplicate_labels() {
        let undefined = vec![function(vec![StmtKind::Goto("missing".into())])];
        assert!(validate(&undefined)
            .unwrap_err()
            .to_string()
            .contains("undefined label 'missing'"));

        let duplicate = vec![function(vec![
            StmtKind::Label("again".into()),
            StmtKind::Label("again".into()),
        ])];
        assert!(validate(&duplicate)
            .unwrap_err()
            .to_string()
            .contains("duplicate label 'again'"));
    }
    #[test]
    fn rejects_duplicate_switch_cases() {
        let p = vec![function(vec![StmtKind::Switch {
            subject: ExprKind::IntLit(1),
            cases: vec![(Some(1), vec![]), (Some(1), vec![])],
        }])];
        assert!(validate(&p)
            .unwrap_err()
            .to_string()
            .contains("duplicate case value"));
    }
    #[test]
    fn rejects_zero_length_global_array() {
        let p = vec![TopLevel::Global {
            ty: Type::I64,
            name: "items".into(),
            array_len: Some(0),
            init: None,
        }];
        assert!(validate(&p)
            .unwrap_err()
            .to_string()
            .contains("zero-length arrays"));
    }
    #[test]
    fn rejects_required_parameter_after_default_parameter() {
        let p = vec![TopLevel::Fn(FnDecl {
            name: "F".into(),
            ret: Type::I64,
            params: vec![
                Param {
                    ty: Type::I64,
                    name: "a".into(),
                    default: Some(ExprKind::IntLit(1)),
                },
                Param {
                    ty: Type::I64,
                    name: "b".into(),
                    default: None,
                },
            ],
            body: vec![],
            is_extern: false,
        })];
        assert!(validate(&p)
            .unwrap_err()
            .to_string()
            .contains("is required after"));
    }
    #[test]
    fn rejects_duplicate_local_in_same_scope() {
        let p = vec![function(vec![
            StmtKind::VarDecl {
                ty: Type::I64,
                name: "x".into(),
                array_len: None,
                init: None,
            },
            StmtKind::VarDecl {
                ty: Type::I64,
                name: "x".into(),
                array_len: None,
                init: None,
            },
        ])];
        assert!(validate(&p)
            .unwrap_err()
            .to_string()
            .contains("duplicate local declaration"));
    }
    #[test]
    fn allows_shadowing_in_nested_block() {
        let p = vec![function(vec![
            StmtKind::VarDecl {
                ty: Type::I64,
                name: "x".into(),
                array_len: None,
                init: None,
            },
            StmtKind::Block(vec![StmtKind::VarDecl {
                ty: Type::I64,
                name: "x".into(),
                array_len: None,
                init: None,
            }
            .into()]),
        ])];
        assert!(validate(&p).is_ok());
    }
    #[test]
    fn rejects_local_that_redeclares_parameter() {
        let p = vec![TopLevel::Fn(FnDecl {
            name: "F".into(),
            ret: Type::I64,
            params: vec![Param {
                ty: Type::I64,
                name: "x".into(),
                default: None,
            }],
            body: vec![StmtKind::VarDecl {
                ty: Type::I64,
                name: "x".into(),
                array_len: None,
                init: None,
            }
            .into()],
            is_extern: false,
        })];
        assert!(validate(&p)
            .unwrap_err()
            .to_string()
            .contains("duplicate local declaration"));
    }

    #[test]
    fn rejects_unknown_named_type() {
        let p = vec![TopLevel::Global {
            ty: Type::Named("Missing".into()),
            name: "x".into(),
            array_len: None,
            init: None,
        }];
        assert!(validate(&p)
            .unwrap_err()
            .to_string()
            .contains("unknown type"));
    }

    fn proto(name: &str, ret: Type) -> TopLevel {
        TopLevel::Fn(FnDecl {
            name: name.into(),
            ret,
            params: vec![],
            body: vec![],
            is_extern: true,
        })
    }
    fn definition(name: &str, ret: Type) -> TopLevel {
        TopLevel::Fn(FnDecl {
            name: name.into(),
            ret,
            params: vec![],
            body: vec![],
            is_extern: false,
        })
    }
    fn var(name: &str) -> StmtKind {
        StmtKind::VarDecl {
            ty: Type::I64,
            name: name.into(),
            array_len: None,
            init: None,
        }
    }

    #[test]
    fn allows_prototype_before_definition() {
        let p = vec![proto("F", Type::I64), definition("F", Type::I64)];
        assert!(validate(&p).is_ok());
    }

    #[test]
    fn rejects_two_definitions_after_a_prototype() {
        let p = vec![
            proto("F", Type::I64),
            definition("F", Type::I64),
            definition("F", Type::I64),
        ];
        assert!(validate(&p)
            .unwrap_err()
            .to_string()
            .contains("defined more than once"));
    }

    #[test]
    fn rejects_conflicting_prototype_and_definition() {
        let p = vec![proto("F", Type::I64), definition("F", Type::F64)];
        assert!(validate(&p)
            .unwrap_err()
            .to_string()
            .contains("conflicting declarations"));
    }

    #[test]
    fn for_body_may_shadow_the_loop_variable() {
        let p = vec![function(vec![StmtKind::For {
            init: Some(Box::new(var("i").into())),
            cond: None,
            step: None,
            body: vec![var("i").into()],
        }])];
        assert!(validate(&p).is_ok());
    }

    #[test]
    fn cases_of_one_switch_share_a_scope() {
        let p = vec![function(vec![StmtKind::Switch {
            subject: ExprKind::IntLit(1),
            cases: vec![
                (Some(1), vec![var("x").into()]),
                (Some(2), vec![var("x").into()]),
            ],
        }])];
        assert!(validate(&p)
            .unwrap_err()
            .to_string()
            .contains("duplicate local declaration"));
    }

    #[test]
    fn rejects_zero_length_array_in_for_init() {
        let p = vec![function(vec![StmtKind::For {
            init: Some(Box::new(
                StmtKind::VarDecl {
                    ty: Type::I64,
                    name: "a".into(),
                    array_len: Some(0),
                    init: None,
                }
                .into(),
            )),
            cond: None,
            step: None,
            body: vec![],
        }])];
        assert!(validate(&p)
            .unwrap_err()
            .to_string()
            .contains("zero-length array"));
    }
}
