#![allow(clippy::possible_missing_else)] // dense one-line style: sequential `if ... { return }` statements
//! Conservative type checking for the currently supported HolyC AST.
use crate::ast::*;
use anyhow::{bail, Result};
use std::collections::HashMap;

#[derive(Clone)]
struct Signature {
    ret: Type,
    params: Vec<Type>,
    required: usize,
}

pub fn validate(program: &[TopLevel]) -> Result<()> {
    let mut globals = HashMap::new();
    let mut functions = HashMap::new();
    let mut classes = HashMap::new();
    for item in program {
        match item {
            TopLevel::Global {
                ty,
                name,
                array_len,
                ..
            } => {
                let effective = if let Some(n) = array_len {
                    Type::Array(Box::new(ty.clone()), *n)
                } else {
                    ty.clone()
                };
                globals.insert(name.clone(), effective);
            }
            TopLevel::Fn(f) => {
                functions.entry(f.name.clone()).or_insert(Signature {
                    ret: f.ret.clone(),
                    params: f.params.iter().map(|p| p.ty.clone()).collect(),
                    required: f.params.iter().take_while(|p| p.default.is_none()).count(),
                });
            }
            TopLevel::Class(_) => {}
            TopLevel::Import(_) => {}
        }
    }
    // Class fields include inherited ones (ancestors first). Cycle-safe:
    // semantic validation rejects cycles, but this pass also stands alone.
    {
        let decls: HashMap<&str, &ClassDecl> = program
            .iter()
            .filter_map(|item| match item {
                TopLevel::Class(c) => Some((c.name.as_str(), c)),
                _ => None,
            })
            .collect();
        fn collect_fields(
            decls: &HashMap<&str, &ClassDecl>,
            c: &ClassDecl,
            seen: &mut std::collections::HashSet<String>,
            out: &mut HashMap<String, Type>,
        ) {
            if !seen.insert(c.name.clone()) {
                return;
            }
            if let Some(parent) = c.parent.as_deref().and_then(|n| decls.get(n)) {
                collect_fields(decls, parent, seen, out);
            }
            for f in &c.fields {
                out.insert(
                    f.name.clone(),
                    if let Some(n) = f.array_len {
                        Type::Array(Box::new(f.ty.clone()), n)
                    } else {
                        f.ty.clone()
                    },
                );
            }
        }
        for c in decls.values() {
            let mut fields = HashMap::new();
            collect_fields(
                &decls,
                c,
                &mut std::collections::HashSet::new(),
                &mut fields,
            );
            classes.insert(c.name.clone(), fields);
        }
    }
    for item in program {
        match item {
            TopLevel::Fn(f) if !(f.is_extern && f.body.is_empty()) => {
                let mut c = Checker {
                    name: &f.name,
                    ret: &f.ret,
                    globals: &globals,
                    functions: &functions,
                    classes: &classes,
                    scopes: vec![HashMap::new()],
                };
                for p in &f.params {
                    c.scopes[0].insert(p.name.clone(), p.ty.clone());
                }
                c.stmts(&f.body)?;
            }
            TopLevel::Global {
                ty,
                name,
                array_len,
                init: Some(e),
            } => {
                let effective_ty = if let Some(n) = array_len {
                    Type::Array(Box::new(ty.clone()), *n)
                } else {
                    ty.clone()
                };
                let c = Checker {
                    name,
                    ret: &Type::U0,
                    globals: &globals,
                    functions: &functions,
                    classes: &classes,
                    scopes: vec![HashMap::new()],
                };
                let got = c.expr(e)?;
                if !init_compatible(&effective_ty, e, &got) {
                    bail!(
                        "global '{}': initializer {:?} is incompatible with {:?}",
                        name,
                        got,
                        ty
                    );
                }
            }
            _ => {}
        }
    }
    Ok(())
}
struct Checker<'a> {
    name: &'a str,
    ret: &'a Type,
    globals: &'a HashMap<String, Type>,
    functions: &'a HashMap<String, Signature>,
    classes: &'a HashMap<String, HashMap<String, Type>>,
    scopes: Vec<HashMap<String, Type>>,
}
impl Checker<'_> {
    fn err(&self, s: impl std::fmt::Display) -> anyhow::Error {
        anyhow::anyhow!("function '{}': {}", self.name, s)
    }
    fn lookup(&self, n: &str) -> Option<Type> {
        self.scopes
            .iter()
            .rev()
            .find_map(|s| s.get(n).cloned())
            .or_else(|| self.globals.get(n).cloned())
            .or(Some(Type::I64))
    }
    fn expr(&self, e: &Expr) -> Result<Type> {
        use ExprKind::*;
        match e {
            IntLit(_) => Ok(Type::I64),
            FloatLit(_) => Ok(Type::F64),
            StrLit(_) => Ok(Type::Ptr(Box::new(Type::U8))),
            BoolLit(_) => Ok(Type::Bool),
            Ident(n) => self
                .lookup(n)
                .ok_or_else(|| self.err(format!("cannot infer type of identifier '{}'", n))),
            SizeOf(_) => Ok(Type::U64),
            SizeOfExpr(x) => {
                self.expr(x)?;
                Ok(Type::U64)
            }
            Cast(t, x) => {
                self.expr(x)?;
                Ok(t.clone())
            }
            AddrOf(x) => {
                if !lvalue(x) {
                    return Err(self.err("address-of operand is not an lvalue"));
                }
                Ok(Type::Ptr(Box::new(self.expr(x)?)))
            }
            Deref(x) => match self.expr(x)? {
                Type::Ptr(t) => Ok(*t),
                t => Err(self.err(format!("cannot dereference {:?}", t))),
            },
            Index(a, i) => {
                let at = self.expr(a)?;
                let it = self.expr(i)?;
                if !integer(&it) {
                    return Err(self.err("array index must be integer"));
                }
                match at {
                    Type::Array(t, _) | Type::Ptr(t) => Ok(*t),
                    t => Err(self.err(format!("cannot index {:?}", t))),
                }
            }
            Field(a, n) => self.field(self.expr(a)?, n, false),
            ArrowField(a, n) => self.field(self.expr(a)?, n, true),
            Unary(op, x) => {
                let t = self.expr(x)?;
                match op {
                    UnOp::Not => Ok(Type::Bool),
                    UnOp::Neg if numeric(&t) => Ok(t),
                    UnOp::BitNot if integer(&t) => Ok(t),
                    _ => Err(self.err(format!("invalid unary operation on {:?}", t))),
                }
            }
            PostIncDec(x, _) => {
                let t = self.expr(x)?;
                if !lvalue(x) {
                    return Err(self.err("increment/decrement target is not an lvalue"));
                }
                if numeric(&t) || matches!(t, Type::Ptr(_)) {
                    Ok(t)
                } else {
                    Err(self.err("increment/decrement requires numeric or pointer"))
                }
            }
            Binary(op, a, b) => {
                let x = self.expr(a)?;
                let y = self.expr(b)?;
                self.binary(*op, &x, &y)
            }
            Assign(a, b) => {
                let x = self.expr(a)?;
                let y = self.expr(b)?;
                if !lvalue(a) {
                    return Err(self.err("assignment target is not an lvalue"));
                }
                if matches!(x, Type::Array(_, _)) {
                    return Err(self.err("arrays cannot be assigned"));
                }
                if !compatible(&x, &y) {
                    return Err(self.err(format!("cannot assign {:?} to {:?}", y, x)));
                }
                Ok(x)
            }
            CompoundAssign(op, a, b) => {
                let x = self.expr(a)?;
                let y = self.expr(b)?;
                if !lvalue(a) {
                    return Err(self.err("compound assignment target is not an lvalue"));
                }
                self.binary(*op, &x, &y)?;
                Ok(x)
            }
            Ternary(c, a, b) => {
                if !scalar(&self.expr(c)?) {
                    return Err(self.err("ternary condition must be scalar"));
                }
                let x = self.expr(a)?;
                let y = self.expr(b)?;
                if compatible(&x, &y) {
                    Ok(x)
                } else if compatible(&y, &x) {
                    Ok(y)
                } else {
                    Err(self.err("incompatible ternary branches"))
                }
            }
            Spawn(_, arg) => {
                if let Some(a) = arg {
                    self.expr(a)?;
                }
                Ok(Type::I64)
            }
            Call(n, args) => {
                if let Some(sig) = self.functions.get(n) {
                    if args.len() > sig.params.len() || args.len() < sig.required {
                        return Err(self.err(format!(
                            "{} expects {}..{} arguments, got {}",
                            n,
                            sig.required,
                            sig.params.len(),
                            args.len()
                        )));
                    }
                    for (i, a) in args.iter().enumerate() {
                        let got = self.expr(a)?;
                        if !compatible(&sig.params[i], &got) {
                            return Err(self.err(format!(
                                "argument {} to '{}': expected {:?}, got {:?}",
                                i + 1,
                                n,
                                sig.params[i],
                                got
                            )));
                        }
                    }
                    Ok(sig.ret.clone())
                } else {
                    for a in args {
                        self.expr(a)?;
                    }
                    Ok(Type::I64)
                }
            }
        }
    }
    fn field(&self, base: Type, n: &str, ptr: bool) -> Result<Type> {
        let t = if ptr {
            match base {
                Type::Ptr(t) => *t,
                t => return Err(self.err(format!("arrow access requires pointer, got {:?}", t))),
            }
        } else {
            base
        };
        let Type::Named(c) = t else {
            return Err(self.err(format!("field access on non-aggregate {:?}", t)));
        };
        self.classes
            .get(&c)
            .and_then(|f| f.get(n))
            .cloned()
            .ok_or_else(|| self.err(format!("unknown field '{}.{}'", c, n)))
    }
    fn binary(&self, op: BinOp, a: &Type, b: &Type) -> Result<Type> {
        use BinOp::*;
        match op {
            Eq | Ne | Lt | Gt | Le | Ge if compatible(a, b) || compatible(b, a) => Ok(Type::Bool),
            And | Or if scalar(a) && scalar(b) => Ok(Type::Bool),
            Add | Sub if matches!(a, Type::Ptr(_)) && integer(b) => Ok(a.clone()),
            Add if integer(a) && matches!(b, Type::Ptr(_)) => Ok(b.clone()),
            Add | Sub | Mul | Div | Mod | BitAnd | BitOr | BitXor | Shl | Shr | Pow => {
                if !numeric(a) || !numeric(b) {
                    return Err(self.err(format!("operator {:?} requires numeric operands", op)));
                }
                if matches!(op, Mod | BitAnd | BitOr | BitXor | Shl | Shr)
                    && (!integer(a) || !integer(b))
                {
                    return Err(self.err(format!("operator {:?} requires integers", op)));
                }
                Ok(if *a == Type::F64 || *b == Type::F64 {
                    Type::F64
                } else if *a == Type::U64 || *b == Type::U64 {
                    Type::U64
                } else {
                    Type::I64
                })
            }
            _ => Err(self.err(format!("invalid operands {:?} and {:?} for {:?}", a, b, op))),
        }
    }
    fn nested(&mut self, b: &[Stmt]) -> Result<()> {
        self.scopes.push(HashMap::new());
        let r = self.stmts(b);
        self.scopes.pop();
        r
    }
    fn stmts(&mut self, ss: &[Stmt]) -> Result<()> {
        for s in ss {
            match &s.kind {
                StmtKind::VarDecl {
                    ty,
                    name,
                    array_len,
                    init,
                } => {
                    let effective = if let Some(n) = array_len {
                        Type::Array(Box::new(ty.clone()), *n)
                    } else {
                        ty.clone()
                    };
                    self.scopes
                        .last_mut()
                        .unwrap()
                        .insert(name.clone(), effective.clone());
                    if let Some(e) = init {
                        let got = self.expr(e)?;
                        if !init_compatible(&effective, e, &got) {
                            return Err(self.err(format!(
                                "initializer for '{}': {:?} incompatible with {:?}",
                                name, got, effective
                            )));
                        }
                    }
                }
                StmtKind::ExprStmt(e) => {
                    self.expr(e)?;
                }
                StmtKind::If {
                    cond,
                    then_branch,
                    else_branch,
                } => {
                    if !scalar(&self.expr(cond)?) {
                        return Err(self.err("if condition must be scalar"));
                    }
                    self.nested(then_branch)?;
                    if let Some(b) = else_branch {
                        self.nested(b)?;
                    }
                }
                StmtKind::While { cond, body } => {
                    if !scalar(&self.expr(cond)?) {
                        return Err(self.err("while condition must be scalar"));
                    }
                    self.nested(body)?;
                }
                StmtKind::DoWhile { body, cond } => {
                    self.nested(body)?;
                    if !scalar(&self.expr(cond)?) {
                        return Err(self.err("do-while condition must be scalar"));
                    }
                }
                StmtKind::For {
                    init,
                    cond,
                    step,
                    body,
                } => {
                    self.scopes.push(HashMap::new());
                    if let Some(i) = init {
                        self.stmts(std::slice::from_ref(i.as_ref()))?;
                    }
                    if let Some(c) = cond {
                        if !scalar(&self.expr(c)?) {
                            return Err(self.err("for condition must be scalar"));
                        }
                    }
                    if let Some(e) = step {
                        self.expr(e)?;
                    }
                    self.nested(body)?;
                    self.scopes.pop();
                }
                StmtKind::Return(v) => match (self.ret, v) {
                    (Type::U0 | Type::I0, None) => {}
                    (Type::U0 | Type::I0, Some(_)) => {
                        return Err(self.err("void function cannot return a value"))
                    }
                    (_, None) => return Err(self.err("non-void function must return a value")),
                    (t, Some(e)) => {
                        let got = self.expr(e)?;
                        if !compatible(t, &got) {
                            return Err(
                                self.err(format!("return {:?} incompatible with {:?}", got, t))
                            );
                        }
                    }
                },
                StmtKind::Block(b) => self.nested(b)?,
                StmtKind::Try { body, catch_body } => {
                    self.nested(body)?;
                    // except_argv (I64) is predefined inside catch.
                    self.scopes.push(
                        [("except_argv".to_string(), Type::I64)]
                            .into_iter()
                            .collect(),
                    );
                    let r = self.stmts(catch_body);
                    self.scopes.pop();
                    r?;
                }
                StmtKind::Throw(v) => {
                    if let Some(e) = v {
                        self.expr(e)?;
                    }
                }
                StmtKind::Switch { subject, cases } => {
                    if !integer(&self.expr(subject)?) {
                        return Err(self.err("switch expression must be integer"));
                    }
                    for (_, b) in cases {
                        self.nested(b)?;
                    }
                }
                StmtKind::Lock(body) => self.nested(body)?,
                StmtKind::Asm(_) => {}
                StmtKind::Break | StmtKind::Continue | StmtKind::Goto(_) | StmtKind::Label(_) => {}
            }
        }
        Ok(())
    }
}
fn lvalue(e: &Expr) -> bool {
    matches!(
        e,
        ExprKind::Ident(_)
            | ExprKind::Deref(_)
            | ExprKind::Index(_, _)
            | ExprKind::Field(_, _)
            | ExprKind::ArrowField(_, _)
    )
}
fn integer(t: &Type) -> bool {
    matches!(
        t,
        Type::U8 | Type::U16 | Type::U32 | Type::U64 | Type::I8 | Type::I16 | Type::I32 | Type::I64
    )
}
fn numeric(t: &Type) -> bool {
    integer(t) || *t == Type::F64 || *t == Type::Bool
}
fn scalar(t: &Type) -> bool {
    numeric(t) || matches!(t, Type::Ptr(_))
}
/// Like `compatible`, but also lets a string literal initialise a `U8` array
/// (`U8 buf[32] = "text";`) as long as it fits.
fn init_compatible(target: &Type, init: &Expr, got: &Type) -> bool {
    if let (Type::Array(elem, n), ExprKind::StrLit(s)) = (target, init) {
        return matches!(**elem, Type::U8 | Type::I8) && s.len() <= *n;
    }
    compatible(target, got)
}

fn compatible(a: &Type, b: &Type) -> bool {
    a == b
        || (numeric(a) && numeric(b))
        || (matches!((a, b), (Type::Ptr(_), Type::Ptr(_))))
        || matches!(
            (a, b),
            (Type::Ptr(_), Type::U64 | Type::I64 | Type::U32 | Type::I32)
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fun(ret: Type, body: Vec<StmtKind>) -> TopLevel {
        TopLevel::Fn(FnDecl {
            name: "f".into(),
            ret,
            params: vec![],
            body: body.into_iter().map(Stmt::from).collect(),
            is_extern: false,
        })
    }
    #[test]
    fn rejects_incompatible_return() {
        let p = vec![fun(
            Type::I64,
            vec![StmtKind::Return(Some(ExprKind::StrLit("x".into())))],
        )];
        assert!(validate(&p).is_err());
    }
    #[test]
    fn accepts_numeric_conversion() {
        let p = vec![fun(
            Type::F64,
            vec![StmtKind::Return(Some(ExprKind::IntLit(4)))],
        )];
        assert!(validate(&p).is_ok());
    }
    #[test]
    fn rejects_invalid_assignment() {
        let p = vec![fun(
            Type::U0,
            vec![
                StmtKind::VarDecl {
                    ty: Type::I64,
                    name: "x".into(),
                    array_len: None,
                    init: None,
                },
                StmtKind::ExprStmt(ExprKind::Assign(
                    Box::new(ExprKind::IntLit(2)),
                    Box::new(ExprKind::Ident("x".into())),
                )),
            ],
        )];
        assert!(validate(&p).is_err());
    }

    #[test]
    fn rejects_invalid_unevaluated_expressions_and_non_lvalue_targets() {
        for src in [
            "U0 Main() { I64 x = sizeof(1.5 + \"bad\"); }",
            "U0 Main() { I64 *p = &1; }",
            "U0 Main() { 1++; }",
            "U0 Main() { I64 a[2]; I64 b[2]; a = b; }",
        ] {
            let source = crate::preprocess::preprocess(src).unwrap();
            let tokens = crate::lexer::Lexer::new(&source).tokenize().unwrap();
            let program = crate::parser::Parser::new(tokens).parse_program().unwrap();
            let program = crate::optimize::fold_constants_program(program);
            let err = validate(&program);
            assert!(err.is_err(), "unexpectedly accepted: {src}");
        }
    }
}
