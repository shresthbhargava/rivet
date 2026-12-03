//! Executes checked programs. The rules are in `docs/semantics.md`.
//!
//! A program is first flattened into instructions (see `compile.rs`), then run
//! by a small stack machine. The machine keeps Rivet's call stack on the heap,
//! so deep recursion never uses up the host's stack and the limits below behave
//! the same in every build.
//!
//! The only effect a program can have is writing to the output it is given.

mod compile;

use std::fmt;
use std::io::Write;
use std::rc::Rc;

use rivet_parser::{BinaryOpKind, Category, Diagnostic, Span};
use rivet_sema::ir::Program;
use rivet_sema::Type;

use compile::{Chunk, Op};

/// Maximum number of calls active at once.
pub const MAX_CALL_DEPTH: usize = 10_000;

/// Maximum variables and pending operands across all active calls.
pub const MAX_STACK_VALUES: usize = 1 << 20;

/// Runs a program, writing `print` output to `out`.
///
/// Stops at the first runtime error. Output written before it stays written.
/// The program may run forever; see [`run_with_budget`].
pub fn run(program: &Program, out: &mut dyn Write) -> Result<(), Diagnostic> {
    run_with_budget(program, out, u64::MAX)
}

/// Like [`run`], but allows at most `max_steps` steps. A step is one function
/// call or one pass through a loop body, as `docs/semantics.md` defines.
pub fn run_with_budget(
    program: &Program,
    out: &mut dyn Write,
    max_steps: u64,
) -> Result<(), Diagnostic> {
    let functions: Vec<Chunk> = program.functions.iter().map(compile::compile).collect();
    let main = compile::compile(&program.main);
    execute(&functions, &main, out, max_steps)
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) enum Value {
    /// Both `i32` and `i64`; `i32` results are range-checked.
    Int(i64),
    Bool(bool),
    /// Shared, so that copying a variable does not copy its text.
    String(Rc<str>),
    /// What a function without a result returns, and the filler for variables
    /// not yet assigned.
    Unit,
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Int(n) => write!(f, "{n}"),
            Value::Bool(b) => write!(f, "{b}"),
            Value::String(s) => f.write_str(s),
            Value::Unit => Ok(()),
        }
    }
}

/// One active function.
struct Frame<'a> {
    chunk: &'a Chunk,
    /// Next instruction.
    next: usize,
    /// Where this function's variables start on the value stack.
    base: usize,
}

/// Steps still allowed.
struct Budget {
    limit: u64,
    left: u64,
}

impl Budget {
    fn charge(&mut self, span: Span) -> Result<(), Diagnostic> {
        self.left = self.left.checked_sub(1).ok_or_else(|| {
            let limit = self.limit;
            error(span, format!("step budget exhausted (limit {limit})"))
        })?;
        Ok(())
    }
}

fn execute(
    functions: &[Chunk],
    main: &Chunk,
    out: &mut dyn Write,
    max_steps: u64,
) -> Result<(), Diagnostic> {
    let mut budget = Budget {
        limit: max_steps,
        left: max_steps,
    };
    // Variables of each active function, each followed by its pending operands.
    let mut stack: Vec<Value> = vec![Value::Unit; main.slots];
    // Callers of the current frame.
    let mut callers: Vec<Frame> = Vec::new();
    let mut frame = Frame {
        chunk: main,
        next: 0,
        base: 0,
    };

    loop {
        let Some((op, span)) = frame.chunk.code.get(frame.next) else {
            return Err(invalid(Span::new(0, 0)));
        };
        let span = *span;
        frame.next += 1;
        let pop = |stack: &mut Vec<Value>| stack.pop().ok_or_else(|| invalid(span));

        match op {
            Op::Push(value) => stack.push(value.clone()),
            Op::Load(slot) => {
                let value = stack.get(frame.base + slot).cloned();
                stack.push(value.ok_or_else(|| invalid(span))?);
            }
            Op::Store(slot) => {
                let value = pop(&mut stack)?;
                *stack
                    .get_mut(frame.base + slot)
                    .ok_or_else(|| invalid(span))? = value;
            }
            Op::Negate(ty) => {
                let Value::Int(n) = pop(&mut stack)? else {
                    return Err(invalid(span));
                };
                stack.push(integer(n.checked_neg(), *ty, "negation", span)?);
            }
            Op::Binary(op, ty) => {
                let right = pop(&mut stack)?;
                let left = pop(&mut stack)?;
                stack.push(binary(*op, left, right, *ty, span)?);
            }
            Op::Print => {
                let value = pop(&mut stack)?;
                writeln!(out, "{value}")
                    .map_err(|e| error(span, format!("could not write output: {e}")))?;
            }
            Op::Pop => {
                pop(&mut stack)?;
            }
            Op::JumpIfFalse(target) => {
                let Value::Bool(condition) = pop(&mut stack)? else {
                    return Err(invalid(span));
                };
                if !condition {
                    frame.next = *target;
                }
            }
            Op::Jump(target) => frame.next = *target,
            Op::Step => budget.charge(span)?,
            Op::Call(function) => {
                budget.charge(span)?;
                let chunk = functions.get(*function).ok_or_else(|| invalid(span))?;
                if callers.len() == MAX_CALL_DEPTH {
                    return Err(error(
                        span,
                        format!("call depth exceeded (limit {MAX_CALL_DEPTH})"),
                    ));
                }
                // The arguments already on the stack become the first slots.
                let base = stack
                    .len()
                    .checked_sub(chunk.params)
                    .ok_or_else(|| invalid(span))?;
                let size = base.saturating_add(chunk.slots);
                if size > MAX_STACK_VALUES {
                    return Err(error(
                        span,
                        format!("stack size exceeded (limit {MAX_STACK_VALUES} values)"),
                    ));
                }
                stack.resize(size, Value::Unit);
                let callee = Frame {
                    chunk,
                    next: 0,
                    base,
                };
                callers.push(std::mem::replace(&mut frame, callee));
            }
            Op::Return => {
                let result = pop(&mut stack)?;
                let Some(caller) = callers.pop() else {
                    return Ok(());
                };
                stack.truncate(frame.base);
                stack.push(result);
                frame = caller;
            }
        }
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
        BinaryOpKind::Rem if b == 0 => Err(error(span, "remainder by zero")),
        BinaryOpKind::Div => integer(a.checked_div(b), ty, "division", span),
        // Values are held as i64, where `checked_rem` cannot see that the i32
        // quotient overflows.
        BinaryOpKind::Rem if ty == Type::I32 && a == i64::from(i32::MIN) && b == -1 => {
            Err(error(span, "i32 overflow in remainder"))
        }
        BinaryOpKind::Rem => integer(a.checked_rem(b), ty, "remainder", span),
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
