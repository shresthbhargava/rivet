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
    pub body: Vec<Stmt>,
    /// Number of variable slots the program uses.
    pub slots: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stmt {
    /// Initialize a variable slot.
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
    Negate(Box<Expr>),
    Binary {
        op: BinaryOpKind,
        left: Box<Expr>,
        right: Box<Expr>,
    },
}
