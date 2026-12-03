use crate::ast::*;
use rivet_lexer::{Category, Diagnostic, Span, Token, TokenKind, MAX_DIAGNOSTICS};

/// Maximum nesting of blocks and parentheses combined. Each level recurses in
/// the parser, so this bounds stack use (including on a 1 MiB main thread).
pub const MAX_NESTING_DEPTH: usize = 128;

/// Maximum binary operators in one expression. `a + b + c ...` builds a
/// left-deep tree, and anything that walks or drops the AST recurses over it.
pub const MAX_OPERATORS_PER_EXPRESSION: usize = 512;

/// A parse step either produces a node or the diagnostic explaining why not.
type ParseResult<T> = Result<T, Diagnostic>;

/// The parser consumes a token stream and produces an AST.
///
/// CONCEPT: Recursive Descent Parsing
/// Each grammar rule becomes a function. parse_statement() handles statements,
/// parse_expression() handles expressions, etc. Functions call each other
/// recursively, which is why this technique is called "recursive descent."
///
/// This is how most real compilers work: GCC, Rust's rustc, V8, Python.
///
/// CONCEPT: Error recovery
/// A failed statement is reported and dropped. The parser then skips to the
/// next likely statement boundary and carries on, so one run can report
/// several independent mistakes.
pub struct Parser {
    /// Always ends with an `Eof` token.
    tokens: Vec<Token>,
    position: usize,
    /// Current block and parenthesis nesting.
    depth: usize,
    /// Open parentheses in the current expression. Newlines are plain
    /// whitespace while this is non-zero.
    parens: usize,
    /// Binary operators seen so far in the current expression.
    operators: usize,
    diagnostics: Vec<Diagnostic>,
}

impl Parser {
    pub fn new(mut tokens: Vec<Token>) -> Self {
        if tokens.last().is_none_or(|t| t.kind != TokenKind::Eof) {
            let end = tokens.last().map_or(0, |t| t.span.end);
            tokens.push(Token::eof(end));
        }
        Parser {
            tokens,
            position: 0,
            depth: 0,
            parens: 0,
            operators: 0,
            diagnostics: Vec::new(),
        }
    }

    /// Look at the current token without consuming it.
    fn peek(&self) -> &Token {
        &self.tokens[self.position]
    }

    fn at(&self, kind: TokenKind) -> bool {
        self.peek().kind == kind
    }

    /// Consume and return the current token. The final `Eof` token is never
    /// consumed.
    fn advance(&mut self) -> Token {
        let token = self.tokens[self.position].clone();
        if token.kind != TokenKind::Eof {
            self.position += 1;
        }
        token
    }

    /// Span of the most recently consumed token: where the current node ends.
    fn previous_span(&self) -> Span {
        self.tokens[self.position.saturating_sub(1)].span
    }

    /// Consume the current token if it has the expected kind. On failure
    /// nothing is consumed, so recovery can still see the token.
    ///
    /// CONCEPT: The ? operator
    /// `?` unwraps Ok(value) and returns the value, or early-returns Err.
    /// So `self.expect(TokenKind::Let)?` either gives us the token
    /// or returns early from the current function with an error.
    fn expect(&mut self, kind: TokenKind) -> ParseResult<Token> {
        if self.peek().kind == kind {
            Ok(self.advance())
        } else {
            Err(self.unexpected(&format!("expected {}", spelling(&kind))))
        }
    }

    fn expect_name(&mut self) -> ParseResult<Ident> {
        if !self.at(TokenKind::Identifier) {
            let mut diagnostic = self.unexpected("expected a name");
            if is_reserved(&self.peek().kind) {
                diagnostic =
                    diagnostic.with_help("this word is reserved and cannot be used as a name");
            }
            return Err(diagnostic);
        }
        let token = self.advance();
        Ok(Ident {
            name: token.value,
            span: token.span,
        })
    }

    // ================================================================
    // DIAGNOSTICS AND RECOVERY
    // ================================================================

    fn error_at(&self, span: Span, message: impl Into<String>) -> Diagnostic {
        Diagnostic::new(Category::Syntax, span, message)
    }

    /// "<expected>, got <current token>".
    fn unexpected(&self, expected: &str) -> Diagnostic {
        let token = self.peek();
        if token.kind == TokenKind::Semicolon {
            return self
                .error_at(token.span, "semicolons are not supported")
                .with_help("end a statement with a newline");
        }
        let diagnostic = self.error_at(token.span, format!("{expected}, got {}", describe(token)));
        if token.newline_before && starts_continuation(&token.kind) {
            diagnostic.with_help(
                "a line starting with an operator does not continue the line above; \
                 end that line with the operator, or use parentheses",
            )
        } else {
            diagnostic
        }
    }

    fn report(&mut self, diagnostic: Diagnostic) {
        let start = diagnostic.span.start;
        let repeated = self
            .diagnostics
            .last()
            .is_some_and(|d| d.span.start == start);
        if self.diagnostics.len() < MAX_DIAGNOSTICS && !repeated && !self.already_reported(start) {
            self.diagnostics.push(diagnostic);
        }
    }

    /// True if a syntax error at `start` would only restate a lexical error.
    fn already_reported(&self, start: usize) -> bool {
        let Ok(index) = self.tokens.binary_search_by_key(&start, |t| t.span.start) else {
            return false;
        };
        match self.tokens[index].kind {
            TokenKind::Error => true,
            // An unterminated string swallows the rest of the file.
            TokenKind::Eof => index.checked_sub(1).is_some_and(|i| {
                self.tokens[i].kind == TokenKind::Error && self.tokens[i].value == "\""
            }),
            _ => false,
        }
    }

    /// Skip the rest of a failed statement that began at token `start`.
    ///
    /// Stops before a token that starts a new line, or before the `}` that
    /// closes the current block. Brace groups are skipped whole. Always makes
    /// progress unless the current token is that closing `}`.
    fn synchronize(&mut self, start: usize, in_block: bool) {
        let failed_if = self.tokens[start].kind == TokenKind::If;
        let mut braces = 0usize;
        if self.position == start {
            if in_block && self.at(TokenKind::RightBrace) {
                return;
            }
            if self.advance().kind == TokenKind::LeftBrace {
                braces = 1;
            }
        }
        while !self.at(TokenKind::Eof) {
            if braces == 0 {
                let token = self.peek();
                if in_block && token.kind == TokenKind::RightBrace {
                    return;
                }
                // A line starting with `{`, or with the `else` of a failed
                // `if`, belongs to what failed.
                let belongs = token.kind == TokenKind::LeftBrace
                    || (failed_if && token.kind == TokenKind::Else);
                if token.newline_before && !belongs {
                    return;
                }
            }
            match self.advance().kind {
                TokenKind::LeftBrace => braces += 1,
                TokenKind::RightBrace => braces = braces.saturating_sub(1),
                _ => {}
            }
        }
    }

    /// Enter one level of nesting. On success the caller must decrement
    /// `depth` when it leaves, whether or not parsing inside succeeded.
    fn enter_nesting(&mut self) -> ParseResult<()> {
        if self.depth == MAX_NESTING_DEPTH {
            return Err(Diagnostic::new(
                Category::Limit,
                self.peek().span,
                format!("maximum expression nesting exceeded (limit {MAX_NESTING_DEPTH})"),
            ));
        }
        self.depth += 1;
        Ok(())
    }

    // ================================================================
    // TOP-LEVEL
    // ================================================================

    /// Parse the entire program.
    ///
    /// Statements that fail to parse are left out of the returned program, so
    /// it is only complete when no diagnostics are returned.
    pub fn parse(&mut self) -> (Program, Vec<Diagnostic>) {
        let statements = self.parse_statements(false);
        let end = self.tokens.last().map_or(0, |t| t.span.end);
        let program = Program {
            statements,
            span: Span::new(0, end),
        };
        (program, std::mem::take(&mut self.diagnostics))
    }

    // ================================================================
    // STATEMENTS
    // ================================================================

    /// Statements up to end of file, or up to `}` inside a block.
    fn parse_statements(&mut self, in_block: bool) -> Vec<Stmt> {
        let mut statements = Vec::new();
        // True once a statement has been attempted in this list. A new line
        // beginning with `-` then cannot start a statement: it would silently
        // split `let x = 1` / `- 2` in two. Parentheses are the way to write it.
        let mut follows_statement = false;
        loop {
            if self.diagnostics.len() >= MAX_DIAGNOSTICS {
                self.position = self.tokens.len() - 1;
            }
            match self.peek().kind {
                TokenKind::Eof => break,
                TokenKind::RightBrace if in_block => break,
                _ => {}
            }
            let start = self.position;
            let line_starts_with_minus =
                follows_statement && self.at(TokenKind::Minus) && self.peek().newline_before;
            follows_statement = true;
            let outcome = if line_starts_with_minus {
                Err(self.unexpected("expected expression"))
            } else {
                match self.parse_statement() {
                    Ok(statement) => {
                        statements.push(statement);
                        self.expect_statement_end()
                    }
                    Err(diagnostic) => Err(diagnostic),
                }
            };
            if let Err(diagnostic) = outcome {
                self.report(diagnostic);
                self.synchronize(start, in_block);
            }
        }
        statements
    }

    /// A statement must be followed by a newline, `}` or end of file.
    fn expect_statement_end(&self) -> ParseResult<()> {
        let token = self.peek();
        if token.newline_before || matches!(token.kind, TokenKind::Eof | TokenKind::RightBrace) {
            Ok(())
        } else {
            Err(self.unexpected("expected end of statement"))
        }
    }

    /// Dispatch to the correct statement parser based on the current token.
    fn parse_statement(&mut self) -> ParseResult<Stmt> {
        let start = self.peek().span;
        let kind = match self.peek().kind {
            TokenKind::Let => StmtKind::Let(self.parse_binding()?),
            TokenKind::Const => StmtKind::Const(self.parse_binding()?),
            TokenKind::Print => {
                self.advance();
                StmtKind::Print(self.parse_expression()?)
            }
            TokenKind::If => StmtKind::If(self.parse_if()?),
            TokenKind::While => StmtKind::While(self.parse_while()?),
            TokenKind::Break => {
                self.advance();
                StmtKind::Break
            }
            TokenKind::Continue => {
                self.advance();
                StmtKind::Continue
            }
            TokenKind::Fn => StmtKind::Fn(self.parse_fn()?),
            TokenKind::Return => StmtKind::Return(self.parse_return()?),
            TokenKind::Else => {
                return Err(self.error_at(start, "'else' without a matching 'if'"));
            }
            TokenKind::RightBrace => return Err(self.error_at(start, "unmatched '}'")),
            ref kind if is_reserved_for_agents(kind) => {
                let word = &self.peek().value;
                return Err(self
                    .error_at(start, format!("'{word}' is reserved but not supported yet"))
                    .with_help("agent features are planned; see docs/design/agents.md"));
            }
            // An expression, or the target of an assignment.
            _ => self.parse_expression_or_assignment()?,
        };
        Ok(Stmt {
            kind,
            span: start.to(self.previous_span()),
        })
    }

    /// <expr> | <name> = <expr>
    fn parse_expression_or_assignment(&mut self) -> ParseResult<StmtKind> {
        let expr = self.parse_expression()?;
        // As elsewhere, a complete expression does not continue on a new line.
        if !self.at(TokenKind::Equals) || self.peek().newline_before {
            return Ok(StmtKind::Expr(expr));
        }
        let ExprKind::Name(name) = expr.kind else {
            return Err(self.error_at(expr.span, "only a variable can be assigned to"));
        };
        self.advance(); // consume '='
        let value = self.parse_expression()?;
        Ok(StmtKind::Assign(Assign {
            target: Ident {
                name,
                span: expr.span,
            },
            value,
        }))
    }

    /// while <condition> <block>
    fn parse_while(&mut self) -> ParseResult<WhileStmt> {
        self.advance(); // consume 'while'
        let condition = self.parse_expression()?;
        let body = self.parse_block()?;
        Ok(WhileStmt { condition, body })
    }

    /// (let [mut] | const) <name> [: <type>] = <expr>
    fn parse_binding(&mut self) -> ParseResult<Binding> {
        let keyword = self.advance().kind; // 'let' or 'const'
        let mutable = self.at(TokenKind::Mut);
        if mutable {
            if keyword == TokenKind::Const {
                return Err(self
                    .error_at(self.peek().span, "a 'const' cannot be 'mut'")
                    .with_help("use 'let mut' for a variable that changes"));
            }
            self.advance();
        }
        let name = self.expect_name()?;

        // CONCEPT: Option — the type annotation might not exist.
        // "let x = 10" has no annotation → None
        // "let x: i32 = 10" has one → Some(..)
        let ty = if self.at(TokenKind::Colon) {
            self.advance(); // consume ':'
            Some(self.parse_type()?)
        } else {
            None
        };

        self.expect(TokenKind::Equals)?;
        let value = self.parse_expression()?;
        Ok(Binding {
            mutable,
            name,
            ty,
            value,
        })
    }

    /// if <condition> <block> [else <block>]
    fn parse_if(&mut self) -> ParseResult<IfStmt> {
        self.advance(); // consume 'if'
        let condition = self.parse_expression()?;
        let then_block = self.parse_block()?;

        // `else` may start a new line: it cannot begin a statement, so there
        // is nothing else it could mean.
        let else_block = if self.at(TokenKind::Else) {
            self.advance();
            Some(self.parse_block()?)
        } else {
            None
        };

        Ok(IfStmt {
            condition,
            then_block,
            else_block,
        })
    }

    /// fn <name> ( [<param> {, <param>}] ) [-> <type>] <block>
    fn parse_fn(&mut self) -> ParseResult<FnDecl> {
        self.advance(); // consume 'fn'
        let name = self.expect_name()?;
        self.expect(TokenKind::LeftParen)?;
        let mut params = Vec::new();
        while !self.at(TokenKind::RightParen) {
            let name = self.expect_name()?;
            self.expect(TokenKind::Colon)?;
            let ty = self.parse_type()?;
            params.push(Param { name, ty });
            if !self.at(TokenKind::Comma) {
                break;
            }
            self.advance(); // consume ','
            if self.at(TokenKind::RightParen) {
                return Err(self.unexpected("expected a name"));
            }
        }
        self.expect(TokenKind::RightParen)?;

        let return_type = if self.at(TokenKind::Arrow) {
            self.advance();
            Some(self.parse_type()?)
        } else {
            None
        };
        let body = self.parse_block()?;
        Ok(FnDecl {
            name,
            params,
            return_type,
            body,
        })
    }

    /// return [<expr>]
    ///
    /// The statement can end right after `return`, so by the newline rule a
    /// value must start on the same line.
    fn parse_return(&mut self) -> ParseResult<Option<Expr>> {
        self.advance(); // consume 'return'
        let token = self.peek();
        if token.newline_before || matches!(token.kind, TokenKind::Eof | TokenKind::RightBrace) {
            Ok(None)
        } else {
            self.parse_expression().map(Some)
        }
    }

    /// { <statement>* }
    fn parse_block(&mut self) -> ParseResult<Block> {
        self.enter_nesting()?;
        let block = self.parse_braced_statements();
        self.depth -= 1;
        block
    }

    fn parse_braced_statements(&mut self) -> ParseResult<Block> {
        let open = self.expect(TokenKind::LeftBrace)?.span;
        let statements = self.parse_statements(true);
        let close = self.expect(TokenKind::RightBrace)?.span;
        Ok(Block {
            statements,
            span: open.to(close),
        })
    }

    // ================================================================
    // EXPRESSIONS
    // ================================================================

    /// CONCEPT: Operator Precedence via Recursive Descent
    ///
    /// Each level of the expression grammar is a separate function.
    /// Higher-precedence operators are parsed deeper in the call stack.
    ///
    /// parse_expression    → comparison (==, !=, <, >, <=, >=)
    ///   parse_comparison  → addition (+, -)
    ///     parse_addition  → multiplication (*, /)
    ///       parse_multiplication → primary (literals, identifiers)
    ///
    /// This means: 2 + 3 * 4 is parsed as 2 + (3 * 4), not (2 + 3) * 4
    /// because * is deeper (higher precedence) than +.
    ///
    /// `parse_expression` starts a new expression; parentheses re-enter at
    /// `parse_comparison` so their operators count toward the same limit.
    fn parse_expression(&mut self) -> ParseResult<Expr> {
        self.operators = 0;
        self.parens = 0;
        self.parse_comparison()
    }

    /// Whether the current token may extend an expression that is already
    /// complete. On a new line it may only do so inside parentheses.
    fn can_continue(&self) -> bool {
        self.parens > 0 || !self.peek().newline_before
    }

    /// Consume a binary operator, enforcing the per-expression limit.
    fn consume_operator(&mut self, kind: BinaryOpKind) -> ParseResult<BinaryOp> {
        if self.operators == MAX_OPERATORS_PER_EXPRESSION {
            return Err(self.error_at(
                self.peek().span,
                format!("expression has too many operators (limit {MAX_OPERATORS_PER_EXPRESSION})"),
            ));
        }
        self.operators += 1;
        Ok(BinaryOp {
            kind,
            span: self.advance().span,
        })
    }

    fn parse_comparison(&mut self) -> ParseResult<Expr> {
        let mut left = self.parse_addition()?;

        loop {
            let kind = match self.peek().kind {
                TokenKind::EqualsEquals => BinaryOpKind::Eq,
                TokenKind::BangEquals => BinaryOpKind::NotEq,
                TokenKind::Less => BinaryOpKind::Less,
                TokenKind::Greater => BinaryOpKind::Greater,
                TokenKind::LessEquals => BinaryOpKind::LessEq,
                TokenKind::GreaterEquals => BinaryOpKind::GreaterEq,
                _ => break,
            };
            if !self.can_continue() {
                break;
            }
            let op = self.consume_operator(kind)?;
            let right = self.parse_addition()?;
            left = binary(left, op, right);
        }

        Ok(left)
    }

    fn parse_addition(&mut self) -> ParseResult<Expr> {
        let mut left = self.parse_multiplication()?;

        loop {
            let kind = match self.peek().kind {
                TokenKind::Plus => BinaryOpKind::Add,
                TokenKind::Minus => BinaryOpKind::Sub,
                _ => break,
            };
            if !self.can_continue() {
                break;
            }
            let op = self.consume_operator(kind)?;
            let right = self.parse_multiplication()?;
            left = binary(left, op, right);
        }

        Ok(left)
    }

    fn parse_multiplication(&mut self) -> ParseResult<Expr> {
        let mut left = self.parse_unary()?;

        loop {
            let kind = match self.peek().kind {
                TokenKind::Star => BinaryOpKind::Mul,
                TokenKind::Slash => BinaryOpKind::Div,
                TokenKind::Percent => BinaryOpKind::Rem,
                _ => break,
            };
            if !self.can_continue() {
                break;
            }
            let op = self.consume_operator(kind)?;
            let right = self.parse_unary()?;
            left = binary(left, op, right);
        }

        Ok(left)
    }

    /// `-` <unary> | <primary>
    ///
    /// Negation binds tighter than `*`, so `-2 * 3` is `(-2) * 3`. Each `-`
    /// recurses, so it counts toward the nesting limit like a parenthesis.
    fn parse_unary(&mut self) -> ParseResult<Expr> {
        // A newline before `-` is allowed here: an expression that is still
        // missing its first operand may start on a new line.
        if !self.at(TokenKind::Minus) {
            return self.parse_primary();
        }
        let minus = self.peek().span;
        self.enter_nesting()?;
        self.advance(); // consume '-'
        let operand = self.parse_unary();
        self.depth -= 1;
        let operand = operand?;
        Ok(Expr {
            span: minus.to(operand.span),
            kind: ExprKind::Negate(Box::new(operand)),
        })
    }

    /// Primary expressions: literals, identifiers, member access, grouped expressions.
    fn parse_primary(&mut self) -> ParseResult<Expr> {
        let span = self.peek().span;
        let kind = match self.peek().kind {
            TokenKind::Integer => {
                // The lexer only produces digits, so failure means too large.
                let value = self
                    .peek()
                    .value
                    .parse::<i64>()
                    .map_err(|_| self.error_at(span, "integer literal is too large"))?;
                self.advance();
                ExprKind::Int(value.unsigned_abs())
            }
            TokenKind::String => ExprKind::String(self.advance().value),
            TokenKind::True => {
                self.advance();
                ExprKind::Bool(true)
            }
            TokenKind::False => {
                self.advance();
                ExprKind::Bool(false)
            }
            TokenKind::Identifier => return self.parse_name_member_or_call(),
            TokenKind::LeftParen => return self.parse_parenthesized(),
            _ => return Err(self.unexpected("expected expression")),
        };
        Ok(Expr { kind, span })
    }

    /// <name> [. <field>] | <name> ( <args> )
    ///
    /// The `(` of a call must be on the same line as the name, even inside
    /// parentheses: a line beginning with `(` is never a call.
    fn parse_name_member_or_call(&mut self) -> ParseResult<Expr> {
        let token = self.advance();
        if self.at(TokenKind::LeftParen) && !self.peek().newline_before {
            return self.parse_call(Ident {
                name: token.value,
                span: token.span,
            });
        }
        let name = Expr {
            kind: ExprKind::Name(token.value),
            span: token.span,
        };

        if !self.at(TokenKind::Dot) || !self.can_continue() {
            return Ok(name);
        }
        self.advance(); // consume '.'
        let field = self.expect_name()?;
        Ok(Expr {
            span: name.span.to(field.span),
            kind: ExprKind::Member {
                object: Box::new(name),
                field,
            },
        })
    }

    /// ( [<expr> {, <expr>}] ), after the callee. Counts toward the nesting
    /// limit like a parenthesis.
    fn parse_call(&mut self, callee: Ident) -> ParseResult<Expr> {
        self.enter_nesting()?;
        self.advance(); // consume '('
        self.parens += 1;
        let result = self.parse_arguments();
        self.parens -= 1;
        self.depth -= 1;
        let (args, close) = result?;
        Ok(Expr {
            span: callee.span.to(close),
            kind: ExprKind::Call { callee, args },
        })
    }

    /// The arguments and the span of the closing parenthesis.
    fn parse_arguments(&mut self) -> ParseResult<(Vec<Expr>, Span)> {
        let mut args = Vec::new();
        while !self.at(TokenKind::RightParen) {
            args.push(self.parse_comparison()?);
            if !self.at(TokenKind::Comma) {
                break;
            }
            self.advance(); // consume ','
            if self.at(TokenKind::RightParen) {
                return Err(self.unexpected("expected expression"));
            }
        }
        let close = self.expect(TokenKind::RightParen)?.span;
        Ok((args, close))
    }

    /// ( <expr> )
    fn parse_parenthesized(&mut self) -> ParseResult<Expr> {
        self.enter_nesting()?;
        let open = self.advance().span; // consume '('
        self.parens += 1;
        let result = self.parse_comparison().and_then(|inner| {
            let close = self.expect(TokenKind::RightParen)?.span;
            Ok(Expr {
                kind: ExprKind::Paren(Box::new(inner)),
                span: open.to(close),
            })
        });
        self.parens -= 1;
        self.depth -= 1;
        result
    }

    // ================================================================
    // TYPE ANNOTATIONS
    // ================================================================

    fn parse_type(&mut self) -> ParseResult<TypeExpr> {
        if !self.at(TokenKind::Identifier) {
            return Err(self.unexpected("expected type"));
        }
        let token = self.advance();
        let kind = match token.value.as_str() {
            "i32" => TypeKind::I32,
            "i64" => TypeKind::I64,
            "f64" => TypeKind::F64,
            "bool" => TypeKind::Bool,
            "string" => TypeKind::String,
            "unit" => TypeKind::Unit,
            _ => TypeKind::Named(token.value),
        };
        Ok(TypeExpr {
            kind,
            span: token.span,
        })
    }
}

fn binary(left: Expr, op: BinaryOp, right: Expr) -> Expr {
    Expr {
        span: left.span.to(right.span),
        kind: ExprKind::Binary {
            left: Box::new(left),
            op,
            right: Box::new(right),
        },
    }
}

/// Words with no grammar yet, kept reserved for the agent design.
fn is_reserved_for_agents(kind: &TokenKind) -> bool {
    use TokenKind::*;
    matches!(kind, Agent | Behavior | On | Message | Spawn | Send)
}

fn is_reserved(kind: &TokenKind) -> bool {
    use TokenKind::*;
    is_reserved_for_agents(kind)
        || matches!(
            kind,
            Let | Const
                | Print
                | If
                | Else
                | True
                | False
                | Fn
                | Return
                | Mut
                | While
                | Break
                | Continue
        )
}

/// Tokens that could only be read as extending the expression before them.
fn starts_continuation(kind: &TokenKind) -> bool {
    use TokenKind::*;
    matches!(
        kind,
        Plus | Minus
            | Star
            | Slash
            | Percent
            | EqualsEquals
            | BangEquals
            | Less
            | Greater
            | LessEquals
            | GreaterEquals
            | Dot
            | Equals
    )
}

/// How the parser names a token kind it was expecting.
fn spelling(kind: &TokenKind) -> &'static str {
    match kind {
        TokenKind::Equals => "'='",
        TokenKind::LeftBrace => "'{'",
        TokenKind::RightBrace => "'}'",
        TokenKind::RightParen => "')'",
        TokenKind::LeftParen => "'('",
        TokenKind::Colon => "':'",
        _ => "a different token",
    }
}

/// Human-readable name of a token, for error messages.
fn describe(token: &Token) -> String {
    match token.kind {
        TokenKind::Eof => String::from("end of file"),
        TokenKind::String => String::from("a string literal"),
        TokenKind::Error => String::from("invalid input"),
        _ => format!("'{}'", token.value),
    }
}

#[cfg(test)]
mod tests {
    use crate::ast::*;
    use crate::parse_source;

    #[test]
    fn test_parse_let_statement() {
        let code = "let x = 10";
        let program = parse_source(code).expect("Failed to parse let statement");

        assert_eq!(program.statements.len(), 1);

        match &program.statements[0].kind {
            StmtKind::Let(binding) => {
                assert_eq!(binding.name.name, "x");
                assert_eq!(binding.value.kind, ExprKind::Int(10));
            }
            other => panic!("Expected a let statement, got {:?}", other),
        }
    }

    #[test]
    fn test_operator_precedence() {
        let code = "2 + 3 * 4";
        let program = parse_source(code).expect("Failed to parse binary expression");

        assert_eq!(program.statements.len(), 1);

        let StmtKind::Expr(expr) = &program.statements[0].kind else {
            panic!("Expected an expression statement");
        };
        let ExprKind::Binary { left, op, right } = &expr.kind else {
            panic!("Expected a binary expression, got {:?}", expr);
        };
        assert_eq!(op.kind, BinaryOpKind::Add);
        assert_eq!(left.kind, ExprKind::Int(2));

        let ExprKind::Binary { left, op, right } = &right.kind else {
            panic!("Expected multiplication on the right, got {:?}", right);
        };
        assert_eq!(op.kind, BinaryOpKind::Mul);
        assert_eq!(left.kind, ExprKind::Int(3));
        assert_eq!(right.kind, ExprKind::Int(4));
    }

    #[test]
    fn test_agent_syntax_is_reserved() {
        let code = "agent researcher {\n    tools = [web_search]\n}\n";
        let diagnostics = parse_source(code).expect_err("agent syntax was removed");

        assert_eq!(diagnostics.len(), 1);
        assert!(diagnostics[0].message.contains("'agent' is reserved"));
    }
}
