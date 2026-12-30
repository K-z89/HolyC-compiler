//! Recursive-descent parser for the HolyC subset.

use crate::ast::*;
use crate::lexer::Tok;
use anyhow::{bail, Result};
use std::collections::HashSet;

pub struct Parser {
    toks: Vec<(Tok, usize)>,
    pos: usize,
    type_names: HashSet<String>,
}

impl Parser {
    pub fn new(mut toks: Vec<(Tok, usize)>) -> Self {
        if !matches!(toks.last(), Some((Tok::Eof, _))) {
            let line = toks.last().map_or(1, |(_, line)| *line);
            toks.push((Tok::Eof, line));
        }
        let type_names = toks
            .windows(2)
            .filter_map(|pair| {
                if matches!(&pair[0].0, Tok::KwClass | Tok::KwUnion) {
                    if let Tok::Ident(name) = &pair[1].0 {
                        return Some(name.clone());
                    }
                }
                None
            })
            .collect();
        Parser {
            toks,
            pos: 0,
            type_names,
        }
    }

    fn peek(&self) -> &Tok {
        &self.toks[self.pos].0
    }
    fn peek_at(&self, off: usize) -> &Tok {
        self.toks
            .get(self.pos + off)
            .map(|t| &t.0)
            .unwrap_or(&Tok::Eof)
    }
    fn line(&self) -> usize {
        self.toks[self.pos].1
    }
    fn bump(&mut self) -> Tok {
        let t = self.toks[self.pos].0.clone();
        if self.pos + 1 < self.toks.len() {
            self.pos += 1;
        }
        t
    }
    fn expect(&mut self, t: &Tok) -> Result<()> {
        if self.peek() == t {
            self.bump();
            Ok(())
        } else {
            bail!(
                "line {}: expected {:?}, found {:?}",
                self.line(),
                t,
                self.peek()
            )
        }
    }
    fn is_type_start(&self) -> bool {
        matches!(
            self.peek(),
            Tok::TyU0
                | Tok::TyU8
                | Tok::TyU16
                | Tok::TyU32
                | Tok::TyU64
                | Tok::TyI0
                | Tok::TyI8
                | Tok::TyI16
                | Tok::TyI32
                | Tok::TyI64
                | Tok::TyF64
                | Tok::TyBool
        ) || if matches!(self.peek(), Tok::Ident(_)) {
            let mut offset = 1;
            while matches!(self.peek_at(offset), Tok::Star) {
                offset += 1;
            }
            matches!(self.peek_at(offset), Tok::Ident(_))
        } else {
            false
        }
    }

    fn is_sizeof_type(&self) -> bool {
        if matches!(
            self.peek(),
            Tok::TyU0
                | Tok::TyU8
                | Tok::TyU16
                | Tok::TyU32
                | Tok::TyU64
                | Tok::TyI0
                | Tok::TyI8
                | Tok::TyI16
                | Tok::TyI32
                | Tok::TyI64
                | Tok::TyF64
                | Tok::TyBool
        ) {
            return true;
        }
        let Tok::Ident(name) = self.peek() else {
            return false;
        };
        if !self.type_names.contains(name) {
            return false;
        }
        let mut offset = 1;
        while matches!(self.peek_at(offset), Tok::Star) {
            offset += 1;
        }
        matches!(self.peek_at(offset), Tok::RParen)
    }

    pub fn parse_program(&mut self) -> Result<Vec<TopLevel>> {
        let mut items = Vec::new();
        while *self.peek() != Tok::Eof {
            let before = self.pos;
            items.push(self.parse_top_level()?);
            if self.pos == before {
                bail!("line {}: parser made no progress", self.line());
            }
        }
        Ok(items)
    }

    fn parse_type(&mut self) -> Result<Type> {
        let base = match self.bump() {
            Tok::TyU0 => Type::U0,
            Tok::TyU8 => Type::U8,
            Tok::TyU16 => Type::U16,
            Tok::TyU32 => Type::U32,
            Tok::TyU64 => Type::U64,
            Tok::TyI0 => Type::I0,
            Tok::TyI8 => Type::I8,
            Tok::TyI16 => Type::I16,
            Tok::TyI32 => Type::I32,
            Tok::TyI64 => Type::I64,
            Tok::TyF64 => Type::F64,
            Tok::TyBool => Type::Bool,
            Tok::Ident(name) => Type::Named(name),
            other => bail!("line {}: expected type, found {:?}", self.line(), other),
        };
        let mut ty = base;
        while *self.peek() == Tok::Star {
            self.bump();
            ty = Type::Ptr(Box::new(ty));
        }
        Ok(ty)
    }

    fn parse_top_level(&mut self) -> Result<TopLevel> {
        if *self.peek() == Tok::KwImport {
            self.bump();
            if let Tok::Str(s) = self.bump() {
                self.expect(&Tok::Semi)?;
                return Ok(TopLevel::Import(s));
            }
            bail!("line {}: expected string after import", self.line());
        }
        let is_extern = if *self.peek() == Tok::KwExtern {
            self.bump();
            true
        } else {
            false
        };
        if *self.peek() == Tok::KwPublic {
            self.bump();
        }

        if *self.peek() == Tok::KwClass || *self.peek() == Tok::KwUnion {
            let is_union = *self.peek() == Tok::KwUnion;
            self.bump();
            let name = self.ident_name()?;
            // Single inheritance: `class Child : Parent { ... };`
            let parent = if *self.peek() == Tok::Colon {
                self.bump();
                Some(self.ident_name()?)
            } else {
                None
            };
            self.expect(&Tok::LBrace)?;
            let mut fields = Vec::new();
            while *self.peek() != Tok::RBrace {
                if *self.peek() == Tok::Eof {
                    bail!(
                        "line {}: unterminated {} declaration '{}'",
                        self.line(),
                        if is_union { "union" } else { "class" },
                        name
                    );
                }
                let ty = self.parse_type()?;
                let fname = self.ident_name()?;
                let array_len = if *self.peek() == Tok::LBracket {
                    self.bump();
                    let n = self.int_lit()?;
                    self.expect(&Tok::RBracket)?;
                    Some(n as usize)
                } else {
                    None
                };
                self.expect(&Tok::Semi)?;
                fields.push(Field {
                    ty,
                    name: fname,
                    array_len,
                });
            }
            self.expect(&Tok::RBrace)?;
            self.expect(&Tok::Semi)?;
            return Ok(TopLevel::Class(ClassDecl {
                name,
                fields,
                is_union,
                parent,
            }));
        }

        // function or global: Type name ( ... ) { ... }   OR   Type name [ = expr ] ;
        let ty = self.parse_type()?;
        let name = self.ident_name()?;
        if *self.peek() == Tok::LParen {
            self.bump();
            let mut params = Vec::new();
            while *self.peek() != Tok::RParen {
                if *self.peek() == Tok::Eof {
                    bail!(
                        "line {}: unterminated parameter list for '{}'",
                        self.line(),
                        name
                    );
                }
                let pty = self.parse_type()?;
                let pname = self.ident_name()?;
                let default = if *self.peek() == Tok::Assign {
                    self.bump();
                    Some(self.parse_expr()?)
                } else {
                    None
                };
                params.push(Param {
                    ty: pty,
                    name: pname,
                    default,
                });
                if *self.peek() == Tok::Comma {
                    self.bump();
                } else {
                    break;
                }
            }
            self.expect(&Tok::RParen)?;
            if is_extern || *self.peek() == Tok::Semi {
                self.expect(&Tok::Semi)?;
                return Ok(TopLevel::Fn(FnDecl {
                    name,
                    ret: ty,
                    params,
                    body: Vec::new(),
                    is_extern: true,
                }));
            }
            let body = self.parse_block()?;
            return Ok(TopLevel::Fn(FnDecl {
                name,
                ret: ty,
                params,
                body,
                is_extern: false,
            }));
        }
        // global variable
        let array_len = if *self.peek() == Tok::LBracket {
            self.bump();
            let n = self.int_lit()?;
            self.expect(&Tok::RBracket)?;
            Some(n as usize)
        } else {
            None
        };
        let init = if *self.peek() == Tok::Assign {
            self.bump();
            Some(self.parse_expr()?)
        } else {
            None
        };
        self.expect(&Tok::Semi)?;
        Ok(TopLevel::Global {
            ty,
            name,
            array_len,
            init,
        })
    }

    fn ident_name(&mut self) -> Result<String> {
        match self.bump() {
            Tok::Ident(s) => Ok(s),
            other => bail!(
                "line {}: expected identifier, found {:?}",
                self.line(),
                other
            ),
        }
    }

    fn int_lit(&mut self) -> Result<i64> {
        match self.bump() {
            Tok::Int(n) => Ok(n),
            other => bail!(
                "line {}: expected integer literal, found {:?}",
                self.line(),
                other
            ),
        }
    }

    /// A `case` label: an integer, a negative integer or a character literal.
    fn case_value(&mut self) -> Result<i64> {
        match self.bump() {
            Tok::Int(n) => Ok(n),
            Tok::Char(value) => Ok(value),
            Tok::Minus => match self.bump() {
                Tok::Int(n) => Ok(n.wrapping_neg()),
                Tok::IntMinMagnitude => Ok(i64::MIN),
                other => bail!(
                    "line {}: expected integer after '-' in case label, found {:?}",
                    self.line(),
                    other
                ),
            },
            other => bail!(
                "line {}: expected integer or character case label, found {:?}",
                self.line(),
                other
            ),
        }
    }

    fn parse_block(&mut self) -> Result<Vec<Stmt>> {
        self.expect(&Tok::LBrace)?;
        let mut stmts = Vec::new();
        while *self.peek() != Tok::RBrace {
            if *self.peek() == Tok::Eof {
                bail!("line {}: unterminated block; expected '}}'", self.line());
            }
            let before = self.pos;
            stmts.push(self.parse_stmt()?);
            if self.pos == before {
                bail!("line {}: parser made no progress in block", self.line());
            }
        }
        self.expect(&Tok::RBrace)?;
        Ok(stmts)
    }

    fn parse_stmt(&mut self) -> Result<Stmt> {
        let line = self.line() as u32;
        Ok(Stmt::new(self.parse_stmt_kind()?, line))
    }

    fn parse_stmt_kind(&mut self) -> Result<StmtKind> {
        if matches!(self.peek(), Tok::Ident(_)) && matches!(self.peek_at(1), Tok::Colon) {
            let name = self.ident_name()?;
            self.expect(&Tok::Colon)?;
            return Ok(StmtKind::Label(name));
        }
        match self.peek().clone() {
            Tok::LBrace => Ok(StmtKind::Block(self.parse_block()?)),
            Tok::KwIf => {
                self.bump();
                self.expect(&Tok::LParen)?;
                let cond = self.parse_expr()?;
                self.expect(&Tok::RParen)?;
                let then_branch = self.parse_stmt_as_block()?;
                let else_branch = if *self.peek() == Tok::KwElse {
                    self.bump();
                    Some(self.parse_stmt_as_block()?)
                } else {
                    None
                };
                Ok(StmtKind::If {
                    cond,
                    then_branch,
                    else_branch,
                })
            }
            Tok::KwWhile => {
                self.bump();
                self.expect(&Tok::LParen)?;
                let cond = self.parse_expr()?;
                self.expect(&Tok::RParen)?;
                let body = self.parse_stmt_as_block()?;
                Ok(StmtKind::While { cond, body })
            }
            Tok::KwDo => {
                self.bump();
                let body = self.parse_stmt_as_block()?;
                self.expect(&Tok::KwWhile)?;
                self.expect(&Tok::LParen)?;
                let cond = self.parse_expr()?;
                self.expect(&Tok::RParen)?;
                self.expect(&Tok::Semi)?;
                Ok(StmtKind::DoWhile { body, cond })
            }
            Tok::KwFor => {
                self.bump();
                self.expect(&Tok::LParen)?;
                let init = if *self.peek() != Tok::Semi {
                    let line = self.line() as u32;
                    Some(Box::new(Stmt::new(self.parse_simple_stmt()?, line)))
                } else {
                    None
                };
                self.expect(&Tok::Semi)?;
                let cond = if *self.peek() != Tok::Semi {
                    Some(self.parse_expr()?)
                } else {
                    None
                };
                self.expect(&Tok::Semi)?;
                let step = if *self.peek() != Tok::RParen {
                    Some(self.parse_expr()?)
                } else {
                    None
                };
                self.expect(&Tok::RParen)?;
                let body = self.parse_stmt_as_block()?;
                Ok(StmtKind::For {
                    init,
                    cond,
                    step,
                    body,
                })
            }
            Tok::KwReturn => {
                self.bump();
                let val = if *self.peek() != Tok::Semi {
                    Some(self.parse_expr()?)
                } else {
                    None
                };
                self.expect(&Tok::Semi)?;
                Ok(StmtKind::Return(val))
            }
            Tok::KwBreak => {
                self.bump();
                self.expect(&Tok::Semi)?;
                Ok(StmtKind::Break)
            }
            Tok::KwContinue => {
                self.bump();
                self.expect(&Tok::Semi)?;
                Ok(StmtKind::Continue)
            }
            Tok::KwGoto => {
                self.bump();
                let name = self.ident_name()?;
                self.expect(&Tok::Semi)?;
                Ok(StmtKind::Goto(name))
            }
            Tok::KwSwitch => {
                self.bump();
                self.expect(&Tok::LParen)?;
                let subject = self.parse_expr()?;
                self.expect(&Tok::RParen)?;
                self.expect(&Tok::LBrace)?;
                let mut cases = Vec::new();
                while *self.peek() != Tok::RBrace {
                    if *self.peek() == Tok::Eof {
                        bail!("line {}: unterminated switch; expected '}}'", self.line());
                    }
                    let label = if *self.peek() == Tok::KwCase {
                        self.bump();
                        let v = self.case_value()?;
                        if *self.peek() == Tok::Ellipsis {
                            self.bump();
                            let end = self.case_value()?;
                            if end < v {
                                bail!(
                                    "line {}: case range end {} is before start {}",
                                    self.line(),
                                    end,
                                    v
                                );
                            }
                            let span = end.checked_sub(v).ok_or_else(|| {
                                anyhow::anyhow!("line {}: case range is too large", self.line())
                            })?;
                            if span >= 10_000 {
                                bail!(
                                    "line {}: case range is too large (maximum 10000 values)",
                                    self.line()
                                );
                            }
                            self.expect(&Tok::Colon)?;
                            let mut body = Vec::new();
                            while !matches!(self.peek(), Tok::KwCase | Tok::KwDefault | Tok::RBrace)
                            {
                                body.push(self.parse_stmt()?);
                            }
                            for value in v..=end {
                                cases.push((Some(value), body.clone()));
                            }
                            continue;
                        }
                        self.expect(&Tok::Colon)?;
                        Some(v)
                    } else {
                        self.expect(&Tok::KwDefault)?;
                        self.expect(&Tok::Colon)?;
                        None
                    };
                    let mut body = Vec::new();
                    while !matches!(self.peek(), Tok::KwCase | Tok::KwDefault | Tok::RBrace) {
                        body.push(self.parse_stmt()?);
                    }
                    cases.push((label, body));
                }
                self.expect(&Tok::RBrace)?;
                Ok(StmtKind::Switch { subject, cases })
            }
            Tok::KwTry => {
                self.bump();
                let body = self.parse_block()?;
                self.expect(&Tok::KwCatch)?;
                let catch_body = self.parse_block()?;
                Ok(StmtKind::Try { body, catch_body })
            }
            Tok::KwThrow => {
                self.bump();
                // `throw;` rethrows; `throw(expr);` and `throw expr;` throw a value.
                let value = if *self.peek() == Tok::Semi {
                    None
                } else if *self.peek() == Tok::LParen {
                    self.bump();
                    let v = self.parse_expr()?;
                    self.expect(&Tok::RParen)?;
                    Some(v)
                } else {
                    Some(self.parse_expr()?)
                };
                self.expect(&Tok::Semi)?;
                Ok(StmtKind::Throw(value))
            }
            Tok::KwLock => {
                self.bump();
                // `lock { ... }` or `lock stmt;` (TempleOS prefix style).
                Ok(StmtKind::Lock(self.parse_stmt_as_block()?))
            }
            Tok::KwAsm => {
                self.bump();
                // `asm { "nop" "ret" }` or `asm("nop");` — GNU asm passthrough.
                let mut parts = Vec::new();
                if *self.peek() == Tok::LBrace {
                    self.bump();
                    while *self.peek() != Tok::RBrace {
                        match self.bump() {
                            Tok::Str(text) => parts.push(text),
                            Tok::Semi | Tok::Comma => {}
                            other => bail!(
                                "line {}: asm block takes string literals, found {:?}; \
                                 write asm {{ \"nop\" }}",
                                self.line(),
                                other
                            ),
                        }
                    }
                    self.expect(&Tok::RBrace)?;
                } else if *self.peek() == Tok::LParen {
                    self.bump();
                    loop {
                        match self.bump() {
                            Tok::Str(text) => parts.push(text),
                            other => bail!(
                                "line {}: asm(...) takes string literals, found {:?}",
                                self.line(),
                                other
                            ),
                        }
                        if *self.peek() == Tok::Comma {
                            self.bump();
                        } else {
                            break;
                        }
                    }
                    self.expect(&Tok::RParen)?;
                    self.expect(&Tok::Semi)?;
                } else {
                    bail!(
                        "line {}: expected '{{' or '(' after asm, found {:?}",
                        self.line(),
                        self.peek()
                    );
                }
                if parts.is_empty() {
                    bail!("line {}: asm block is empty", self.line());
                }
                Ok(StmtKind::Asm(parts))
            }
            Tok::Str(_) => {
                // HolyC: a bare string statement is an implicit Print call.
                //   "x = %d\n", x;   ==>   Print("x = %d\n", x);
                let fmt = match self.bump() {
                    Tok::Str(s) => s,
                    _ => unreachable!(),
                };
                let mut args = vec![ExprKind::StrLit(fmt)];
                while *self.peek() == Tok::Comma {
                    self.bump();
                    args.push(self.parse_assign()?);
                }
                self.expect(&Tok::Semi)?;
                Ok(StmtKind::ExprStmt(ExprKind::Call(
                    "Print".to_string(),
                    args,
                )))
            }
            _ => {
                let s = self.parse_simple_stmt()?;
                self.expect(&Tok::Semi)?;
                Ok(s)
            }
        }
    }

    /// Parses an `if`/`while`/`for` body, which may be a bare statement or
    /// a brace block; normalizes to a Vec<Stmt>.
    fn parse_stmt_as_block(&mut self) -> Result<Vec<Stmt>> {
        if *self.peek() == Tok::LBrace {
            self.parse_block()
        } else {
            Ok(vec![self.parse_stmt()?])
        }
    }

    /// A statement without its trailing semicolon handling - used inside
    /// `for (...)` headers and as the general non-semicolon statement forms
    /// (var decl or expr statement).
    fn parse_simple_stmt(&mut self) -> Result<StmtKind> {
        if self.is_type_start() {
            let ty = self.parse_type()?;
            let name = self.ident_name()?;
            let array_len = if *self.peek() == Tok::LBracket {
                self.bump();
                let n = self.int_lit()?;
                self.expect(&Tok::RBracket)?;
                Some(n as usize)
            } else {
                None
            };
            let init = if *self.peek() == Tok::Assign {
                self.bump();
                Some(self.parse_expr()?)
            } else {
                None
            };
            Ok(StmtKind::VarDecl {
                ty,
                name,
                array_len,
                init,
            })
        } else {
            Ok(StmtKind::ExprStmt(self.parse_expr()?))
        }
    }

    // ---- expression parsing (precedence climbing) ----

    fn parse_expr(&mut self) -> Result<Expr> {
        self.parse_assign()
    }

    fn parse_assign(&mut self) -> Result<Expr> {
        let lhs = self.parse_ternary()?;
        match self.peek() {
            Tok::Assign => {
                self.bump();
                let rhs = self.parse_assign()?;
                Ok(ExprKind::Assign(Box::new(lhs), Box::new(rhs)))
            }
            Tok::PlusAssign => {
                self.bump();
                let rhs = self.parse_assign()?;
                Ok(ExprKind::CompoundAssign(
                    BinOp::Add,
                    Box::new(lhs),
                    Box::new(rhs),
                ))
            }
            Tok::MinusAssign => {
                self.bump();
                let rhs = self.parse_assign()?;
                Ok(ExprKind::CompoundAssign(
                    BinOp::Sub,
                    Box::new(lhs),
                    Box::new(rhs),
                ))
            }
            Tok::StarAssign => {
                self.bump();
                let rhs = self.parse_assign()?;
                Ok(ExprKind::CompoundAssign(
                    BinOp::Mul,
                    Box::new(lhs),
                    Box::new(rhs),
                ))
            }
            Tok::SlashAssign => {
                self.bump();
                let rhs = self.parse_assign()?;
                Ok(ExprKind::CompoundAssign(
                    BinOp::Div,
                    Box::new(lhs),
                    Box::new(rhs),
                ))
            }
            Tok::PercentAssign => {
                self.bump();
                let rhs = self.parse_assign()?;
                Ok(ExprKind::CompoundAssign(
                    BinOp::Mod,
                    Box::new(lhs),
                    Box::new(rhs),
                ))
            }
            Tok::AmpAssign => {
                self.bump();
                let rhs = self.parse_assign()?;
                Ok(ExprKind::CompoundAssign(
                    BinOp::BitAnd,
                    Box::new(lhs),
                    Box::new(rhs),
                ))
            }
            Tok::PipeAssign => {
                self.bump();
                let rhs = self.parse_assign()?;
                Ok(ExprKind::CompoundAssign(
                    BinOp::BitOr,
                    Box::new(lhs),
                    Box::new(rhs),
                ))
            }
            Tok::CaretAssign => {
                self.bump();
                let rhs = self.parse_assign()?;
                Ok(ExprKind::CompoundAssign(
                    BinOp::BitXor,
                    Box::new(lhs),
                    Box::new(rhs),
                ))
            }
            Tok::ShlAssign => {
                self.bump();
                let rhs = self.parse_assign()?;
                Ok(ExprKind::CompoundAssign(
                    BinOp::Shl,
                    Box::new(lhs),
                    Box::new(rhs),
                ))
            }
            Tok::ShrAssign => {
                self.bump();
                let rhs = self.parse_assign()?;
                Ok(ExprKind::CompoundAssign(
                    BinOp::Shr,
                    Box::new(lhs),
                    Box::new(rhs),
                ))
            }
            _ => Ok(lhs),
        }
    }

    fn parse_ternary(&mut self) -> Result<Expr> {
        let cond = self.parse_logic_or()?;
        if *self.peek() == Tok::Question {
            self.bump();
            let t = self.parse_expr()?;
            self.expect(&Tok::Colon)?;
            let f = self.parse_expr()?;
            Ok(ExprKind::Ternary(Box::new(cond), Box::new(t), Box::new(f)))
        } else {
            Ok(cond)
        }
    }

    fn parse_logic_or(&mut self) -> Result<Expr> {
        let mut lhs = self.parse_logic_and()?;
        while *self.peek() == Tok::OrOr {
            self.bump();
            let rhs = self.parse_logic_and()?;
            lhs = ExprKind::Binary(BinOp::Or, Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }
    fn parse_logic_and(&mut self) -> Result<Expr> {
        let mut lhs = self.parse_bitor()?;
        while *self.peek() == Tok::AndAnd {
            self.bump();
            let rhs = self.parse_bitor()?;
            lhs = ExprKind::Binary(BinOp::And, Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }
    fn parse_bitor(&mut self) -> Result<Expr> {
        let mut lhs = self.parse_bitxor()?;
        while *self.peek() == Tok::Pipe {
            self.bump();
            let rhs = self.parse_bitxor()?;
            lhs = ExprKind::Binary(BinOp::BitOr, Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }
    fn parse_bitxor(&mut self) -> Result<Expr> {
        let mut lhs = self.parse_bitand()?;
        while *self.peek() == Tok::Caret {
            self.bump();
            let rhs = self.parse_bitand()?;
            lhs = ExprKind::Binary(BinOp::BitXor, Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }
    fn parse_bitand(&mut self) -> Result<Expr> {
        let mut lhs = self.parse_equality()?;
        while *self.peek() == Tok::Amp {
            self.bump();
            let rhs = self.parse_equality()?;
            lhs = ExprKind::Binary(BinOp::BitAnd, Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }
    fn parse_equality(&mut self) -> Result<Expr> {
        let mut lhs = self.parse_relational()?;
        loop {
            match self.peek() {
                Tok::Eq => {
                    self.bump();
                    let r = self.parse_relational()?;
                    lhs = ExprKind::Binary(BinOp::Eq, Box::new(lhs), Box::new(r));
                }
                Tok::Ne => {
                    self.bump();
                    let r = self.parse_relational()?;
                    lhs = ExprKind::Binary(BinOp::Ne, Box::new(lhs), Box::new(r));
                }
                _ => break,
            }
        }
        Ok(lhs)
    }
    /// Relational operators, with HolyC-style chaining: `0 < x < 10` means
    /// `(0 < x) && (x < 10)`. (The middle operand is emitted twice, so keep
    /// side effects out of it.)
    fn parse_relational(&mut self) -> Result<Expr> {
        let mut left = self.parse_shift()?;
        let mut acc: Option<Expr> = None;
        loop {
            let op = match self.peek() {
                Tok::Lt => BinOp::Lt,
                Tok::Gt => BinOp::Gt,
                Tok::Le => BinOp::Le,
                Tok::Ge => BinOp::Ge,
                _ => break,
            };
            self.bump();
            let right = self.parse_shift()?;
            let cmp = ExprKind::Binary(op, Box::new(left.clone()), Box::new(right.clone()));
            acc = Some(match acc {
                None => cmp,
                Some(prev) => ExprKind::Binary(BinOp::And, Box::new(prev), Box::new(cmp)),
            });
            left = right;
        }
        Ok(acc.unwrap_or(left))
    }
    fn parse_shift(&mut self) -> Result<Expr> {
        let mut lhs = self.parse_additive()?;
        loop {
            match self.peek() {
                Tok::Shl => {
                    self.bump();
                    let r = self.parse_additive()?;
                    lhs = ExprKind::Binary(BinOp::Shl, Box::new(lhs), Box::new(r));
                }
                Tok::Shr => {
                    self.bump();
                    let r = self.parse_additive()?;
                    lhs = ExprKind::Binary(BinOp::Shr, Box::new(lhs), Box::new(r));
                }
                _ => break,
            }
        }
        Ok(lhs)
    }
    fn parse_additive(&mut self) -> Result<Expr> {
        let mut lhs = self.parse_mul()?;
        loop {
            match self.peek() {
                Tok::Plus => {
                    self.bump();
                    let r = self.parse_mul()?;
                    lhs = ExprKind::Binary(BinOp::Add, Box::new(lhs), Box::new(r));
                }
                Tok::Minus => {
                    self.bump();
                    let r = self.parse_mul()?;
                    lhs = ExprKind::Binary(BinOp::Sub, Box::new(lhs), Box::new(r));
                }
                _ => break,
            }
        }
        Ok(lhs)
    }
    fn parse_mul(&mut self) -> Result<Expr> {
        let mut lhs = self.parse_power()?;
        loop {
            match self.peek() {
                Tok::Star => {
                    self.bump();
                    let r = self.parse_power()?;
                    lhs = ExprKind::Binary(BinOp::Mul, Box::new(lhs), Box::new(r));
                }
                Tok::Slash => {
                    self.bump();
                    let r = self.parse_power()?;
                    lhs = ExprKind::Binary(BinOp::Div, Box::new(lhs), Box::new(r));
                }
                Tok::Percent => {
                    self.bump();
                    let r = self.parse_power()?;
                    lhs = ExprKind::Binary(BinOp::Mod, Box::new(lhs), Box::new(r));
                }
                _ => break,
            }
        }
        Ok(lhs)
    }

    /// HolyC's backtick power operator, binding tighter than `*`: 2`10 == 1024.
    fn parse_power(&mut self) -> Result<Expr> {
        let mut lhs = self.parse_unary()?;
        while *self.peek() == Tok::Backtick {
            self.bump();
            let rhs = self.parse_unary()?;
            lhs = ExprKind::Binary(BinOp::Pow, Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    fn parse_unary(&mut self) -> Result<Expr> {
        match self.peek().clone() {
            Tok::Plus => {
                self.bump();
                self.parse_unary()
            }
            Tok::Minus => {
                self.bump();
                if *self.peek() == Tok::IntMinMagnitude {
                    self.bump();
                    Ok(ExprKind::IntLit(i64::MIN))
                } else {
                    Ok(ExprKind::Unary(UnOp::Neg, Box::new(self.parse_unary()?)))
                }
            }
            Tok::Not => {
                self.bump();
                Ok(ExprKind::Unary(UnOp::Not, Box::new(self.parse_unary()?)))
            }
            Tok::Tilde => {
                self.bump();
                Ok(ExprKind::Unary(UnOp::BitNot, Box::new(self.parse_unary()?)))
            }
            Tok::Amp => {
                self.bump();
                Ok(ExprKind::AddrOf(Box::new(self.parse_unary()?)))
            }
            Tok::Star => {
                self.bump();
                Ok(ExprKind::Deref(Box::new(self.parse_unary()?)))
            }
            Tok::Inc => {
                self.bump();
                let e = self.parse_unary()?;
                Ok(ExprKind::CompoundAssign(
                    BinOp::Add,
                    Box::new(e),
                    Box::new(ExprKind::IntLit(1)),
                ))
            }
            Tok::Dec => {
                self.bump();
                let e = self.parse_unary()?;
                Ok(ExprKind::CompoundAssign(
                    BinOp::Sub,
                    Box::new(e),
                    Box::new(ExprKind::IntLit(1)),
                ))
            }
            // cast: (Type) expr  -- only tried when next token after '(' is a type keyword
            Tok::LParen if self.peek_is_cast() => {
                self.bump();
                let ty = self.parse_type()?;
                self.expect(&Tok::RParen)?;
                Ok(ExprKind::Cast(ty, Box::new(self.parse_unary()?)))
            }
            _ => self.parse_postfix(),
        }
    }

    fn peek_is_cast(&self) -> bool {
        let builtin = matches!(
            self.peek_at(1),
            Tok::TyU0
                | Tok::TyU8
                | Tok::TyU16
                | Tok::TyU32
                | Tok::TyU64
                | Tok::TyI0
                | Tok::TyI8
                | Tok::TyI16
                | Tok::TyI32
                | Tok::TyI64
                | Tok::TyF64
                | Tok::TyBool
        );
        if builtin {
            return true;
        }
        if !matches!(self.peek_at(1), Tok::Ident(_)) {
            return false;
        }
        let mut offset = 2;
        while matches!(self.peek_at(offset), Tok::Star) {
            offset += 1;
        }
        if !matches!(self.peek_at(offset), Tok::RParen) {
            return false;
        }
        // `(Name *)` can only be a cast.
        if offset > 2 {
            return true;
        }
        // `(name)` could also be a parenthesized expression such as `(a) * b` or
        // `(a) - 1`. The parser does not know type names, so only treat it as a
        // cast when the next token can start an operand but cannot continue a
        // binary expression.
        matches!(
            self.peek_at(offset + 1),
            Tok::Ident(_)
                | Tok::Int(_)
                | Tok::Float(_)
                | Tok::Str(_)
                | Tok::Char(_)
                | Tok::LParen
                | Tok::Not
                | Tok::Tilde
                | Tok::KwTrue
                | Tok::KwFalse
        )
    }

    fn parse_postfix(&mut self) -> Result<Expr> {
        let mut e = self.parse_primary()?;
        loop {
            match self.peek().clone() {
                Tok::LBracket => {
                    self.bump();
                    let idx = self.parse_expr()?;
                    self.expect(&Tok::RBracket)?;
                    e = ExprKind::Index(Box::new(e), Box::new(idx));
                }
                Tok::Dot => {
                    self.bump();
                    let name = self.ident_name()?;
                    e = ExprKind::Field(Box::new(e), name);
                }
                Tok::Arrow => {
                    self.bump();
                    let name = self.ident_name()?;
                    e = ExprKind::ArrowField(Box::new(e), name);
                }
                Tok::Inc => {
                    self.bump();
                    e = ExprKind::PostIncDec(Box::new(e), true);
                }
                Tok::Dec => {
                    self.bump();
                    e = ExprKind::PostIncDec(Box::new(e), false);
                }
                _ => break,
            }
        }
        Ok(e)
    }

    fn parse_primary(&mut self) -> Result<Expr> {
        match self.bump() {
            Tok::Int(n) => Ok(ExprKind::IntLit(n)),
            Tok::Float(f) => Ok(ExprKind::FloatLit(f)),
            Tok::Str(s) => Ok(ExprKind::StrLit(s)),
            Tok::Char(value) => Ok(ExprKind::IntLit(value)),
            Tok::KwTrue => Ok(ExprKind::BoolLit(true)),
            Tok::KwFalse => Ok(ExprKind::BoolLit(false)),
            Tok::Ident(name) => {
                if name == "sizeof" && *self.peek() == Tok::LParen {
                    self.bump();
                    if self.is_sizeof_type() {
                        let ty = self.parse_type()?;
                        self.expect(&Tok::RParen)?;
                        return Ok(ExprKind::SizeOf(ty));
                    }
                    let e = self.parse_expr()?;
                    self.expect(&Tok::RParen)?;
                    return Ok(ExprKind::SizeOfExpr(Box::new(e)));
                }
                if name == "Spawn" && *self.peek() == Tok::LParen {
                    // Spawn(FuncName, arg) / Spawn(&FuncName, arg) / Spawn(FuncName)
                    self.bump();
                    if *self.peek() == Tok::Amp {
                        self.bump();
                    }
                    let target = self.ident_name().map_err(|_| {
                        anyhow::anyhow!(
                            "line {}: Spawn expects a function name, e.g. Spawn(Worker, 42)",
                            self.line()
                        )
                    })?;
                    let arg = if *self.peek() == Tok::Comma {
                        self.bump();
                        Some(Box::new(self.parse_expr()?))
                    } else {
                        None
                    };
                    self.expect(&Tok::RParen)?;
                    return Ok(ExprKind::Spawn(target, arg));
                }
                if *self.peek() == Tok::LParen {
                    self.bump();
                    let mut args = Vec::new();
                    while *self.peek() != Tok::RParen {
                        if *self.peek() == Tok::Eof {
                            bail!(
                                "line {}: unterminated argument list for '{}'",
                                self.line(),
                                name
                            );
                        }
                        args.push(self.parse_expr()?);
                        if *self.peek() == Tok::Comma {
                            self.bump();
                        } else {
                            break;
                        }
                    }
                    self.expect(&Tok::RParen)?;
                    Ok(ExprKind::Call(name, args))
                } else {
                    Ok(ExprKind::Ident(name))
                }
            }
            Tok::LParen => {
                let e = self.parse_expr()?;
                self.expect(&Tok::RParen)?;
                Ok(e)
            }
            other => bail!(
                "line {}: unexpected token in expression: {:?}",
                self.line(),
                other
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Parser;
    use crate::lexer::{Lexer, Tok};

    #[test]
    fn parses_named_struct_local_variables() {
        let src = "class Point { I64 x; I64 y; }; I32 main() { Point p; return 0; }";
        let tokens = Lexer::new(src).tokenize().unwrap();
        assert!(Parser::new(tokens).parse_program().is_ok());
    }

    #[test]
    fn rejects_unterminated_function_body_without_hanging() {
        let src = "I32 main() { return 0;";
        let tokens = Lexer::new(src).tokenize().unwrap();
        assert!(Parser::new(tokens).parse_program().is_err());
    }

    #[test]
    fn parenthesized_identifier_is_not_a_cast() {
        let src = "I32 main() { I64 a = 1; I64 b = (a) * 2 + (a) - 1; return +b; }";
        let tokens = Lexer::new(src).tokenize().unwrap();
        let program = Parser::new(tokens).parse_program().unwrap();
        assert!(!format!("{:?}", program).contains("Cast"));
    }

    #[test]
    fn named_pointer_cast_is_still_a_cast() {
        let src = "class P { I64 x; }; I32 main() { U8 *q; P *p = (P *)q; return 0; }";
        let tokens = Lexer::new(src).tokenize().unwrap();
        let program = Parser::new(tokens).parse_program().unwrap();
        assert!(format!("{:?}", program).contains("Cast"));
    }

    #[test]
    fn accepts_negative_and_character_case_labels() {
        let src = "I32 main() { switch (1) { case -1: break; case 'a': break; default: break; } return 0; }";
        let tokens = Lexer::new(src).tokenize().unwrap();
        assert!(Parser::new(tokens).parse_program().is_ok());
    }

    #[test]
    fn parses_minimum_i64_literal_only_with_a_leading_minus() {
        let src = "I64 Main() { return -9223372036854775808; }";
        let program = Parser::new(Lexer::new(src).tokenize().unwrap())
            .parse_program()
            .unwrap();
        assert!(format!("{program:?}").contains("IntLit(-9223372036854775808)"));

        let positive = "I64 Main() { return 9223372036854775808; }";
        assert!(Parser::new(Lexer::new(positive).tokenize().unwrap())
            .parse_program()
            .is_err());
    }

    #[test]
    fn parses_named_types_with_pointer_chains_in_local_declarations() {
        let src = "class Node { I64 value; }; U0 Main() { Node **head; return; }";
        let tokens = Lexer::new(src).tokenize().unwrap();
        let program = Parser::new(tokens).parse_program().unwrap();
        assert!(format!("{program:?}").contains("Ptr(Ptr(Named(\"Node\")))"));
    }

    #[test]
    fn distinguishes_named_type_sizeof_from_expression_sizeof() {
        let src =
            "class Node { I64 value; }; U0 Main() { I64 a = sizeof(Node**); I64 b = sizeof(a); }";
        let tokens = Lexer::new(src).tokenize().unwrap();
        let program = Parser::new(tokens).parse_program().unwrap();
        let ast = format!("{program:?}");
        assert!(ast.contains("SizeOf(Ptr(Ptr(Named(\"Node\"))))"), "{ast}");
        assert!(ast.contains("SizeOfExpr(Ident(\"a\"))"), "{ast}");
    }

    #[test]
    fn parser_adds_eof_for_empty_or_unterminated_token_streams() {
        assert!(Parser::new(Vec::new()).parse_program().unwrap().is_empty());
        assert!(
            Parser::new(vec![(Tok::TyI64, 4), (Tok::Ident("x".into()), 4)])
                .parse_program()
                .is_err()
        );
    }
}
