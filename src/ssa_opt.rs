//! Opt-in bridge from the HolyC AST to the scalar SSA optimizer (`holycc --ssa-opt`).
//!
//! The SSA core only models integer scalars: constants, variables and the binary
//! operations `+ - * / % & | ^ << >>`. This pass therefore optimizes only
//! *straight-line runs*: maximal sequences of consecutive statements inside one
//! statement list where every statement is `I64 x = expr;`, `I64 x;`, `x = expr;`,
//! `x op= expr;`, `x++;` or `x--;` and `expr` is built from integer literals,
//! `I64` locals/parameters, unary `-`/`~` and the supported binary operators.
//! Anything else ends a run. Variables whose address is taken, or whose name is
//! declared more than once in the function, are excluded.
//!
//! Each run is lowered into one pre-SSA block, optimized with
//! `SsaFunction::optimize_with_roots` (the final value of every assigned variable
//! is a root) and written back as temporaries plus one final assignment per
//! variable. A run is only replaced when that provably removes work.
//!
//! Arithmetic is 64-bit wrapping like `I64`. Division/remainder by zero,
//! `MIN / -1` and out-of-range shifts are never folded.

use crate::ast::*;
use crate::ssa::{
    BinaryOp, Instruction, InstructionKind, Operand, OptimizationStats, PreBlock, PreInstruction,
    PreSsaFunction, RValue, ValueId,
};
use std::collections::{HashMap, HashSet};

/// What the pass did, for `--ssa-opt` reporting.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SsaPassReport {
    pub functions_seen: usize,
    pub runs_considered: usize,
    pub runs_rewritten: usize,
    pub stats: OptimizationStats,
}

/// Run the pass over every function body in the program.
pub fn optimize_program(program: Vec<TopLevel>) -> (Vec<TopLevel>, SsaPassReport) {
    let mut report = SsaPassReport::default();
    let out = program
        .into_iter()
        .map(|item| match item {
            TopLevel::Fn(mut f) => {
                report.functions_seen += 1;
                optimize_function(&mut f, &mut report);
                TopLevel::Fn(f)
            }
            other => other,
        })
        .collect();
    (out, report)
}

fn optimize_function(f: &mut FnDecl, report: &mut SsaPassReport) {
    if f.body.is_empty() {
        return;
    }
    let (vars, reserved) = eligible_variables(f);
    if vars.is_empty() {
        return;
    }
    let mut counter = 0usize;
    let body = std::mem::take(&mut f.body);
    f.body = optimize_stmts(body, &vars, &reserved, &mut counter, report);
}

#[derive(Default)]
struct ScanInfo {
    decl_counts: HashMap<String, usize>,
    i64_scalars: HashSet<String>,
    address_taken: HashSet<String>,
    identifiers: HashSet<String>,
}

impl ScanInfo {
    fn declare(&mut self, name: &str, is_i64_scalar: bool) {
        *self.decl_counts.entry(name.to_string()).or_insert(0) += 1;
        self.identifiers.insert(name.to_string());
        if is_i64_scalar {
            self.i64_scalars.insert(name.to_string());
        }
    }
}

fn eligible_variables(f: &FnDecl) -> (HashSet<String>, HashSet<String>) {
    let mut info = ScanInfo::default();
    info.identifiers.insert(f.name.clone());
    for p in &f.params {
        info.declare(&p.name, p.ty == Type::I64);
    }
    scan_stmts(&f.body, &mut info);
    let variables = info
        .i64_scalars
        .iter()
        .filter(|n| info.decl_counts.get(*n) == Some(&1) && !info.address_taken.contains(*n))
        .cloned()
        .collect();
    (variables, info.identifiers)
}

fn scan_stmts(stmts: &[Stmt], info: &mut ScanInfo) {
    for s in stmts {
        match &s.kind {
            StmtKind::ExprStmt(e) => scan_expr(e, info),
            StmtKind::VarDecl {
                ty,
                name,
                array_len,
                init,
            } => {
                info.declare(name, *ty == Type::I64 && array_len.is_none());
                if let Some(e) = init {
                    scan_expr(e, info);
                }
            }
            StmtKind::If {
                cond,
                then_branch,
                else_branch,
            } => {
                scan_expr(cond, info);
                scan_stmts(then_branch, info);
                if let Some(b) = else_branch {
                    scan_stmts(b, info);
                }
            }
            StmtKind::While { cond, body } => {
                scan_expr(cond, info);
                scan_stmts(body, info);
            }
            StmtKind::DoWhile { body, cond } => {
                scan_stmts(body, info);
                scan_expr(cond, info);
            }
            StmtKind::For {
                init,
                cond,
                step,
                body,
            } => {
                if let Some(i) = init {
                    scan_stmts(std::slice::from_ref(i.as_ref()), info);
                }
                if let Some(c) = cond {
                    scan_expr(c, info);
                }
                if let Some(st) = step {
                    scan_expr(st, info);
                }
                scan_stmts(body, info);
            }
            StmtKind::Return(Some(e)) => scan_expr(e, info),
            StmtKind::Return(None)
            | StmtKind::Break
            | StmtKind::Continue
            | StmtKind::Goto(_)
            | StmtKind::Label(_) => {}
            StmtKind::Block(b) | StmtKind::Lock(b) => scan_stmts(b, info),
            StmtKind::Asm(_) => {}
            StmtKind::Try { body, catch_body } => {
                scan_stmts(body, info);
                scan_stmts(catch_body, info);
            }
            StmtKind::Throw(Some(e)) => scan_expr(e, info),
            StmtKind::Throw(None) => {}
            StmtKind::Switch { subject, cases } => {
                scan_expr(subject, info);
                for (_, body) in cases {
                    scan_stmts(body, info);
                }
            }
        }
    }
}

fn scan_expr(e: &Expr, info: &mut ScanInfo) {
    match e {
        ExprKind::AddrOf(inner) => {
            if let ExprKind::Ident(n) = &**inner {
                info.address_taken.insert(n.clone());
            }
            scan_expr(inner, info);
        }
        ExprKind::Unary(_, x)
        | ExprKind::PostIncDec(x, _)
        | ExprKind::Deref(x)
        | ExprKind::Cast(_, x)
        | ExprKind::SizeOfExpr(x)
        | ExprKind::Field(x, _)
        | ExprKind::ArrowField(x, _) => scan_expr(x, info),
        ExprKind::Binary(_, a, b)
        | ExprKind::Assign(a, b)
        | ExprKind::CompoundAssign(_, a, b)
        | ExprKind::Index(a, b) => {
            scan_expr(a, info);
            scan_expr(b, info);
        }
        ExprKind::Ternary(a, b, c) => {
            scan_expr(a, info);
            scan_expr(b, info);
            scan_expr(c, info);
        }
        ExprKind::Call(name, args) => {
            info.identifiers.insert(name.clone());
            for a in args {
                scan_expr(a, info);
            }
        }
        ExprKind::Spawn(name, arg) => {
            info.identifiers.insert(name.clone());
            if let Some(a) = arg {
                scan_expr(a, info);
            }
        }
        ExprKind::IntLit(_)
        | ExprKind::FloatLit(_)
        | ExprKind::StrLit(_)
        | ExprKind::BoolLit(_)
        | ExprKind::SizeOf(_) => {}
        ExprKind::Ident(name) => {
            info.identifiers.insert(name.clone());
        }
    }
}

fn map_op(op: BinOp) -> Option<BinaryOp> {
    Some(match op {
        BinOp::Add => BinaryOp::Add,
        BinOp::Sub => BinaryOp::Sub,
        BinOp::Mul => BinaryOp::Mul,
        BinOp::Div => BinaryOp::Div,
        BinOp::Mod => BinaryOp::Rem,
        BinOp::BitAnd => BinaryOp::And,
        BinOp::BitOr => BinaryOp::Or,
        BinOp::BitXor => BinaryOp::Xor,
        BinOp::Shl => BinaryOp::Shl,
        BinOp::Shr => BinaryOp::Shr,
        _ => return None,
    })
}

fn ast_op(op: BinaryOp) -> BinOp {
    match op {
        BinaryOp::Add => BinOp::Add,
        BinaryOp::Sub => BinOp::Sub,
        BinaryOp::Mul => BinOp::Mul,
        BinaryOp::Div => BinOp::Div,
        BinaryOp::Rem => BinOp::Mod,
        BinaryOp::And => BinOp::BitAnd,
        BinaryOp::Or => BinOp::BitOr,
        BinaryOp::Xor => BinOp::BitXor,
        BinaryOp::Shl => BinOp::Shl,
        BinaryOp::Shr => BinOp::Shr,
    }
}

fn expr_ok(e: &Expr, vars: &HashSet<String>) -> bool {
    match e {
        ExprKind::IntLit(_) => true,
        ExprKind::Ident(n) => vars.contains(n),
        ExprKind::Unary(UnOp::Neg | UnOp::BitNot, x) => expr_ok(x, vars),
        ExprKind::Binary(op, a, b) => map_op(*op).is_some() && expr_ok(a, vars) && expr_ok(b, vars),
        _ => false,
    }
}

/// Target variable and stored value of an assignment-like statement
/// (`x += e` becomes `x + e`, `x++` becomes `x + 1`).
fn assign_parts(e: &Expr, vars: &HashSet<String>) -> Option<(String, Expr)> {
    match e {
        ExprKind::Assign(lhs, rhs) => {
            let ExprKind::Ident(n) = &**lhs else {
                return None;
            };
            if vars.contains(n) && expr_ok(rhs, vars) {
                Some((n.clone(), (**rhs).clone()))
            } else {
                None
            }
        }
        ExprKind::CompoundAssign(op, lhs, rhs) => {
            let ExprKind::Ident(n) = &**lhs else {
                return None;
            };
            if !vars.contains(n) || map_op(*op).is_none() || !expr_ok(rhs, vars) {
                return None;
            }
            Some((
                n.clone(),
                ExprKind::Binary(*op, Box::new(ExprKind::Ident(n.clone())), rhs.clone()),
            ))
        }
        ExprKind::PostIncDec(x, is_inc) => {
            let ExprKind::Ident(n) = &**x else {
                return None;
            };
            if !vars.contains(n) {
                return None;
            }
            let op = if *is_inc { BinOp::Add } else { BinOp::Sub };
            Some((
                n.clone(),
                ExprKind::Binary(
                    op,
                    Box::new(ExprKind::Ident(n.clone())),
                    Box::new(ExprKind::IntLit(1)),
                ),
            ))
        }
        _ => None,
    }
}

fn is_eligible_stmt(s: &Stmt, vars: &HashSet<String>) -> bool {
    match &s.kind {
        StmtKind::VarDecl {
            ty: Type::I64,
            name,
            array_len: None,
            init,
        } => {
            vars.contains(name)
                && match init {
                    Some(e) => expr_ok(e, vars),
                    None => true,
                }
        }
        StmtKind::ExprStmt(e) => assign_parts(e, vars).is_some(),
        _ => false,
    }
}

fn optimize_stmts(
    stmts: Vec<Stmt>,
    vars: &HashSet<String>,
    reserved: &HashSet<String>,
    counter: &mut usize,
    report: &mut SsaPassReport,
) -> Vec<Stmt> {
    let mut out = Vec::with_capacity(stmts.len());
    let mut run: Vec<Stmt> = Vec::new();
    for s in stmts {
        if is_eligible_stmt(&s, vars) {
            run.push(s);
        } else {
            flush_run(&mut run, &mut out, vars, reserved, counter, report);
            out.push(optimize_nested(s, vars, reserved, counter, report));
        }
    }
    flush_run(&mut run, &mut out, vars, reserved, counter, report);
    out
}

fn optimize_nested(
    s: Stmt,
    vars: &HashSet<String>,
    reserved: &HashSet<String>,
    counter: &mut usize,
    report: &mut SsaPassReport,
) -> Stmt {
    let line = s.line;
    let kind = match s.kind {
        StmtKind::If {
            cond,
            then_branch,
            else_branch,
        } => {
            let then_branch = optimize_stmts(then_branch, vars, reserved, counter, report);
            let else_branch =
                else_branch.map(|b| optimize_stmts(b, vars, reserved, counter, report));
            StmtKind::If {
                cond,
                then_branch,
                else_branch,
            }
        }
        StmtKind::While { cond, body } => StmtKind::While {
            cond,
            body: optimize_stmts(body, vars, reserved, counter, report),
        },
        StmtKind::DoWhile { body, cond } => StmtKind::DoWhile {
            body: optimize_stmts(body, vars, reserved, counter, report),
            cond,
        },
        StmtKind::For {
            init,
            cond,
            step,
            body,
        } => StmtKind::For {
            init,
            cond,
            step,
            body: optimize_stmts(body, vars, reserved, counter, report),
        },
        StmtKind::Block(b) => StmtKind::Block(optimize_stmts(b, vars, reserved, counter, report)),
        StmtKind::Lock(b) => StmtKind::Lock(optimize_stmts(b, vars, reserved, counter, report)),
        StmtKind::Switch { subject, cases } => {
            let cases: Vec<_> = cases
                .into_iter()
                .map(|(label, body)| (label, optimize_stmts(body, vars, reserved, counter, report)))
                .collect();
            StmtKind::Switch { subject, cases }
        }
        other => other,
    };
    Stmt::new(kind, line)
}

fn flush_run(
    run: &mut Vec<Stmt>,
    out: &mut Vec<Stmt>,
    vars: &HashSet<String>,
    reserved: &HashSet<String>,
    counter: &mut usize,
    report: &mut SsaPassReport,
) {
    if run.is_empty() {
        return;
    }
    let stmts = std::mem::take(run);
    report.runs_considered += 1;
    match rewrite_run(&stmts, vars, reserved, counter) {
        Some((new_stmts, stats)) => {
            report.runs_rewritten += 1;
            add_stats(&mut report.stats, stats);
            out.extend(new_stmts);
        }
        None => out.extend(stmts),
    }
}

fn add_stats(total: &mut OptimizationStats, s: OptimizationStats) {
    total.constants_folded += s.constants_folded;
    total.copies_propagated += s.copies_propagated;
    total.phis_simplified += s.phis_simplified;
    total.common_subexpressions += s.common_subexpressions;
    total.dead_instructions_removed += s.dead_instructions_removed;
    total.strength_reduced += s.strength_reduced;
}

enum Atom {
    Const(i64),
    Var(String),
}

impl Atom {
    fn into_rvalue(self) -> RValue {
        match self {
            Atom::Const(c) => RValue::Constant(c),
            Atom::Var(v) => RValue::Variable(v),
        }
    }
}

#[derive(Default)]
struct Lowering {
    params: Vec<String>,
    defined: HashSet<String>,
    insts: Vec<PreInstruction>,
    temps: usize,
    assigned_order: Vec<String>,
    declared: HashSet<String>,
    final_index: HashMap<String, usize>,
    assignment_count: usize,
}

impl Lowering {
    fn read(&mut self, name: &str) -> Atom {
        if self.defined.insert(name.to_string()) {
            self.params.push(name.to_string());
        }
        Atom::Var(name.to_string())
    }

    fn binary(&mut self, op: BinaryOp, a: Atom, b: Atom) -> Atom {
        let name = format!("__ssat{}", self.temps);
        self.temps += 1;
        self.insts.push(PreInstruction::Assign {
            variable: name.clone(),
            value: RValue::Binary {
                op,
                lhs: Box::new(a.into_rvalue()),
                rhs: Box::new(b.into_rvalue()),
            },
        });
        self.defined.insert(name.clone());
        Atom::Var(name)
    }

    fn lower(&mut self, e: &Expr) -> Option<Atom> {
        match e {
            ExprKind::IntLit(n) => Some(Atom::Const(*n)),
            ExprKind::Ident(n) => Some(self.read(n)),
            ExprKind::Unary(UnOp::Neg, x) => {
                let a = self.lower(x)?;
                Some(self.binary(BinaryOp::Sub, Atom::Const(0), a))
            }
            ExprKind::Unary(UnOp::BitNot, x) => {
                let a = self.lower(x)?;
                Some(self.binary(BinaryOp::Xor, a, Atom::Const(-1)))
            }
            ExprKind::Binary(op, l, r) => {
                let op = map_op(*op)?;
                let a = self.lower(l)?;
                let b = self.lower(r)?;
                Some(self.binary(op, a, b))
            }
            _ => None,
        }
    }

    fn record_assign(&mut self, var: &str, value: RValue, declared: bool) {
        self.insts.push(PreInstruction::Assign {
            variable: var.to_string(),
            value,
        });
        self.defined.insert(var.to_string());
        if !self.final_index.contains_key(var) {
            self.assigned_order.push(var.to_string());
        }
        self.final_index
            .insert(var.to_string(), self.insts.len() - 1);
        self.assignment_count += 1;
        if declared {
            self.declared.insert(var.to_string());
        }
    }
}

/// Map every pre-SSA instruction to the SSA value its last emitted instruction
/// defines. Layout: Parameter -> 1 instruction, Assign(atom) -> 1 (Copy),
/// Assign(binary of atoms) -> 2 (Binary, Copy). `None` if the shape differs.
fn pre_instruction_ids(pre: &[PreInstruction], ssa: &[Instruction]) -> Option<Vec<ValueId>> {
    let is_atom = |r: &RValue| matches!(r, RValue::Constant(_) | RValue::Variable(_));
    let mut ids = Vec::with_capacity(pre.len());
    let mut cursor = 0usize;
    for p in pre {
        let width = match p {
            PreInstruction::Parameter { .. } => 1,
            PreInstruction::Assign {
                value: RValue::Binary { lhs, rhs, .. },
                ..
            } => {
                if !is_atom(lhs) || !is_atom(rhs) {
                    return None;
                }
                2
            }
            PreInstruction::Assign { .. } => 1,
        };
        cursor += width;
        let last = ssa.get(cursor.checked_sub(1)?)?;
        let shape_ok = match p {
            PreInstruction::Parameter { .. } => {
                matches!(last.kind, InstructionKind::Parameter { .. })
            }
            PreInstruction::Assign { .. } => matches!(last.kind, InstructionKind::Copy(_)),
        };
        if !shape_ok {
            return None;
        }
        ids.push(last.result);
    }
    if cursor != ssa.len() {
        return None;
    }
    Some(ids)
}

fn operand_expr(op: &Operand, exprs: &HashMap<ValueId, Expr>) -> Option<Expr> {
    match op {
        Operand::Constant(c) => Some(ExprKind::IntLit(*c)),
        Operand::Value(v) => exprs.get(v).cloned(),
    }
}

/// Lower, optimize and regenerate one run. `None` means "leave it alone".
fn rewrite_run(
    stmts: &[Stmt],
    vars: &HashSet<String>,
    reserved: &HashSet<String>,
    counter: &mut usize,
) -> Option<(Vec<Stmt>, OptimizationStats)> {
    let mut low = Lowering::default();
    for s in stmts {
        match &s.kind {
            StmtKind::VarDecl { name, init, .. } => {
                let value = match init {
                    Some(e) => low.lower(e)?.into_rvalue(),
                    None => RValue::Constant(0),
                };
                low.record_assign(name, value, true);
            }
            StmtKind::ExprStmt(e) => {
                let (target, rhs) = assign_parts(e, vars)?;
                let value = low.lower(&rhs)?.into_rvalue();
                low.record_assign(&target, value, false);
            }
            _ => return None,
        }
    }
    if low.assigned_order.is_empty() {
        return None;
    }

    let mut instructions: Vec<PreInstruction> = low
        .params
        .iter()
        .map(|p| PreInstruction::Parameter {
            variable: p.clone(),
        })
        .collect();
    let param_count = instructions.len();
    instructions.extend(low.insts.iter().cloned());
    let pre = PreSsaFunction {
        entry: 0,
        blocks: vec![PreBlock {
            id: 0,
            instructions: instructions.clone(),
            successors: vec![],
        }],
    };
    let mut ssa = pre.construct_ssa().ok()?;
    let ids = pre_instruction_ids(&instructions, &ssa.blocks[0].instructions)?;

    let mut roots: Vec<ValueId> = Vec::with_capacity(low.assigned_order.len());
    for v in &low.assigned_order {
        let idx = param_count + *low.final_index.get(v)?;
        roots.push(*ids.get(idx)?);
    }

    let count_binaries = |f: &crate::ssa::SsaFunction| {
        f.blocks[0]
            .instructions
            .iter()
            .filter(|i| matches!(i.kind, InstructionKind::Binary { .. }))
            .count()
    };
    let binaries_before = count_binaries(&ssa);
    let stats = ssa.optimize_with_roots(&roots).ok()?;
    let binaries_after = count_binaries(&ssa);
    let dead_store = low.assignment_count > low.assigned_order.len();
    if binaries_after >= binaries_before && !dead_store {
        return None; // nothing was actually saved
    }

    let mut exprs: HashMap<ValueId, Expr> = HashMap::new();
    let mut new_stmts: Vec<Stmt> = Vec::new();
    let run_line = stmts.first().map_or(0, |s| s.line);
    // Use a local counter so a failed rewrite does not consume temp names.
    let mut local = *counter;
    for ins in &ssa.blocks[0].instructions {
        match &ins.kind {
            InstructionKind::Parameter { variable } => {
                exprs.insert(ins.result, ExprKind::Ident(variable.clone()));
            }
            InstructionKind::Copy(op) => {
                let e = operand_expr(op, &exprs)?;
                exprs.insert(ins.result, e);
            }
            InstructionKind::Binary { op, lhs, rhs } => {
                let l = operand_expr(lhs, &exprs)?;
                let r = operand_expr(rhs, &exprs)?;
                let name = fresh_temp(&mut local, reserved)?;
                new_stmts.push(Stmt::new(
                    StmtKind::VarDecl {
                        ty: Type::I64,
                        name: name.clone(),
                        array_len: None,
                        init: Some(ExprKind::Binary(ast_op(*op), Box::new(l), Box::new(r))),
                    },
                    run_line,
                ));
                exprs.insert(ins.result, ExprKind::Ident(name));
            }
            InstructionKind::Phi { .. } => return None,
        }
    }

    let assigned: HashSet<String> = low.assigned_order.iter().cloned().collect();
    let mut finals: Vec<(String, Expr, bool)> = Vec::with_capacity(roots.len());
    for (var, root) in low.assigned_order.iter().zip(roots.iter()) {
        finals.push((
            var.clone(),
            exprs.get(root)?.clone(),
            low.declared.contains(var),
        ));
    }

    // Parallel-copy hazard: `a = b; b = a;` both read the *initial* values.
    let mut protect: HashMap<String, String> = HashMap::new();
    for (var, e, declared) in &finals {
        if let ExprKind::Ident(n) = e {
            let self_noop = n == var && !*declared;
            if assigned.contains(n) && !self_noop && !protect.contains_key(n) {
                protect.insert(n.clone(), fresh_temp(&mut local, reserved)?);
            }
        }
    }
    for var in &low.assigned_order {
        if let Some(tmp) = protect.get(var) {
            new_stmts.push(Stmt::new(
                StmtKind::VarDecl {
                    ty: Type::I64,
                    name: tmp.clone(),
                    array_len: None,
                    init: Some(ExprKind::Ident(var.clone())),
                },
                run_line,
            ));
        }
    }

    for (var, e, declared) in finals {
        if !declared {
            if let ExprKind::Ident(n) = &e {
                if *n == var {
                    continue; // `x = x`
                }
            }
        }
        let e = match e {
            ExprKind::Ident(n) if protect.contains_key(&n) => ExprKind::Ident(protect[&n].clone()),
            other => other,
        };
        if declared {
            new_stmts.push(Stmt::new(
                StmtKind::VarDecl {
                    ty: Type::I64,
                    name: var,
                    array_len: None,
                    init: Some(e),
                },
                run_line,
            ));
        } else {
            new_stmts.push(Stmt::new(
                StmtKind::ExprStmt(ExprKind::Assign(
                    Box::new(ExprKind::Ident(var)),
                    Box::new(e),
                )),
                run_line,
            ));
        }
    }
    *counter = local;
    Some((new_stmts, stats))
}

fn fresh_temp(counter: &mut usize, reserved: &HashSet<String>) -> Option<String> {
    loop {
        let name = format!("holycc_ssa_tmp{}", *counter);
        *counter = counter.checked_add(1)?;
        if !reserved.contains(&name) {
            return Some(name);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn eval(e: &Expr, env: &HashMap<String, i64>) -> i64 {
        match e {
            ExprKind::IntLit(n) => *n,
            ExprKind::Ident(n) => *env.get(n).unwrap_or_else(|| panic!("unbound variable {n}")),
            ExprKind::Unary(UnOp::Neg, x) => 0i64.wrapping_sub(eval(x, env)),
            ExprKind::Unary(UnOp::BitNot, x) => !eval(x, env),
            ExprKind::Binary(op, a, b) => {
                let (x, y) = (eval(a, env), eval(b, env));
                match op {
                    BinOp::Add => x.wrapping_add(y),
                    BinOp::Sub => x.wrapping_sub(y),
                    BinOp::Mul => x.wrapping_mul(y),
                    BinOp::Div => x.checked_div(y).unwrap_or(0),
                    BinOp::Mod => x.checked_rem(y).unwrap_or(0),
                    BinOp::BitAnd => x & y,
                    BinOp::BitOr => x | y,
                    BinOp::BitXor => x ^ y,
                    BinOp::Shl => {
                        if (0..64).contains(&y) {
                            x.wrapping_shl(y as u32)
                        } else {
                            0
                        }
                    }
                    BinOp::Shr => {
                        if (0..64).contains(&y) {
                            x.wrapping_shr(y as u32)
                        } else {
                            0
                        }
                    }
                    other => panic!("evaluator does not support {other:?}"),
                }
            }
            other => panic!("evaluator does not support {other:?}"),
        }
    }

    fn exec(stmts: &[Stmt], env: &mut HashMap<String, i64>) {
        for s in stmts {
            match &s.kind {
                StmtKind::VarDecl { name, init, .. } => {
                    let v = init.as_ref().map_or(0, |e| eval(e, env));
                    env.insert(name.clone(), v);
                }
                StmtKind::ExprStmt(ExprKind::Assign(lhs, rhs)) => {
                    let ExprKind::Ident(n) = &**lhs else {
                        panic!("bad target")
                    };
                    let v = eval(rhs, env);
                    env.insert(n.clone(), v);
                }
                StmtKind::ExprStmt(ExprKind::CompoundAssign(op, lhs, rhs)) => {
                    let ExprKind::Ident(n) = &**lhs else {
                        panic!("bad target")
                    };
                    let e = ExprKind::Binary(*op, lhs.clone(), rhs.clone());
                    let v = eval(&e, env);
                    env.insert(n.clone(), v);
                }
                StmtKind::ExprStmt(ExprKind::PostIncDec(x, inc)) => {
                    let ExprKind::Ident(n) = &**x else {
                        panic!("bad target")
                    };
                    let d = if *inc { 1 } else { -1 };
                    let v = env[n].wrapping_add(d);
                    env.insert(n.clone(), v);
                }
                other => panic!("evaluator does not support {other:?}"),
            }
        }
    }

    fn id(n: &str) -> Expr {
        ExprKind::Ident(n.to_string())
    }
    fn lit(n: i64) -> Expr {
        ExprKind::IntLit(n)
    }
    fn bin(op: BinOp, a: Expr, b: Expr) -> Expr {
        ExprKind::Binary(op, Box::new(a), Box::new(b))
    }
    fn decl(n: &str, e: Option<Expr>) -> Stmt {
        StmtKind::VarDecl {
            ty: Type::I64,
            name: n.to_string(),
            array_len: None,
            init: e,
        }
        .into()
    }
    fn assign(n: &str, e: Expr) -> Stmt {
        StmtKind::ExprStmt(ExprKind::Assign(Box::new(id(n)), Box::new(e))).into()
    }
    fn func(params: &[&str], body: Vec<Stmt>) -> FnDecl {
        FnDecl {
            name: "f".into(),
            ret: Type::I64,
            params: params
                .iter()
                .map(|p| Param {
                    ty: Type::I64,
                    name: p.to_string(),
                    default: None,
                })
                .collect(),
            body,
            is_extern: false,
        }
    }

    fn optimized(f: &FnDecl) -> (FnDecl, SsaPassReport) {
        let mut g = f.clone();
        let mut report = SsaPassReport::default();
        optimize_function(&mut g, &mut report);
        (g, report)
    }

    fn same_behaviour(f: &FnDecl, initial: &[(&str, i64)]) {
        let (g, _) = optimized(f);
        let mut a: HashMap<String, i64> =
            initial.iter().map(|(k, v)| (k.to_string(), *v)).collect();
        let mut b = a.clone();
        exec(&f.body, &mut a);
        exec(&g.body, &mut b);
        for (k, v) in &a {
            assert_eq!(b.get(k), Some(v), "variable {k} differs after optimization");
        }
    }

    #[test]
    fn common_subexpression_across_statements_is_removed() {
        let f = func(
            &["x", "y"],
            vec![
                decl("a", Some(bin(BinOp::Mul, id("x"), id("y")))),
                decl("b", Some(bin(BinOp::Mul, id("y"), id("x")))),
            ],
        );
        let (g, report) = optimized(&f);
        assert_eq!(report.runs_rewritten, 1);
        assert!(report.stats.common_subexpressions >= 1);
        let temps = g
            .body
            .iter()
            .filter(|s| {
                matches!(&s.kind, StmtKind::VarDecl { name, .. } if name.starts_with("holycc_ssa_tmp"))
            })
            .count();
        assert_eq!(temps, 1, "one multiplication should remain: {:?}", g.body);
        same_behaviour(&f, &[("x", 6), ("y", 7)]);
    }

    #[test]
    fn constants_fold_across_statements() {
        let f = func(
            &[],
            vec![
                decl("a", Some(lit(2))),
                decl("b", Some(bin(BinOp::Add, id("a"), lit(3)))),
                decl("c", Some(bin(BinOp::Mul, id("b"), id("b")))),
            ],
        );
        let (g, report) = optimized(&f);
        assert_eq!(report.runs_rewritten, 1);
        assert!(g.body.iter().any(
            |s| matches!(&s.kind, StmtKind::VarDecl { name, init: Some(ExprKind::IntLit(25)), .. } if name == "c")
        ));
        same_behaviour(&f, &[]);
    }

    #[test]
    fn dead_store_is_dropped() {
        let f = func(&[], vec![decl("x", Some(lit(1))), assign("x", lit(2))]);
        let (g, report) = optimized(&f);
        assert_eq!(report.runs_rewritten, 1);
        assert_eq!(g.body.len(), 1);
        same_behaviour(&f, &[]);
    }

    #[test]
    fn generated_temporary_names_do_not_shadow_source_identifiers() {
        let f = func(
            &["x", "y"],
            vec![
                decl("a", Some(bin(BinOp::Mul, id("x"), id("y")))),
                decl("b", Some(bin(BinOp::Mul, id("x"), id("y")))),
                decl("holycc_ssa_tmp0", Some(bin(BinOp::Add, id("x"), lit(1)))),
            ],
        );
        let (g, report) = optimized(&f);
        assert_eq!(report.runs_rewritten, 1);
        assert!(g.body.iter().any(
            |s| matches!(&s.kind, StmtKind::VarDecl { name, .. } if name == "holycc_ssa_tmp0")
        ));
        let generated: Vec<_> = g
            .body
            .iter()
            .filter_map(|s| match &s.kind {
                StmtKind::VarDecl { name, .. } if name.starts_with("holycc_ssa_tmp") => Some(name),
                _ => None,
            })
            .collect();
        assert_eq!(
            generated
                .iter()
                .filter(|name| **name == "holycc_ssa_tmp0")
                .count(),
            1
        );
        same_behaviour(&f, &[("x", -5), ("y", 7)]);
    }

    #[test]
    fn swap_is_not_broken_by_parallel_copy_hazard() {
        let f = func(
            &["a", "b"],
            vec![
                decl("u", Some(bin(BinOp::Add, id("a"), id("b")))),
                decl("w", Some(bin(BinOp::Add, id("a"), id("b")))),
                decl("t", Some(id("a"))),
                assign("a", id("b")),
                assign("b", id("t")),
            ],
        );
        let (_, report) = optimized(&f);
        assert_eq!(report.runs_rewritten, 1);
        same_behaviour(&f, &[("a", 3), ("b", 11)]);
    }

    #[test]
    fn division_by_zero_is_not_folded_away() {
        let f = func(
            &["x"],
            vec![
                decl("a", Some(bin(BinOp::Div, lit(9), lit(0)))),
                decl("b", Some(bin(BinOp::Add, id("x"), lit(1)))),
                decl("c", Some(bin(BinOp::Add, id("x"), lit(1)))),
            ],
        );
        let (g, _) = optimized(&f);
        let has_div = g.body.iter().any(|s| {
            matches!(
                &s.kind,
                StmtKind::VarDecl {
                    init: Some(ExprKind::Binary(BinOp::Div, _, _)),
                    ..
                }
            )
        });
        assert!(has_div, "9 / 0 must stay in the program: {:?}", g.body);
    }

    #[test]
    fn address_taken_variables_are_excluded() {
        let f = func(
            &["x"],
            vec![decl("p", Some(ExprKind::AddrOf(Box::new(id("x")))))],
        );
        assert!(!eligible_variables(&f).0.contains("x"));
    }

    #[test]
    fn duplicate_names_are_excluded() {
        let f = func(
            &["x"],
            vec![StmtKind::Block(vec![decl("x", Some(lit(1)))]).into()],
        );
        assert!(!eligible_variables(&f).0.contains("x"));
    }

    struct Lcg(u64);
    impl Lcg {
        fn next(&mut self) -> u64 {
            self.0 = self
                .0
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            self.0 >> 33
        }
        fn below(&mut self, n: u64) -> u64 {
            self.next() % n
        }
    }

    fn random_expr(rng: &mut Lcg, visible: &[String], depth: u32) -> Expr {
        if depth == 0 || rng.below(4) == 0 {
            return if rng.below(3) == 0 {
                lit(rng.below(13) as i64 - 3)
            } else {
                id(&visible[rng.below(visible.len() as u64) as usize])
            };
        }
        match rng.below(12) {
            0 => ExprKind::Unary(UnOp::Neg, Box::new(random_expr(rng, visible, depth - 1))),
            1 => ExprKind::Unary(UnOp::BitNot, Box::new(random_expr(rng, visible, depth - 1))),
            k => {
                let op = [
                    BinOp::Add,
                    BinOp::Sub,
                    BinOp::Mul,
                    BinOp::BitAnd,
                    BinOp::BitOr,
                    BinOp::BitXor,
                    BinOp::Div,
                    BinOp::Mod,
                    BinOp::Shl,
                    BinOp::Shr,
                ][(k - 2) as usize];
                bin(
                    op,
                    random_expr(rng, visible, depth - 1),
                    random_expr(rng, visible, depth - 1),
                )
            }
        }
    }

    #[test]
    fn random_straight_line_programs_keep_their_behaviour() {
        let mut rewritten_total = 0;
        for seed in 0..600u64 {
            let mut rng = Lcg(seed + 1);
            let mut visible: Vec<String> = ["a", "b", "c"].iter().map(|s| s.to_string()).collect();
            let mut body = Vec::new();
            let mut next_decl = 0;
            for _ in 0..(3 + rng.below(8)) {
                match rng.below(5) {
                    0 | 1 => {
                        let name = format!("t{next_decl}");
                        next_decl += 1;
                        let e = random_expr(&mut rng, &visible, 3);
                        body.push(decl(&name, Some(e)));
                        visible.push(name);
                    }
                    2 => {
                        let target = visible[rng.below(visible.len() as u64) as usize].clone();
                        body.push(assign(&target, random_expr(&mut rng, &visible, 3)));
                    }
                    3 => {
                        let target = visible[rng.below(visible.len() as u64) as usize].clone();
                        let op = [BinOp::Add, BinOp::Sub, BinOp::Mul, BinOp::BitXor]
                            [rng.below(4) as usize];
                        body.push(
                            StmtKind::ExprStmt(ExprKind::CompoundAssign(
                                op,
                                Box::new(id(&target)),
                                Box::new(random_expr(&mut rng, &visible, 2)),
                            ))
                            .into(),
                        );
                    }
                    _ => {
                        let target = visible[rng.below(visible.len() as u64) as usize].clone();
                        body.push(
                            StmtKind::ExprStmt(ExprKind::PostIncDec(
                                Box::new(id(&target)),
                                rng.below(2) == 0,
                            ))
                            .into(),
                        );
                    }
                }
            }
            let f = func(&["a", "b", "c"], body);
            let (_, report) = optimized(&f);
            rewritten_total += report.runs_rewritten;
            let init = [
                ("a", rng.below(21) as i64 - 10),
                ("b", rng.below(21) as i64 - 10),
                ("c", rng.below(5) as i64),
            ];
            same_behaviour(&f, &init);
        }
        assert!(
            rewritten_total > 0,
            "the differential test never exercised a rewrite"
        );
    }
}
