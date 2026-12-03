//! A tree-walking interpreter for checked programs. The execution rules are in
//! `docs/semantics.md`.
//!
//! The only effect a program can have is writing to the output it is given.

use std::fmt;
use std::io::Write;
use std::rc::Rc;

use rivet_parser::{BinaryOpKind, Category, Diagnostic, Span};
use rivet_sema::ir::{Expr, ExprKind, Program, Stmt};
use rivet_sema::Type;

/// Runs a program, writing `print` output to `out`.
///
/// Stops at the first runtime error. Output written before it stays written.
pub fn run(program: &Program, out: &mut dyn Write) -> Result<(), Diagnostic> {
    let mut machine = Machine {
        slots: vec![None; program.slots],
        out,
    };
    machine.statements(&program.body)
}

#[derive(Clone, PartialEq, Eq)]
enum Value {
    /// Both `i32` and `i64`; `i32` results are range-checked.
    Int(i64),
    Bool(bool),
    /// Shared, so that copying a variable does not copy its text.
    String(Rc<str>),
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Int(n) => write!(f, "{n}"),
            Value::Bool(b) => write!(f, "{b}"),
            Value::String(s) => f.write_str(s),
        }
    }
}

struct Machine<'a> {
    slots: Vec<Option<Value>>,
    out: &'a mut dyn Write,
}

impl Machine<'_> {
    fn statements(&mut self, statements: &[Stmt]) -> Result<(), Diagnostic> {
        for statement in statements {
            match statement {
                Stmt::Store { slot, value } => {
                    let result = self.eval(value)?;
                    *self
                        .slots
                        .get_mut(*slot)
                        .ok_or_else(|| invalid(value.span))? = Some(result);
                }
                Stmt::Print(value) => {
                    let result = self.eval(value)?;
                    writeln!(self.out, "{result}")
                        .map_err(|e| error(value.span, format!("could not write output: {e}")))?;
                }
                Stmt::Eval(value) => {
                    self.eval(value)?;
                }
                Stmt::If {
                    condition,
                    then_body,
                    else_body,
                } => {
                    let Value::Bool(taken) = self.eval(condition)? else {
                        return Err(invalid(condition.span));
                    };
                    self.statements(if taken { then_body } else { else_body })?;
                }
            }
        }
        Ok(())
    }

    fn eval(&mut self, expr: &Expr) -> Result<Value, Diagnostic> {
        let span = expr.span;
        Ok(match &expr.kind {
            ExprKind::Int(n) => Value::Int(*n),
            ExprKind::String(s) => Value::String(s.clone()),
            ExprKind::Bool(b) => Value::Bool(*b),
            ExprKind::Local(slot) => self
                .slots
                .get(*slot)
                .cloned()
                .flatten()
                .ok_or_else(|| invalid(span))?,
            ExprKind::Negate(operand) => {
                let Value::Int(n) = self.eval(operand)? else {
                    return Err(invalid(span));
                };
                integer(n.checked_neg(), expr.ty, "negation", span)?
            }
            ExprKind::Binary { op, left, right } => {
                let left = self.eval(left)?;
                let right = self.eval(right)?;
                binary(*op, left, right, expr.ty, span)?
            }
        })
    }
}

fn binary(
    op: BinaryOpKind,
    left: Value,
    right: Value,
    ty: Type,
    span: Span,
) -> Result<Value, Diagnostic> {
    match op {
        BinaryOpKind::Eq => return Ok(Value::Bool(left == right)),
        BinaryOpKind::NotEq => return Ok(Value::Bool(left != right)),
        _ => {}
    }
    let (Value::Int(a), Value::Int(b)) = (left, right) else {
        return Err(invalid(span));
    };
    match op {
        BinaryOpKind::Add => integer(a.checked_add(b), ty, "addition", span),
        BinaryOpKind::Sub => integer(a.checked_sub(b), ty, "subtraction", span),
        BinaryOpKind::Mul => integer(a.checked_mul(b), ty, "multiplication", span),
        BinaryOpKind::Div if b == 0 => Err(error(span, "division by zero")),
        BinaryOpKind::Div => integer(a.checked_div(b), ty, "division", span),
        BinaryOpKind::Less => Ok(Value::Bool(a < b)),
        BinaryOpKind::Greater => Ok(Value::Bool(a > b)),
        BinaryOpKind::LessEq => Ok(Value::Bool(a <= b)),
        BinaryOpKind::GreaterEq => Ok(Value::Bool(a >= b)),
        BinaryOpKind::Eq | BinaryOpKind::NotEq => Err(invalid(span)),
    }
}

/// Accepts an arithmetic result only if it fits the expression's type.
fn integer(result: Option<i64>, ty: Type, what: &str, span: Span) -> Result<Value, Diagnostic> {
    result
        .filter(|n| ty != Type::I32 || i32::try_from(*n).is_ok())
        .map(Value::Int)
        .ok_or_else(|| error(span, format!("{} overflow in {what}", ty.name())))
}

fn error(span: Span, message: impl Into<String>) -> Diagnostic {
    Diagnostic::new(Category::Runtime, span, message)
}

/// Only reachable with a hand-built program that `check` would not produce.
fn invalid(span: Span) -> Diagnostic {
    error(span, "internal error: malformed program")
}
