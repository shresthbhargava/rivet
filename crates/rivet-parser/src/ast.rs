//! AST node types for the Rivet programming language.
//!
//! The AST (Abstract Syntax Tree) is the structured representation of a program.
//! The parser produces this from the token stream. Later, the interpreter
//! walks this tree to execute the program.

// ==========================================================================
// PROGRAM
// ==========================================================================

/// A Rivet program is a sequence of statements.
#[derive(Debug, Clone, PartialEq)]
pub struct Program {
    pub statements: Vec<Stmt>,
}

// ==========================================================================
// STATEMENTS
// ==========================================================================

/// All possible statement types in Rivet.
#[derive(Debug, Clone, PartialEq)]
pub enum Stmt {
    Let(LetStmt),
    Const(LetStmt),
    Print(PrintStmt),
    Agent(AgentDecl),
    Spawn(SpawnStmt),
    If(IfStmt),
    ExprStmt(Expr),
}

/// let x = 10
/// let x: i32 = 10
#[derive(Debug, Clone, PartialEq)]
pub struct LetStmt {
    pub name: String,
    pub type_annotation: Option<TypeAnnotation>,
    pub value: Expr,
}

/// print x
#[derive(Debug, Clone, PartialEq)]
pub struct PrintStmt {
    pub value: Expr,
}

/// agent researcher { tools = [...] budget = { ... } capabilities = [...] }
#[derive(Debug, Clone, PartialEq)]
pub struct AgentDecl {
    pub name: String,
    pub tools: Vec<String>,
    pub budget: Option<Budget>,
    pub capabilities: Vec<String>,
}

/// budget = { time = 30s tool_calls = 10 }
#[derive(Debug, Clone, PartialEq)]
pub struct Budget {
    pub time_secs: Option<u64>,
    pub tool_calls: Option<u32>,
}

/// spawn researcher
/// (let id = spawn researcher — binding support comes in Phase 8)
#[derive(Debug, Clone, PartialEq)]
pub struct SpawnStmt {
    pub agent_name: String,
}

/// if condition { ... } else { ... }
#[derive(Debug, Clone, PartialEq)]
pub struct IfStmt {
    pub condition: Expr,
    pub then_body: Vec<Stmt>,
    pub else_body: Option<Vec<Stmt>>,
}

// ==========================================================================
// EXPRESSIONS
// ==========================================================================

/// All possible expression types in Rivet.
///
/// CONCEPT: Box<Expr>
/// BinaryExpr contains two Expr values. But Expr includes BinaryExpr.
/// This is recursive — a binary expression can contain binary expressions.
/// In Rust, recursive types must use Box<T> to have a known size.
/// Box puts the inner value on the heap and stores a pointer (8 bytes).
#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    IntLiteral(i32),
    StringLiteral(String),
    BoolLiteral(bool),
    Identifier(String),
    Binary {
        left: Box<Expr>,
        op: BinaryOp,
        right: Box<Expr>,
    },
    MemberAccess {
        object: Box<Expr>,
        field: String,
    },
}

/// Binary operators: +, -, *, /, ==, !=, <, >, <=, >=
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BinaryOp {
    Add,
    Sub,
    Mul,
    Div,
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

/// Type annotations used in let/const declarations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypeAnnotation {
    I32,
    F64,
    Str,
    Bool,
    Named(String),
}
