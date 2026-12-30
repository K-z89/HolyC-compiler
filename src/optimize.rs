//! A small optimization pass: constant folding over the expression tree.
//! Runs before codegen so the generated C already has `2 + 3` collapsed to
//! `5`, dead comparisons like `1 == 1` collapsed to `true`, etc. This is a
//! source-level simplification, not a substitute for -O2 (which gcc/clang
//! still applies on top), but it does shrink and clean up the emitted C and
//! lets obviously-constant conditions become visible to the C compiler's
//! own optimizer earlier.

use crate::ast::*;

pub fn fold_constants_program(program: Vec<TopLevel>) -> Vec<TopLevel> {
    program.into_iter().map(fold_top_level).collect()
}

fn fold_top_level(item: TopLevel) -> TopLevel {
    match item {
        TopLevel::Fn(mut f) => {
            f.body = fold_stmts(f.body);
            TopLevel::Fn(f)
        }
        TopLevel::Global {
            ty,
            name,
            array_len,
            init,
        } => TopLevel::Global {
            ty,
            name,
            array_len,
            init: init.map(fold_expr),
        },
        other => other,
    }
}

fn fold_stmts(stmts: Vec<Stmt>) -> Vec<Stmt> {
    stmts.into_iter().map(fold_stmt).collect()
}

fn fold_stmt(s: Stmt) -> Stmt {
    let line = s.line;
    let kind = fold_stmt_kind(s.kind);
    Stmt::new(kind, line)
}

fn fold_stmt_kind(s: StmtKind) -> StmtKind {
    match s {
        StmtKind::ExprStmt(e) => StmtKind::ExprStmt(fold_expr(e)),
        StmtKind::VarDecl {
            ty,
            name,
            array_len,
            init,
        } => StmtKind::VarDecl {
            ty,
            name,
            array_len,
            init: init.map(fold_expr),
        },
        StmtKind::If {
            cond,
            then_branch,
            else_branch,
        } => {
            let cond = fold_expr(cond);
            let then_branch = fold_stmts(then_branch);
            let else_branch = else_branch.map(fold_stmts);
            // Dead-branch elimination: once the condition folds down to a
            // literal, we statically know which side runs, so collapse the
            // `if` into just that branch's statements instead of emitting a
            // runtime check for something that's already decided.
            match &cond {
                ExprKind::IntLit(v) if *v != 0 => return StmtKind::Block(then_branch),
                ExprKind::IntLit(_) => return StmtKind::Block(else_branch.unwrap_or_default()),
                ExprKind::BoolLit(true) => return StmtKind::Block(then_branch),
                ExprKind::BoolLit(false) => {
                    return StmtKind::Block(else_branch.unwrap_or_default())
                }
                _ => {}
            }
            StmtKind::If {
                cond,
                then_branch,
                else_branch,
            }
        }
        StmtKind::While { cond, body } => {
            let cond = fold_expr(cond);
            // A loop whose condition is statically false never runs at all.
            if matches!(cond, ExprKind::IntLit(0) | ExprKind::BoolLit(false)) {
                return StmtKind::Block(Vec::new());
            }
            StmtKind::While {
                cond,
                body: fold_stmts(body),
            }
        }
        StmtKind::DoWhile { body, cond } => StmtKind::DoWhile {
            body: fold_stmts(body),
            cond: fold_expr(cond),
        },
        StmtKind::For {
            init,
            cond,
            step,
            body,
        } => StmtKind::For {
            init: init.map(|b| Box::new(fold_stmt(*b))),
            cond: cond.map(fold_expr),
            step: step.map(fold_expr),
            body: fold_stmts(body),
        },
        StmtKind::Return(e) => StmtKind::Return(e.map(fold_expr)),
        StmtKind::Block(stmts) => StmtKind::Block(fold_stmts(stmts)),
        StmtKind::Switch { subject, cases } => StmtKind::Switch {
            subject: fold_expr(subject),
            cases: cases.into_iter().map(|(l, b)| (l, fold_stmts(b))).collect(),
        },
        StmtKind::Try { body, catch_body } => StmtKind::Try {
            body: fold_stmts(body),
            catch_body: fold_stmts(catch_body),
        },
        StmtKind::Throw(v) => StmtKind::Throw(v.map(fold_expr)),
        StmtKind::Lock(body) => StmtKind::Lock(fold_stmts(body)),
        StmtKind::Asm(parts) => StmtKind::Asm(parts),
        other @ (StmtKind::Break | StmtKind::Continue | StmtKind::Goto(_) | StmtKind::Label(_)) => {
            other
        }
    }
}

fn fold_expr(e: Expr) -> Expr {
    match e {
        ExprKind::Binary(op, l, r) => {
            let l = fold_expr(*l);
            let r = fold_expr(*r);
            if let (ExprKind::IntLit(a), ExprKind::IntLit(b)) = (&l, &r) {
                if let Some(folded) = fold_int_binop(op, *a, *b) {
                    return folded;
                }
            }
            ExprKind::Binary(op, Box::new(l), Box::new(r))
        }
        ExprKind::Unary(op, inner) => {
            let inner = fold_expr(*inner);
            match inner {
                ExprKind::IntLit(v) => {
                    let folded = match op {
                        UnOp::Neg => v.checked_neg().map(ExprKind::IntLit),
                        UnOp::BitNot => Some(ExprKind::IntLit(!v)),
                        UnOp::Not => Some(ExprKind::BoolLit(v == 0)),
                    };
                    folded.unwrap_or_else(|| ExprKind::Unary(op, Box::new(ExprKind::IntLit(v))))
                }
                other => ExprKind::Unary(op, Box::new(other)),
            }
        }
        ExprKind::Ternary(c, t, f) => {
            let c = fold_expr(*c);
            let t = fold_expr(*t);
            let f = fold_expr(*f);
            match &c {
                ExprKind::IntLit(v) => {
                    if *v != 0 {
                        t
                    } else {
                        f
                    }
                }
                ExprKind::BoolLit(b) => {
                    if *b {
                        t
                    } else {
                        f
                    }
                }
                _ => ExprKind::Ternary(Box::new(c), Box::new(t), Box::new(f)),
            }
        }
        ExprKind::Assign(l, r) => {
            ExprKind::Assign(Box::new(fold_expr(*l)), Box::new(fold_expr(*r)))
        }
        ExprKind::CompoundAssign(op, l, r) => {
            ExprKind::CompoundAssign(op, Box::new(fold_expr(*l)), Box::new(fold_expr(*r)))
        }
        ExprKind::Call(name, args) => {
            ExprKind::Call(name, args.into_iter().map(fold_expr).collect())
        }
        ExprKind::Spawn(name, arg) => ExprKind::Spawn(name, arg.map(|a| Box::new(fold_expr(*a)))),
        ExprKind::Index(e, i) => ExprKind::Index(Box::new(fold_expr(*e)), Box::new(fold_expr(*i))),
        ExprKind::Field(e, n) => ExprKind::Field(Box::new(fold_expr(*e)), n),
        ExprKind::ArrowField(e, n) => ExprKind::ArrowField(Box::new(fold_expr(*e)), n),
        ExprKind::AddrOf(e) => ExprKind::AddrOf(Box::new(fold_expr(*e))),
        ExprKind::Deref(e) => ExprKind::Deref(Box::new(fold_expr(*e))),
        ExprKind::Cast(ty, e) => ExprKind::Cast(ty, Box::new(fold_expr(*e))),
        ExprKind::PostIncDec(e, inc) => ExprKind::PostIncDec(Box::new(fold_expr(*e)), inc),
        leaf => leaf,
    }
}

fn fold_int_binop(op: BinOp, a: i64, b: i64) -> Option<Expr> {
    Some(match op {
        BinOp::Add => ExprKind::IntLit(a.wrapping_add(b)),
        BinOp::Sub => ExprKind::IntLit(a.wrapping_sub(b)),
        BinOp::Mul => ExprKind::IntLit(a.wrapping_mul(b)),
        // checked_* also protects the signed MIN / -1 overflow case.
        // If folding is not representable, preserve the original runtime expression.
        BinOp::Div => {
            let v = a.checked_div(b)?;
            ExprKind::IntLit(v)
        }
        BinOp::Mod => {
            let v = a.checked_rem(b)?;
            ExprKind::IntLit(v)
        }
        BinOp::Pow => {
            let v = u32::try_from(b).ok().and_then(|e| a.checked_pow(e))?;
            ExprKind::IntLit(v)
        }
        BinOp::BitAnd => ExprKind::IntLit(a & b),
        BinOp::BitOr => ExprKind::IntLit(a | b),
        BinOp::BitXor => ExprKind::IntLit(a ^ b),
        // Shifts by a negative amount or by >= the bit width are undefined in C;
        // leave them to the runtime instead of inventing a folded value.
        BinOp::Shl | BinOp::Shr if !(0..64).contains(&b) => return None,
        BinOp::Shl => ExprKind::IntLit(a.wrapping_shl(b as u32)),
        BinOp::Shr => ExprKind::IntLit(a.wrapping_shr(b as u32)),
        BinOp::Eq => ExprKind::BoolLit(a == b),
        BinOp::Ne => ExprKind::BoolLit(a != b),
        BinOp::Lt => ExprKind::BoolLit(a < b),
        BinOp::Gt => ExprKind::BoolLit(a > b),
        BinOp::Le => ExprKind::BoolLit(a <= b),
        BinOp::Ge => ExprKind::BoolLit(a >= b),
        BinOp::And => ExprKind::BoolLit(a != 0 && b != 0),
        BinOp::Or => ExprKind::BoolLit(a != 0 || b != 0),
    })
}

#[cfg(test)]
mod tests {
    use super::fold_constants_program;
    use crate::ast::{BinOp, Expr, ExprKind, FnDecl, StmtKind, TopLevel, Type, UnOp};

    fn expression_after_fold(expr: Expr) -> Expr {
        let program = vec![TopLevel::Fn(FnDecl {
            name: "test".into(),
            ret: Type::I64,
            params: vec![],
            body: vec![StmtKind::Return(Some(expr)).into()],
            is_extern: false,
        })];
        let folded = fold_constants_program(program);
        match &folded[0] {
            TopLevel::Fn(f) => match &f.body[0].kind {
                StmtKind::Return(Some(e)) => e.clone(),
                _ => panic!("expected return expression"),
            },
            _ => panic!("expected function"),
        }
    }

    #[test]
    fn folds_integer_addition() {
        assert_eq!(
            expression_after_fold(ExprKind::Binary(
                BinOp::Add,
                Box::new(ExprKind::IntLit(2)),
                Box::new(ExprKind::IntLit(3))
            )),
            ExprKind::IntLit(5)
        );
    }

    #[test]
    fn preserves_signed_division_overflow_for_runtime() {
        let expr = ExprKind::Binary(
            BinOp::Div,
            Box::new(ExprKind::IntLit(i64::MIN)),
            Box::new(ExprKind::IntLit(-1)),
        );
        assert!(matches!(
            expression_after_fold(expr),
            ExprKind::Binary(BinOp::Div, _, _)
        ));
    }

    #[test]
    fn preserves_negation_overflow_for_runtime() {
        let expr = ExprKind::Unary(UnOp::Neg, Box::new(ExprKind::IntLit(i64::MIN)));
        assert!(matches!(
            expression_after_fold(expr),
            ExprKind::Unary(UnOp::Neg, _)
        ));
    }

    #[test]
    fn folds_in_range_shift() {
        assert_eq!(
            expression_after_fold(ExprKind::Binary(
                BinOp::Shl,
                Box::new(ExprKind::IntLit(1)),
                Box::new(ExprKind::IntLit(4))
            )),
            ExprKind::IntLit(16)
        );
    }

    #[test]
    fn preserves_out_of_range_shift_for_runtime() {
        for amount in [-1, 64, 100] {
            let expr = ExprKind::Binary(
                BinOp::Shl,
                Box::new(ExprKind::IntLit(1)),
                Box::new(ExprKind::IntLit(amount)),
            );
            assert!(matches!(
                expression_after_fold(expr),
                ExprKind::Binary(BinOp::Shl, _, _)
            ));
        }
    }
}
