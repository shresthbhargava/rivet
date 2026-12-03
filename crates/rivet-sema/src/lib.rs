//! Name resolution and type checking. The rules are in `docs/semantics.md`.
//!
//! [`check`] turns a syntax tree into the checked form in [`ir`], or reports
//! every name and type error it finds.

pub mod ir;

use std::collections::HashMap;
use std::rc::Rc;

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
        functions: HashMap::new(),
        scopes: vec![HashMap::new()],
        slots: 0,
        outer: Vec::new(),
        return_type: None,
        loops: 0,
        bodies: Vec::new(),
        diagnostics: Vec::new(),
    };
    // Signatures first, so that calls may precede declarations.
    for statement in &program.statements {
        if let StmtKind::Fn(decl) = &statement.kind {
            checker.signature(decl);
        }
    }
    let body = checker.statements(&program.statements, true);

    if !checker.diagnostics.is_empty() {
        checker.diagnostics.sort_by_key(|d| d.span.start);
        checker.diagnostics.truncate(MAX_DIAGNOSTICS);
        return Err(checker.diagnostics);
    }
    // With no errors, every function has a body, numbered from zero.
    checker.bodies.sort_by_key(|(index, _)| *index);
    Ok(ir::Program {
        functions: checker.bodies.into_iter().map(|(_, f)| f).collect(),
        main: ir::Function {
            params: 0,
            slots: checker.slots,
            body,
        },
    })
}

#[derive(Clone, Copy)]
struct Symbol {
    slot: usize,
    /// `None` if the declaration was already reported as wrong. Uses of such a
    /// name stay silent, so one mistake produces one diagnostic.
    ty: Option<Type>,
    mutable: bool,
}

#[derive(Clone)]
struct Signature {
    index: usize,
    /// Where the name is declared, to tell a declaration from a duplicate.
    declared: Span,
    /// `None` for a type that was already reported as wrong, here and below.
    params: Rc<[Option<Type>]>,
    result: Option<Type>,
}

type Scope<'a> = HashMap<&'a str, Symbol>;

struct Checker<'a> {
    functions: HashMap<&'a str, Signature>,
    /// Innermost scope last.
    scopes: Vec<Scope<'a>>,
    /// Slots used so far by the function being checked.
    slots: usize,
    /// Top-level scopes, set aside while checking a function body. Only used to
    /// explain why one of their names cannot be found.
    outer: Vec<Scope<'a>>,
    /// `None` outside a function; `Some(None)` if the return type is invalid.
    return_type: Option<Option<Type>>,
    /// Number of loops around the statement being checked.
    loops: usize,
    bodies: Vec<(usize, ir::Function)>,
    diagnostics: Vec<Diagnostic>,
}

/// Where a type annotation appears; `unit` is only allowed as a result.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Position {
    Value,
    Result,
}

/// In the methods below, `None` means "an error was already reported".
impl<'a> Checker<'a> {
    fn report(&mut self, category: Category, span: Span, message: impl Into<String>) {
        self.push(Diagnostic::new(category, span, message));
    }

    /// `check` sorts by position and truncates, since function signatures are
    /// checked before the statements around them.
    fn push(&mut self, diagnostic: Diagnostic) {
        self.diagnostics.push(diagnostic);
    }

    fn lookup(&self, name: &str) -> Option<Symbol> {
        self.scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(name).copied())
    }

    fn signature(&mut self, decl: &'a ast::FnDecl) {
        let params = decl
            .params
            .iter()
            .map(|p| self.annotation(&p.ty, Position::Value))
            .collect::<Vec<_>>()
            .into();
        let result = match &decl.return_type {
            Some(written) => self.annotation(written, Position::Result),
            None => Some(Type::Unit),
        };
        let name = decl.name.name.as_str();
        if self.functions.contains_key(name) {
            self.report(
                Category::Name,
                decl.name.span,
                format!("function '{name}' is already declared"),
            );
            return;
        }
        let signature = Signature {
            index: self.functions.len(),
            declared: decl.name.span,
            params,
            result,
        };
        self.functions.insert(name, signature);
    }

    fn statements(&mut self, statements: &'a [ast::Stmt], top_level: bool) -> Vec<ir::Stmt> {
        let mut checked = Vec::new();
        for statement in statements {
            match &statement.kind {
                StmtKind::Fn(decl) if top_level => self.function(decl),
                StmtKind::Fn(decl) => self.report(
                    Category::Name,
                    decl.name.span,
                    "functions can only be declared at the top level",
                ),
                _ => checked.extend(self.statement(statement)),
            }
        }
        checked
    }

    fn function(&mut self, decl: &'a ast::FnDecl) {
        let Some(signature) = self.functions.get(decl.name.name.as_str()).cloned() else {
            return;
        };
        // A duplicate's body is checked too, without the types of either
        // declaration, and then dropped.
        let duplicate = signature.declared != decl.name.span;
        let (params, result) = if duplicate {
            (vec![None; decl.params.len()].into(), None)
        } else {
            (signature.params, signature.result)
        };

        let top_scopes = std::mem::replace(&mut self.scopes, vec![HashMap::new()]);
        let top_slots = std::mem::replace(&mut self.slots, 0);
        self.outer = top_scopes;
        self.return_type = Some(result);

        for (param, &ty) in decl.params.iter().zip(params.iter()) {
            self.declare(&param.name, ty, false);
        }
        // Parameters and the body's own variables share one scope.
        let body = self.statements(&decl.body.statements, false);

        if result.is_some_and(|t| t != Type::Unit) && !always_returns(&decl.body.statements) {
            self.report(
                Category::Type,
                decl.name.span,
                format!(
                    "function '{}' does not return a value on every path",
                    decl.name.name
                ),
            );
        }

        let slots = std::mem::replace(&mut self.slots, top_slots);
        self.scopes = std::mem::take(&mut self.outer);
        self.return_type = None;
        if !duplicate {
            self.bodies.push((
                signature.index,
                ir::Function {
                    params: decl.params.len(),
                    slots,
                    body,
                },
            ));
        }
    }

    /// Adds a variable to the innermost scope and returns its slot.
    fn declare(&mut self, ident: &'a ast::Ident, ty: Option<Type>, mutable: bool) -> Option<usize> {
        let name = ident.name.as_str();
        let clash = if self.functions.contains_key(name) {
            Some(format!("'{name}' is already the name of a function"))
        } else if self.scopes.last().is_some_and(|s| s.contains_key(name)) {
            Some(format!("'{name}' is already declared in this scope"))
        } else {
            None
        };
        if let Some(message) = clash {
            self.report(Category::Name, ident.span, message);
            return None;
        }
        let slot = self.slots;
        self.slots += 1;
        if let Some(scope) = self.scopes.last_mut() {
            scope.insert(name, Symbol { slot, ty, mutable });
        }
        Some(slot)
    }

    fn block(&mut self, block: &'a ast::Block) -> Vec<ir::Stmt> {
        self.scopes.push(HashMap::new());
        let body = self.statements(&block.statements, false);
        self.scopes.pop();
        body
    }

    fn statement(&mut self, statement: &'a ast::Stmt) -> Option<ir::Stmt> {
        match &statement.kind {
            StmtKind::Let(binding) | StmtKind::Const(binding) => self.binding(binding),
            StmtKind::Print(value) => Some(ir::Stmt::Print(self.stored(value, None)?)),
            StmtKind::Expr(value) => Some(ir::Stmt::Eval(self.expr(value, None)?)),
            StmtKind::Return(value) => self.return_statement(value.as_ref(), statement.span),
            StmtKind::Assign(assign) => self.assign(assign),
            StmtKind::While(node) => {
                let condition = self.expr(&node.condition, Some(Type::Bool));
                self.loops += 1;
                let body = self.block(&node.body);
                self.loops -= 1;
                Some(ir::Stmt::While {
                    condition: condition?,
                    body,
                })
            }
            StmtKind::Break => self.jump(ir::Stmt::Break, "break", statement.span),
            StmtKind::Continue => self.jump(ir::Stmt::Continue, "continue", statement.span),
            // Handled by `statements`.
            StmtKind::Fn(_) => None,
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

    fn assign(&mut self, assign: &'a ast::Assign) -> Option<ir::Stmt> {
        let target = &assign.target;
        let Some(symbol) = self.lookup(&target.name) else {
            self.unknown_name(&target.name, target.span);
            self.expr(&assign.value, None);
            return None;
        };
        if !symbol.mutable {
            self.push(
                Diagnostic::new(
                    Category::Type,
                    target.span,
                    format!("cannot assign to '{}'", target.name),
                )
                .with_help("only a variable declared with 'let mut' can be changed"),
            );
        }
        // A variable whose declaration was wrong has no type to check against,
        // so checking the value would only guess at what was meant.
        let ty = symbol.ty?;
        let value = self.stored(&assign.value, Some(ty));
        symbol.mutable.then_some(ir::Stmt::Store {
            slot: symbol.slot,
            value: value?,
        })
    }

    fn jump(&mut self, jump: ir::Stmt, word: &str, span: Span) -> Option<ir::Stmt> {
        if self.loops == 0 {
            self.report(Category::Type, span, format!("'{word}' outside a loop"));
            return None;
        }
        Some(jump)
    }

    fn return_statement(&mut self, value: Option<&'a ast::Expr>, span: Span) -> Option<ir::Stmt> {
        let Some(result) = self.return_type else {
            self.report(Category::Type, span, "'return' outside a function");
            if let Some(value) = value {
                self.expr(value, None);
            }
            return None;
        };
        match value {
            Some(value) => Some(ir::Stmt::Return(Some(self.expr(value, result)?))),
            None => {
                if let Some(wanted) = result.filter(|t| *t != Type::Unit) {
                    self.report(
                        Category::Type,
                        span,
                        format!("this function must return {}", wanted.name()),
                    );
                    return None;
                }
                Some(ir::Stmt::Return(None))
            }
        }
    }

    /// Checks an expression whose value is kept or shown, so not `unit`.
    fn stored(&mut self, expr: &'a ast::Expr, expected: Option<Type>) -> Option<ir::Expr> {
        let typed = self.expr(expr, expected)?;
        if typed.ty == Type::Unit {
            self.report(Category::Type, expr.span, "this expression has no value");
            return None;
        }
        Some(typed)
    }

    fn binding(&mut self, binding: &'a ast::Binding) -> Option<ir::Stmt> {
        // Outer `None`: no annotation. Inner `None`: an invalid one.
        let annotation = binding
            .ty
            .as_ref()
            .map(|t| self.annotation(t, Position::Value));
        // The new name is not yet in scope here.
        let value = self.stored(&binding.value, annotation.flatten());
        let ty = match annotation {
            Some(declared) => declared,
            None => value.as_ref().map(|v| v.ty),
        };
        let slot = self.declare(&binding.name, ty, binding.mutable)?;
        Some(ir::Stmt::Store {
            slot,
            value: value?,
        })
    }

    fn annotation(&mut self, written: &ast::TypeExpr, position: Position) -> Option<Type> {
        let message = match &written.kind {
            TypeKind::I32 => return Some(Type::I32),
            TypeKind::I64 => return Some(Type::I64),
            TypeKind::Bool => return Some(Type::Bool),
            TypeKind::String => return Some(Type::String),
            TypeKind::Unit if position == Position::Result => return Some(Type::Unit),
            TypeKind::Unit => String::from("'unit' can only be a return type"),
            TypeKind::F64 => String::from("'f64' is not supported yet"),
            TypeKind::Named(name) => format!("unknown type '{name}'"),
        };
        self.report(Category::Type, written.span, message);
        None
    }

    fn call(
        &mut self,
        callee: &'a ast::Ident,
        args: &'a [ast::Expr],
        span: Span,
    ) -> Option<ir::Expr> {
        let name = callee.name.as_str();
        // Variables cannot share a function's name, so the order is free.
        let Some(signature) = self.functions.get(name).cloned() else {
            let message = if self.lookup(name).is_some() {
                format!("'{name}' is not a function")
            } else {
                format!("cannot find function '{name}'")
            };
            self.report(Category::Name, callee.span, message);
            for arg in args {
                self.expr(arg, None);
            }
            return None;
        };
        let wanted = signature.params.len();
        if args.len() != wanted {
            let plural = if wanted == 1 { "" } else { "s" };
            let found = args.len();
            self.report(
                Category::Type,
                span,
                format!("'{name}' takes {wanted} argument{plural}, found {found}"),
            );
            for arg in args {
                self.expr(arg, None);
            }
            return None;
        }
        // Check every argument before giving up, to report all their errors.
        let checked: Vec<Option<ir::Expr>> = args
            .iter()
            .zip(signature.params.iter())
            .map(|(arg, ty)| self.expr(arg, *ty))
            .collect();
        Some(ir::Expr {
            kind: ir::ExprKind::Call {
                function: signature.index,
                args: checked.into_iter().collect::<Option<_>>()?,
            },
            ty: signature.result?,
            span,
        })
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
                    self.unknown_name(name, span);
                    return None;
                }
            },
            ExprKind::Call { callee, args } => return self.call(callee, args, span),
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

    fn unknown_name(&mut self, name: &str, span: Span) {
        let diagnostic = if self.functions.contains_key(name) {
            Diagnostic::new(Category::Name, span, format!("'{name}' is a function"))
                .with_help(format!("call it with {name}(...)"))
        } else {
            let diagnostic =
                Diagnostic::new(Category::Name, span, format!("cannot find name '{name}'"));
            if self.outer.iter().any(|scope| scope.contains_key(name)) {
                diagnostic.with_help(
                    "a function cannot use variables declared outside it; pass a parameter",
                )
            } else {
                diagnostic
            }
        };
        self.push(diagnostic);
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
            ExprKind::Call { callee, .. } => self.functions.get(callee.name.as_str())?.result,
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

/// Whether execution cannot reach the end of these statements.
fn always_returns(statements: &[ast::Stmt]) -> bool {
    statements.iter().any(|s| match &s.kind {
        StmtKind::Return(_) => true,
        StmtKind::If(node) => node.else_block.as_ref().is_some_and(|else_block| {
            always_returns(&node.then_block.statements) && always_returns(&else_block.statements)
        }),
        _ => false,
    })
}

fn is_arithmetic(op: BinaryOpKind) -> bool {
    matches!(
        op,
        BinaryOpKind::Add
            | BinaryOpKind::Sub
            | BinaryOpKind::Mul
            | BinaryOpKind::Div
            | BinaryOpKind::Rem
    )
}

fn symbol(op: BinaryOpKind) -> &'static str {
    match op {
        BinaryOpKind::Add => "+",
        BinaryOpKind::Sub => "-",
        BinaryOpKind::Mul => "*",
        BinaryOpKind::Div => "/",
        BinaryOpKind::Rem => "%",
        BinaryOpKind::Eq => "==",
        BinaryOpKind::NotEq => "!=",
        BinaryOpKind::Less => "<",
        BinaryOpKind::Greater => ">",
        BinaryOpKind::LessEq => "<=",
        BinaryOpKind::GreaterEq => ">=",
    }
}
