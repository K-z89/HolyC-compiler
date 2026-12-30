//! AST node definitions for the HolyC subset this compiler supports.

#[derive(Debug, Clone, PartialEq)]
pub enum Type {
    U0,
    U8,
    U16,
    U32,
    U64,
    I0,
    I8,
    I16,
    I32,
    I64,
    F64,
    Bool,
    Ptr(Box<Type>),
    Array(Box<Type>, usize),
    Named(String), // class/struct name
}

#[derive(Debug, Clone)]
pub struct Param {
    pub ty: Type,
    pub name: String,
    pub default: Option<Expr>, // HolyC default argument: U0 F(I64 a, I64 b=5)
}

#[derive(Debug, Clone)]
pub struct Field {
    pub ty: Type,
    pub name: String,
    pub array_len: Option<usize>,
}

#[derive(Debug, Clone)]
pub struct ClassDecl {
    pub name: String,
    pub fields: Vec<Field>,
    pub is_union: bool,
    /// Single inheritance: `class Child : Parent { ... };`. The child's C
    /// struct starts with the parent's fields (flattened, recursively), so
    /// `child.parent_field` works and a `Child *` is layout-compatible with
    /// `Parent *` (the parent fields form a prefix of the child).
    pub parent: Option<String>,
}

#[derive(Debug, Clone)]
pub struct FnDecl {
    pub name: String,
    pub ret: Type,
    pub params: Vec<Param>,
    pub body: Vec<Stmt>,
    pub is_extern: bool,
}

#[derive(Debug, Clone)]
pub enum TopLevel {
    Fn(FnDecl),
    Class(ClassDecl),
    Global {
        ty: Type,
        name: String,
        array_len: Option<usize>,
        init: Option<Expr>,
    },
    Import(String),
}

#[derive(Debug, Clone, PartialEq)]
pub enum StmtKind {
    ExprStmt(Expr),
    VarDecl {
        ty: Type,
        name: String,
        array_len: Option<usize>,
        init: Option<Expr>,
    },
    If {
        cond: Expr,
        then_branch: Vec<Stmt>,
        else_branch: Option<Vec<Stmt>>,
    },
    While {
        cond: Expr,
        body: Vec<Stmt>,
    },
    DoWhile {
        body: Vec<Stmt>,
        cond: Expr,
    },
    For {
        init: Option<Box<Stmt>>,
        cond: Option<Expr>,
        step: Option<Expr>,
        body: Vec<Stmt>,
    },
    Return(Option<Expr>),
    Break,
    Continue,
    Goto(String),
    Label(String),
    Block(Vec<Stmt>),
    Switch {
        subject: Expr,
        cases: Vec<(Option<i64>, Vec<Stmt>)>,
    }, // None = default
    /// TempleOS-style exception handler: `try { ... } catch { ... }`.
    /// Inside `catch_body` the thrown value is readable as `except_argv` (I64).
    Try {
        body: Vec<Stmt>,
        catch_body: Vec<Stmt>,
    },
    /// `throw(expr);`, or bare `throw;` to rethrow the current exception.
    Throw(Option<Expr>),
    /// TempleOS-style `lock { ... }` (or `lock stmt;`): the body runs while
    /// holding a single global recursive mutex, so `Spawn` threads cannot
    /// interleave inside it. Nesting `lock` in the same thread is allowed.
    Lock(Vec<Stmt>),
    /// `asm { "nop" "ret" }`: GNU inline-assembly passthrough. Each string is
    /// emitted as one `__asm__ volatile("...")` on x86_64/aarch64 and as a
    /// no-op elsewhere. This is not a TempleOS assembler.
    Asm(Vec<String>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum ExprKind {
    IntLit(i64),
    FloatLit(f64),
    StrLit(String),
    BoolLit(bool),
    Ident(String),
    Unary(UnOp, Box<Expr>),
    PostIncDec(Box<Expr>, bool /* is_inc */),
    Binary(BinOp, Box<Expr>, Box<Expr>),
    Assign(Box<Expr>, Box<Expr>),
    CompoundAssign(BinOp, Box<Expr>, Box<Expr>),
    Call(String, Vec<Expr>),
    Index(Box<Expr>, Box<Expr>),
    Field(Box<Expr>, String),
    ArrowField(Box<Expr>, String),
    AddrOf(Box<Expr>),
    Deref(Box<Expr>),
    Ternary(Box<Expr>, Box<Expr>, Box<Expr>),
    Cast(Type, Box<Expr>),
    /// `Spawn(FuncName, arg)` / `Spawn(&FuncName, arg)`: run a user function
    /// (zero or one parameter) on a new thread; evaluates to an I64 handle
    /// that `Wait(handle)` joins.
    Spawn(String, Option<Box<Expr>>),
    SizeOf(Type),
    SizeOfExpr(Box<Expr>),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum UnOp {
    Neg,
    Not,
    BitNot,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Eq,
    Ne,
    Lt,
    Gt,
    Le,
    Ge,
    And,
    Or,
    BitAnd,
    BitOr,
    BitXor,
    Shl,
    Shr,
    Pow, // HolyC backtick operator: 2`10 == 1024
}

/// Statement node: the statement itself plus its 1-based HolyC source line
/// (0 when synthesized by a pass or a test). The line feeds the debugger
/// instrumentation (`GenOptions::debug`); it does not affect normal codegen.
/// Derefs to [`StmtKind`] so read-only inspection stays terse.
#[derive(Debug, Clone, PartialEq)]
pub struct Stmt {
    pub kind: StmtKind,
    pub line: u32,
}

impl Stmt {
    pub fn new(kind: StmtKind, line: u32) -> Self {
        Stmt { kind, line }
    }
}

impl From<StmtKind> for Stmt {
    fn from(kind: StmtKind) -> Self {
        Stmt { kind, line: 0 }
    }
}

impl std::ops::Deref for Stmt {
    type Target = StmtKind;
    fn deref(&self) -> &StmtKind {
        &self.kind
    }
}
/// Expression node. Alias of [`ExprKind`] so signatures stay stable.
pub type Expr = ExprKind;
