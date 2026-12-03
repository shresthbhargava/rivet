//! Flattens the checked tree into instructions for the machine in `lib.rs`.
//!
//! Expressions become postfix order: operands first, then the operator, which
//! takes them from the stack. `if` and `while` become jumps.

use std::rc::Rc;

use rivet_parser::{BinaryOpKind, Span};
use rivet_sema::ir::{Expr, ExprKind, Function, Stmt};
use rivet_sema::Type;

use crate::Value;

pub(crate) enum Op {
    Push(Value),
    /// Push a copy of a local variable.
    Load(usize),
    /// Pop into a local variable.
    Store(usize),
    Negate(Type),
    Binary(BinaryOpKind, Type),
    Print,
    Pop,
    /// Pop a bool and continue at the target if it is false.
    JumpIfFalse(usize),
    Jump(usize),
    /// The arguments are on top of the stack, in order. Costs one step.
    Call(usize),
    /// Charge one step. Starts every pass through a loop body.
    Step,
    /// Pop the result and leave the current function.
    Return,
}

pub(crate) struct Chunk {
    pub(crate) params: usize,
    pub(crate) slots: usize,
    /// Each instruction with the source it came from.
    pub(crate) code: Vec<(Op, Span)>,
}

pub(crate) fn compile(function: &Function) -> Chunk {
    let mut code = Vec::new();
    statements(&mut code, &function.body, &mut Vec::new());
    // Reached only by functions that return `unit`, and by the top level.
    let end = Span::new(0, 0);
    code.push((Op::Push(Value::Unit), end));
    code.push((Op::Return, end));
    Chunk {
        params: function.params,
        slots: function.slots,
        code,
    }
}

/// A loop being compiled.
struct Loop {
    /// Where the condition starts: the target of `continue`.
    start: usize,
    /// `break` jumps, to be pointed past the loop once its end is known.
    breaks: Vec<usize>,
}

/// A jump target that is outside any chunk, so the machine reports a malformed
/// program. Used for `break` or `continue` without a loop, which `check` rejects.
const NOWHERE: usize = usize::MAX;

fn statements(code: &mut Vec<(Op, Span)>, list: &[Stmt], loops: &mut Vec<Loop>) {
    for statement in list {
        match statement {
            Stmt::Store { slot, value } => {
                expression(code, value);
                code.push((Op::Store(*slot), value.span));
            }
            Stmt::Print(value) => {
                expression(code, value);
                code.push((Op::Print, value.span));
            }
            Stmt::Eval(value) => {
                expression(code, value);
                code.push((Op::Pop, value.span));
            }
            Stmt::Return(Some(value)) => {
                expression(code, value);
                code.push((Op::Return, value.span));
            }
            Stmt::Return(None) => {
                let span = Span::new(0, 0);
                code.push((Op::Push(Value::Unit), span));
                code.push((Op::Return, span));
            }
            Stmt::If {
                condition,
                then_body,
                else_body,
            } => {
                expression(code, condition);
                // Targets are filled in once they are known.
                let skip_then = code.len();
                code.push((Op::JumpIfFalse(0), condition.span));
                statements(code, then_body, loops);
                let skip_else = code.len();
                code.push((Op::Jump(0), condition.span));
                code[skip_then].0 = Op::JumpIfFalse(code.len());
                statements(code, else_body, loops);
                code[skip_else].0 = Op::Jump(code.len());
            }
            Stmt::While { condition, body } => {
                let start = code.len();
                expression(code, condition);
                let exit = code.len();
                code.push((Op::JumpIfFalse(NOWHERE), condition.span));
                code.push((Op::Step, condition.span));
                loops.push(Loop {
                    start,
                    breaks: Vec::new(),
                });
                statements(code, body, loops);
                code.push((Op::Jump(start), condition.span));
                let end = code.len();
                code[exit].0 = Op::JumpIfFalse(end);
                for jump in loops.pop().map_or_else(Vec::new, |l| l.breaks) {
                    code[jump].0 = Op::Jump(end);
                }
            }
            Stmt::Break => {
                if let Some(current) = loops.last_mut() {
                    current.breaks.push(code.len());
                }
                code.push((Op::Jump(NOWHERE), Span::new(0, 0)));
            }
            Stmt::Continue => {
                let target = loops.last().map_or(NOWHERE, |l| l.start);
                code.push((Op::Jump(target), Span::new(0, 0)));
            }
        }
    }
}

fn expression(code: &mut Vec<(Op, Span)>, expr: &Expr) {
    let op = match &expr.kind {
        ExprKind::Int(n) => Op::Push(Value::Int(*n)),
        ExprKind::String(s) => Op::Push(Value::String(Rc::clone(s))),
        ExprKind::Bool(b) => Op::Push(Value::Bool(*b)),
        ExprKind::Local(slot) => Op::Load(*slot),
        ExprKind::Negate(operand) => {
            expression(code, operand);
            Op::Negate(expr.ty)
        }
        ExprKind::Binary { op, left, right } => {
            expression(code, left);
            expression(code, right);
            Op::Binary(*op, expr.ty)
        }
        ExprKind::Call { function, args } => {
            args.iter().for_each(|a| expression(code, a));
            Op::Call(*function)
        }
    };
    code.push((op, expr.span));
}
