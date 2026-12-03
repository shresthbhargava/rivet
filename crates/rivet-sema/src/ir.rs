//! The checked form of a program, produced by [`crate::check`].
//!
//! Compared with the syntax tree, names are resolved to numbered slots, every
//! expression carries its type, and parentheses and annotations are gone. A
//! consumer never has to look a name up or work out a type again.

use std::rc::Rc;

use rivet_parser::{BinaryOpKind, Span};

use crate::Type;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    pub functions: Vec<Function>,
    /// The top-level statements, which take no parameters.
    pub main: Function,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Function {
    /// Number of parameters. They occupy the first slots, in order.
    pub params: usize,
    /// Number of variable slots, including parameters.
    pub slots: usize,
    pub body: Vec<Stmt>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stmt {
    /// Set a variable slot, when it is declared or assigned.
    Store {
        slot: usize,
        value: Expr,
    },
    Print(Expr),
    If {
        condition: Expr,
        then_body: Vec<Stmt>,
        else_body: Vec<Stmt>,
    },
    While {
        condition: Expr,
        body: Vec<Stmt>,
    },
    /// Leave the nearest loop.
    Break,
    /// Go to the nearest loop's next condition check.
    Continue,
    /// Leave the current function, with a value unless it returns `unit`.
    Return(Option<Expr>),
    /// Evaluate and discard.
    Eval(Expr),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Expr {
    pub kind: ExprKind,
    pub ty: Type,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExprKind {
    /// Already known to fit the expression's type.
    Int(i64),
    String(Rc<str>),
    Bool(bool),
    Local(usize),
    /// Call `Program::functions[function]`.
    Call {
        function: usize,
        args: Vec<Expr>,
    },
    Negate(Box<Expr>),
    Binary {
        op: BinaryOpKind,
        left: Box<Expr>,
        right: Box<Expr>,
    },
}
