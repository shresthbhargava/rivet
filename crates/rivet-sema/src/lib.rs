//! Name resolution and type checking. The rules are in `docs/semantics.md`.
//!
//! [`check`] turns a syntax tree into the checked form in [`ir`], or reports
//! every name and type error it finds.

pub mod ir;

use std::collections::HashMap;

use rivet_parser::{
    self as ast, BinaryOpKind, Category, Diagnostic, ExprKind, Span, StmtKind, TypeKind,
    MAX_DIAGNOSTICS,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Type {
    I32,
    I64,
    Bool,
    String,
    Unit,
}

impl Type {
    pub fn name(self) -> &'static str {
        match self {
            Type::I32 => "i32",
            Type::I64 => "i64",
            Type::Bool => "bool",
            Type::String => "string",
            Type::Unit => "unit",
        }
    }

    pub fn is_integer(self) -> bool {
        matches!(self, Type::I32 | Type::I64)
    }
}

/// Checks a program that parsed without errors.
pub fn check(program: &ast::Program) -> Result<ir::Program, Vec<Diagnostic>> {
    let mut checker = Checker {
        scopes: vec![HashMap::new()],
        slots: 0,
        diagnostics: Vec::new(),
    };
    let body = checker.statements(&program.statements);
    if checker.diagnostics.is_empty() {
        Ok(ir::Program {
            body,
            slots: checker.slots,
        })
    } else {
        Err(checker.diagnostics)
    }
}

#[derive(Clone, Copy)]
struct Symbol {
    slot: usize,
    /// `None` if the declaration was already reported as wrong. Uses of such a
    /// name stay silent, so one mistake produces one diagnostic.
    ty: Option<Type>,
}

struct Checker<'a> {
    /// Innermost scope last.
    scopes: Vec<HashMap<&'a str, Symbol>>,
    slots: usize,
    diagnostics: Vec<Diagnostic>,
}

/// In the methods below, `None` means "an error was already reported".
impl<'a> Checker<'a> {
    fn report(&mut self, category: Category, span: Span, message: impl Into<String>) {
        self.push(Diagnostic::new(category, span, message));
    }

    fn push(&mut self, diagnostic: Diagnostic) {
        if self.diagnostics.len() < MAX_DIAGNOSTICS {
            self.diagnostics.push(diagnostic);
        }
    }

    fn lookup(&self, name: &str) -> Option<Symbol> {
        self.scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(name).copied())
    }

    fn statements(&mut self, statements: &'a [ast::Stmt]) -> Vec<ir::Stmt> {
        statements
            .iter()
            .filter_map(|s| self.statement(s))
            .collect()
    }

    fn block(&mut self, block: &'a ast::Block) -> Vec<ir::Stmt> {
        self.scopes.push(HashMap::new());
        let body = self.statements(&block.statements);
        self.scopes.pop();
        body
    }

    fn statement(&mut self, statement: &'a ast::Stmt) -> Option<ir::Stmt> {
        match &statement.kind {
            StmtKind::Let(binding) | StmtKind::Const(binding) => self.binding(binding),
            StmtKind::Print(value) => Some(ir::Stmt::Print(self.expr(value, None)?)),
            StmtKind::Expr(value) => Some(ir::Stmt::Eval(self.expr(value, None)?)),
            StmtKind::If(node) => {
                let condition = self.expr(&node.condition, Some(Type::Bool));
                // Check both blocks even when the condition is wrong.
                let then_body = self.block(&node.then_block);
                let else_body = node
                    .else_block
                    .as_ref()
                    .map_or_else(Vec::new, |b| self.block(b));
                Some(ir::Stmt::If {
                    condition: condition?,
                    then_body,
                    else_body,
                })
            }
        }
    }

    fn binding(&mut self, binding: &'a ast::Binding) -> Option<ir::Stmt> {
        // Outer `None`: no annotation. Inner `None`: an invalid one.
        let annotation = binding.ty.as_ref().map(|t| self.annotation(t));
        // The new name is not yet in scope here.
        let value = self.expr(&binding.value, annotation.flatten());
        let ty = match annotation {
            Some(declared) => declared,
            None => value.as_ref().map(|v| v.ty),
        };

        let name = binding.name.name.as_str();
        let scope = self.scopes.last().expect("there is always a scope");
        if scope.contains_key(name) {
            self.report(
                Category::Name,
                binding.name.span,
                format!("'{name}' is already declared in this scope"),
            );
            return None;
        }
        let slot = self.slots;
        self.slots += 1;
        if let Some(scope) = self.scopes.last_mut() {
            scope.insert(name, Symbol { slot, ty });
        }
        Some(ir::Stmt::Store {
            slot,
            value: value?,
        })
    }

    fn annotation(&mut self, written: &ast::TypeExpr) -> Option<Type> {
        let message = match &written.kind {
            TypeKind::I32 => return Some(Type::I32),
            TypeKind::I64 => return Some(Type::I64),
            TypeKind::Bool => return Some(Type::Bool),
            TypeKind::String => return Some(Type::String),
            TypeKind::Unit => return Some(Type::Unit),
            TypeKind::F64 => String::from("'f64' is not supported yet"),
            TypeKind::Named(name) => format!("unknown type '{name}'"),
        };
        self.report(Category::Type, written.span, message);
        None
    }

    /// Checks an expression, requiring `expected` if it is given.
    fn expr(&mut self, expr: &'a ast::Expr, expected: Option<Type>) -> Option<ir::Expr> {
        let typed = self.infer(expr, expected)?;
        match expected {
            Some(wanted) if typed.ty != wanted => {
                self.report(
                    Category::Type,
                    expr.span,
                    format!("expected {}, found {}", wanted.name(), typed.ty.name()),
                );
                None
            }
            _ => Some(typed),
        }
    }

    /// Works out the type of an expression. `expected` only guides the typing
    /// of integer literals; [`Checker::expr`] enforces it.
    fn infer(&mut self, expr: &'a ast::Expr, expected: Option<Type>) -> Option<ir::Expr> {
        let span = expr.span;
        let (kind, ty) = match &expr.kind {
            ExprKind::Int(magnitude) => return self.integer(*magnitude, false, expected, span),
            ExprKind::String(text) => (ir::ExprKind::String(text.as_str().into()), Type::String),
            ExprKind::Bool(value) => (ir::ExprKind::Bool(*value), Type::Bool),
            ExprKind::Name(name) => match self.lookup(name) {
                Some(symbol) => (ir::ExprKind::Local(symbol.slot), symbol.ty?),
                None => {
                    self.report(Category::Name, span, format!("cannot find name '{name}'"));
                    return None;
                }
            },
            ExprKind::Paren(inner) => return self.infer(inner, expected),
            ExprKind::Negate(inner) => {
                // `-2147483648` is valid although `2147483648` is not.
                if let ExprKind::Int(magnitude) = inner.kind {
                    return self.integer(magnitude, true, expected, span);
                }
                let operand = self.infer(inner, expected)?;
                if !operand.ty.is_integer() {
                    self.report(
                        Category::Type,
                        span,
                        format!("'-' works on integers, found {}", operand.ty.name()),
                    );
                    return None;
                }
                let ty = operand.ty;
                (ir::ExprKind::Negate(Box::new(operand)), ty)
            }
            ExprKind::Binary { left, op, right } => {
                return self.binary(left, *op, right, expected, span)
            }
            ExprKind::Member { object, field } => {
                self.infer(object, None)?;
                self.report(
                    Category::Type,
                    field.span,
                    format!("no value has a field '{}'", field.name),
                );
                return None;
            }
        };
        Some(ir::Expr { kind, ty, span })
    }

    fn integer(
        &mut self,
        magnitude: u64,
        negative: bool,
        expected: Option<Type>,
        span: Span,
    ) -> Option<ir::Expr> {
        let ty = match expected {
            Some(Type::I64) => Type::I64,
            _ => Type::I32,
        };
        let value = if negative {
            -i128::from(magnitude)
        } else {
            i128::from(magnitude)
        };
        let value = match ty {
            Type::I32 => i32::try_from(value).ok().map(i64::from),
            _ => i64::try_from(value).ok(),
        };
        let Some(value) = value else {
            let mut diagnostic = Diagnostic::new(
                Category::Type,
                span,
                format!("integer literal does not fit in {}", ty.name()),
            );
            if ty == Type::I32 {
                diagnostic = diagnostic.with_help("declare the binding with type i64");
            }
            self.push(diagnostic);
            return None;
        };
        Some(ir::Expr {
            kind: ir::ExprKind::Int(value),
            ty,
            span,
        })
    }

    /// The type that the names and literals in an expression already fix, if
    /// any. Integer literals fix nothing.
    fn fixed_type(&self, expr: &ast::Expr) -> Option<Type> {
        match &expr.kind {
            ExprKind::Int(_) | ExprKind::Member { .. } => None,
            ExprKind::String(_) => Some(Type::String),
            ExprKind::Bool(_) => Some(Type::Bool),
            ExprKind::Name(name) => self.lookup(name)?.ty,
            ExprKind::Paren(inner) | ExprKind::Negate(inner) => self.fixed_type(inner),
            ExprKind::Binary { left, op, right } if is_arithmetic(op.kind) => {
                self.fixed_type(left).or_else(|| self.fixed_type(right))
            }
            ExprKind::Binary { .. } => Some(Type::Bool),
        }
    }

    fn binary(
        &mut self,
        left: &'a ast::Expr,
        op: ast::BinaryOp,
        right: &'a ast::Expr,
        expected: Option<Type>,
        span: Span,
    ) -> Option<ir::Expr> {
        let arithmetic = is_arithmetic(op.kind);
        // An integer type handed down by the context is used directly, which
        // also avoids rescanning the subtree at every level of a long chain.
        let operand = match expected {
            Some(wanted) if arithmetic && wanted.is_integer() => wanted,
            _ => self
                .fixed_type(left)
                .or_else(|| self.fixed_type(right))
                .unwrap_or(Type::I32),
        };

        let allowed = match op.kind {
            BinaryOpKind::Eq | BinaryOpKind::NotEq => operand != Type::Unit,
            _ => operand.is_integer(),
        };
        if !allowed {
            self.report(
                Category::Type,
                span,
                format!("'{}' does not work on {}", symbol(op.kind), operand.name()),
            );
            // Still look for other mistakes inside the operands.
            self.infer(left, None);
            self.infer(right, None);
            return None;
        }

        let left = self.expr(left, Some(operand));
        let right = self.expr(right, Some(operand));
        let ty = if arithmetic { operand } else { Type::Bool };
        Some(ir::Expr {
            kind: ir::ExprKind::Binary {
                op: op.kind,
                left: Box::new(left?),
                right: Box::new(right?),
            },
            ty,
            span,
        })
    }
}

fn is_arithmetic(op: BinaryOpKind) -> bool {
    matches!(
        op,
        BinaryOpKind::Add | BinaryOpKind::Sub | BinaryOpKind::Mul | BinaryOpKind::Div
    )
}

fn symbol(op: BinaryOpKind) -> &'static str {
    match op {
        BinaryOpKind::Add => "+",
        BinaryOpKind::Sub => "-",
        BinaryOpKind::Mul => "*",
        BinaryOpKind::Div => "/",
        BinaryOpKind::Eq => "==",
        BinaryOpKind::NotEq => "!=",
        BinaryOpKind::Less => "<",
        BinaryOpKind::Greater => ">",
        BinaryOpKind::LessEq => "<=",
        BinaryOpKind::GreaterEq => ">=",
    }
}
