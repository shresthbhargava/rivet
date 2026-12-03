//! AST node types for the Rivet programming language.
//!
//! The AST (Abstract Syntax Tree) is the structured representation of a program.
//! The parser produces this from the token stream. Later stages (name
//! resolution, type checking, execution) walk this tree.
//!
//! Every node has a [`Span`] covering exactly the source it was parsed from,
//! from the first byte of its first token to the last byte of its last token.
//! A child's span always lies within its parent's. The one exception is
//! [`Program`], which covers the whole file.

use rivet_lexer::Span;

// ==========================================================================
// PROGRAM
// ==========================================================================

/// A Rivet program is a sequence of statements.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    pub statements: Vec<Stmt>,
    pub span: Span,
}

// ==========================================================================
// STATEMENTS
// ==========================================================================

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stmt {
    pub kind: StmtKind,
    pub span: Span,
}

/// All possible statement types in Rivet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StmtKind {
    /// `let x = 10`, `let x: i32 = 10` or `let mut x = 10`
    Let(Binding),
    /// `const x = 10`
    Const(Binding),
    /// `print x`
    Print(Expr),
    /// `if condition { ... } else { ... }`
    If(IfStmt),
    /// `x = value`
    Assign(Assign),
    /// `while condition { ... }`
    While(WhileStmt),
    Break,
    Continue,
    /// `fn name(a: i32) -> i32 { ... }`
    Fn(FnDecl),
    /// `return` or `return x`
    Return(Option<Expr>),
    /// An expression used as a statement.
    Expr(Expr),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FnDecl {
    pub name: Ident,
    pub params: Vec<Param>,
    /// `None` if there is no `->`.
    pub return_type: Option<TypeExpr>,
    pub body: Block,
}

/// `name: type`
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Param {
    pub name: Ident,
    pub ty: TypeExpr,
}

/// The part shared by `let` and `const`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Binding {
    /// Written `let mut`. Always false for `const`.
    pub mutable: bool,
    pub name: Ident,
    pub ty: Option<TypeExpr>,
    pub value: Expr,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IfStmt {
    pub condition: Expr,
    pub then_block: Block,
    pub else_block: Option<Block>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Assign {
    pub target: Ident,
    pub value: Expr,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WhileStmt {
    pub condition: Expr,
    pub body: Block,
}

/// `{ ... }`. The span includes both braces.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub statements: Vec<Stmt>,
    pub span: Span,
}

/// A name written in the source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ident {
    pub name: String,
    pub span: Span,
}

// ==========================================================================
// EXPRESSIONS
// ==========================================================================

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
}

/// All possible expression types in Rivet.
///
/// CONCEPT: Box<Expr>
/// A binary expression contains two Expr values. But Expr includes binary
/// expressions. This is recursive — a binary expression can contain binary
/// expressions. In Rust, recursive types must use Box<T> to have a known size.
/// Box puts the inner value on the heap and stores a pointer (8 bytes).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExprKind {
    /// An integer literal, at most `i64::MAX`. Whether it fits the type it is
    /// used as is for the type checker to decide.
    Int(u64),
    /// A string literal, with escapes already processed.
    String(String),
    Bool(bool),
    Name(String),
    /// `callee(args)`. The span includes the closing parenthesis.
    Call {
        callee: Ident,
        args: Vec<Expr>,
    },
    Binary {
        left: Box<Expr>,
        op: BinaryOp,
        right: Box<Expr>,
    },
    Member {
        object: Box<Expr>,
        field: Ident,
    },
    /// `-expr`. The span includes the minus sign.
    Negate(Box<Expr>),
    /// `( expr )`, kept so that spans include the parentheses.
    Paren(Box<Expr>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BinaryOp {
    pub kind: BinaryOpKind,
    pub span: Span,
}

/// Binary operators: +, -, *, /, ==, !=, <, >, <=, >=
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryOpKind {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Eq,
    NotEq,
    Less,
    Greater,
    LessEq,
    GreaterEq,
}

// ==========================================================================
// TYPE ANNOTATIONS
// ==========================================================================

/// A type as written after `:` or `->`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeExpr {
    pub kind: TypeKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypeKind {
    I32,
    I64,
    F64,
    Bool,
    String,
    Unit,
    /// Any other name. Nothing checks that it exists yet.
    Named(String),
}
