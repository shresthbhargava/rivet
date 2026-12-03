use crate::ast::*;
use rivet_lexer::{Span, Token, TokenKind};

/// Maximum nesting of blocks and parentheses combined. Each level recurses in
/// the parser, so this bounds stack use (including on a 1 MiB main thread).
pub const MAX_NESTING_DEPTH: usize = 128;

/// Maximum binary operators in one expression. `a + b + c ...` builds a
/// left-deep tree, and anything that walks or drops the AST recurses over it.
pub const MAX_OPERATORS_PER_EXPRESSION: usize = 512;

/// Errors produced during parsing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    pub message: String,
    pub span: Span,
}

/// The parser consumes a token stream and produces an AST.
///
/// CONCEPT: Recursive Descent Parsing
/// Each grammar rule becomes a function. parse_statement() handles statements,
/// parse_expression() handles expressions, etc. Functions call each other
/// recursively, which is why this technique is called "recursive descent."
///
/// This is how most real compilers work: GCC, Rust's rustc, V8, Python.
pub struct Parser {
    tokens: Vec<Token>,
    position: usize,
    /// Current block and parenthesis nesting.
    depth: usize,
    /// Binary operators seen so far in the current expression.
    operators: usize,
}

impl Parser {
    pub fn new(tokens: Vec<Token>) -> Self {
        Parser {
            tokens,
            position: 0,
            depth: 0,
            operators: 0,
        }
    }

    /// Look at the current token without consuming it.
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.position)
    }

    /// Look at the current token's kind without consuming it.
    fn peek_kind(&self) -> Option<&TokenKind> {
        self.peek().map(|t| &t.kind)
    }

    /// Consume and return the current token. The final `Eof` token is never
    /// consumed, so errors at the end of input keep a real source position.
    fn advance(&mut self) -> Option<&Token> {
        let token = self.tokens.get(self.position);
        if token.is_some_and(|t| t.kind != TokenKind::Eof) {
            self.position += 1;
        }
        token
    }

    /// Consume the next token and check that it's the expected kind.
    /// Returns the token on success, or a ParseError on failure.
    ///
    /// CONCEPT: The ? operator
    /// `?` unwraps Ok(value) and returns the value, or early-returns Err.
    /// So `self.expect(TokenKind::Let)?` either gives us the token
    /// or returns early from the current function with an error.
    fn expect(&mut self, kind: TokenKind) -> Result<&Token, ParseError> {
        let fallback = self.end_span();
        match self.advance() {
            Some(token) if token.kind == kind => Ok(token),
            Some(token) => Err(ParseError {
                message: format!("expected {:?}, got {}", kind, describe(token)),
                span: token.span.clone(),
            }),
            None => Err(ParseError {
                message: format!("expected {:?}, got end of file", kind),
                span: fallback,
            }),
        }
    }

    /// Position to report when the token list has run out. The lexer always
    /// ends with `Eof`, so this only matters for hand-built token lists.
    fn end_span(&self) -> Span {
        self.tokens.last().map_or(
            Span {
                start: 0,
                end: 0,
                line: 1,
                column: 1,
            },
            |t| t.span.clone(),
        )
    }

    /// Span of the current token, for errors about what comes next.
    fn current_span(&self) -> Span {
        self.peek()
            .map_or_else(|| self.end_span(), |t| t.span.clone())
    }

    /// A statement must be followed by a newline, `}` or end of file.
    fn expect_statement_end(&self) -> Result<(), ParseError> {
        match self.peek() {
            Some(t)
                if !t.newline_before
                    && !matches!(t.kind, TokenKind::Eof | TokenKind::RightBrace) =>
            {
                Err(ParseError {
                    message: format!("expected end of statement, got {}", describe(t)),
                    span: t.span.clone(),
                })
            }
            _ => Ok(()),
        }
    }

    /// Enter one level of nesting. Callers decrement `depth` on success; after
    /// an error the whole parse is abandoned, so no unwinding is needed.
    fn enter_nesting(&mut self) -> Result<(), ParseError> {
        if self.depth == MAX_NESTING_DEPTH {
            return Err(ParseError {
                message: format!("nesting is too deep (limit {})", MAX_NESTING_DEPTH),
                span: self.current_span(),
            });
        }
        self.depth += 1;
        Ok(())
    }

    // ================================================================
    // TOP-LEVEL
    // ================================================================

    /// Parse the entire program: a list of statements followed by EOF.
    pub fn parse(&mut self) -> Result<Program, ParseError> {
        let mut statements = Vec::new();

        while self.peek_kind() != Some(&TokenKind::Eof) {
            statements.push(self.parse_statement()?);
            self.expect_statement_end()?;
        }

        Ok(Program { statements })
    }

    // ================================================================
    // STATEMENTS
    // ================================================================

    /// Dispatch to the correct statement parser based on the current token.
    fn parse_statement(&mut self) -> Result<Stmt, ParseError> {
        match self.peek_kind() {
            Some(TokenKind::Let) => self.parse_let_stmt(),
            Some(TokenKind::Const) => self.parse_const_stmt(),
            Some(TokenKind::Print) => self.parse_print_stmt(),
            Some(TokenKind::Agent) => self.parse_agent_decl(),
            Some(TokenKind::Spawn) => self.parse_spawn_stmt(),
            Some(TokenKind::If) => self.parse_if_stmt(),
            // NEW: any expression can be a statement
            Some(_) => {
                let expr = self.parse_expression()?;
                Ok(Stmt::ExprStmt(expr))
            }
            None => Err(ParseError {
                message: String::from("unexpected end of input"),
                span: self.end_span(),
            }),
        }
    }

    /// { <statement>* }
    fn parse_block(&mut self) -> Result<Vec<Stmt>, ParseError> {
        self.enter_nesting()?;
        self.expect(TokenKind::LeftBrace)?;

        let mut body = Vec::new();
        while !matches!(
            self.peek_kind(),
            None | Some(TokenKind::Eof | TokenKind::RightBrace)
        ) {
            body.push(self.parse_statement()?);
            self.expect_statement_end()?;
        }

        self.expect(TokenKind::RightBrace)?;
        self.depth -= 1;
        Ok(body)
    }

    /// let x = <expr>
    /// let x: <type> = <expr>
    fn parse_let_stmt(&mut self) -> Result<Stmt, ParseError> {
        self.expect(TokenKind::Let)?;
        let name = self.expect(TokenKind::Identifier)?.value.clone();

        // CONCEPT: Option — the type annotation might not exist.
        // "let x = 10" has no annotation → None
        // "let x: i32 = 10" has one → Some(TypeAnnotation::I32)
        let type_annotation = if self.peek_kind() == Some(&TokenKind::Colon) {
            self.advance(); // consume ':'
            Some(self.parse_type_annotation()?)
        } else {
            None
        };

        self.expect(TokenKind::Equals)?;
        let value = self.parse_expression()?;

        Ok(Stmt::Let(LetStmt {
            name,
            type_annotation,
            value,
        }))
    }

    /// const MAX = <expr>
    fn parse_const_stmt(&mut self) -> Result<Stmt, ParseError> {
        self.expect(TokenKind::Const)?;
        let name = self.expect(TokenKind::Identifier)?.value.clone();

        let type_annotation = if self.peek_kind() == Some(&TokenKind::Colon) {
            self.advance();
            Some(self.parse_type_annotation()?)
        } else {
            None
        };

        self.expect(TokenKind::Equals)?;
        let value = self.parse_expression()?;

        Ok(Stmt::Const(LetStmt {
            name,
            type_annotation,
            value,
        }))
    }

    /// print <expr>
    fn parse_print_stmt(&mut self) -> Result<Stmt, ParseError> {
        self.expect(TokenKind::Print)?;
        let value = self.parse_expression()?;
        Ok(Stmt::Print(PrintStmt { value }))
    }

    /// spawn <identifier>
    fn parse_spawn_stmt(&mut self) -> Result<Stmt, ParseError> {
        self.expect(TokenKind::Spawn)?;
        let agent_name = self.expect(TokenKind::Identifier)?.value.clone();

        Ok(Stmt::Spawn(SpawnStmt { agent_name }))
    }

    /// agent <name> { <body> }
    fn parse_agent_decl(&mut self) -> Result<Stmt, ParseError> {
        self.expect(TokenKind::Agent)?;
        let name = self.expect(TokenKind::Identifier)?.value.clone();
        self.expect(TokenKind::LeftBrace)?;

        let mut tools = Vec::new();
        let mut budget = None;
        let mut capabilities = Vec::new();

        // Parse body fields until we see }
        let mut seen = Vec::new();
        while self.peek_kind() != Some(&TokenKind::RightBrace) {
            let (field_name, field_span) = self.parse_field_name("agent", &mut seen)?;
            self.expect(TokenKind::Equals)?;

            match field_name.as_str() {
                "tools" => {
                    self.expect(TokenKind::LeftBracket)?;
                    loop {
                        tools.push(self.expect(TokenKind::Identifier)?.value.clone());
                        if self.peek_kind() == Some(&TokenKind::Comma) {
                            self.advance();
                        } else {
                            break;
                        }
                    }
                    self.expect(TokenKind::RightBracket)?;
                }
                "budget" => {
                    budget = Some(self.parse_budget()?);
                }
                "capabilities" => {
                    self.expect(TokenKind::LeftBracket)?;
                    loop {
                        capabilities.push(self.expect(TokenKind::Identifier)?.value.clone());
                        if self.peek_kind() == Some(&TokenKind::Comma) {
                            self.advance();
                        } else {
                            break;
                        }
                    }
                    self.expect(TokenKind::RightBracket)?;
                }
                other => {
                    return Err(ParseError {
                        message: format!("unknown agent field '{}'", other),
                        span: field_span,
                    });
                }
            }
        }

        self.expect(TokenKind::RightBrace)?;

        Ok(Stmt::Agent(AgentDecl {
            name,
            tools,
            budget,
            capabilities,
        }))
    }

    /// Reads a field name inside `agent` or `budget`, rejecting repeats.
    fn parse_field_name(
        &mut self,
        owner: &str,
        seen: &mut Vec<String>,
    ) -> Result<(String, Span), ParseError> {
        let token = self.expect(TokenKind::Identifier)?;
        let (name, span) = (token.value.clone(), token.span.clone());
        if seen.contains(&name) {
            return Err(ParseError {
                message: format!("duplicate {} field '{}'", owner, name),
                span,
            });
        }
        seen.push(name.clone());
        Ok((name, span))
    }

    /// { time = 30s tool_calls = 10 }
    ///
    /// Fields are not comma-separated.
    fn parse_budget(&mut self) -> Result<Budget, ParseError> {
        self.expect(TokenKind::LeftBrace)?;

        let mut time_secs = None;
        let mut tool_calls = None;
        let mut seen = Vec::new();

        while self.peek_kind() != Some(&TokenKind::RightBrace) {
            let (field, field_span) = self.parse_field_name("budget", &mut seen)?;
            self.expect(TokenKind::Equals)?;

            match field.as_str() {
                "time" => time_secs = Some(self.parse_duration_secs()?),
                "tool_calls" => {
                    let num_token = self.expect(TokenKind::Integer)?;
                    tool_calls = Some(num_token.value.parse().map_err(|_| ParseError {
                        message: format!("invalid number '{}'", num_token.value),
                        span: num_token.span.clone(),
                    })?);
                }
                other => {
                    return Err(ParseError {
                        message: format!("unknown budget field '{}'", other),
                        span: field_span,
                    });
                }
            }
        }

        self.expect(TokenKind::RightBrace)?;
        Ok(Budget {
            time_secs,
            tool_calls,
        })
    }

    /// <integer> (s | m), converted to seconds.
    fn parse_duration_secs(&mut self) -> Result<u64, ParseError> {
        let num_token = self.expect(TokenKind::Integer)?;
        let num_span = num_token.span.clone();
        let num: u64 = num_token.value.parse().map_err(|_| ParseError {
            message: format!("invalid number '{}'", num_token.value),
            span: num_span.clone(),
        })?;

        // The unit is lexed as an identifier.
        let fallback = self.end_span();
        let unit = self.advance().ok_or(ParseError {
            message: String::from("expected duration unit (s or m)"),
            span: fallback,
        })?;

        let seconds_per_unit = match (&unit.kind, unit.value.as_str()) {
            (TokenKind::Identifier, "s") => 1,
            (TokenKind::Identifier, "m") => 60,
            _ => {
                return Err(ParseError {
                    message: format!("expected duration unit (s or m), got {}", describe(unit)),
                    span: unit.span.clone(),
                });
            }
        };

        num.checked_mul(seconds_per_unit).ok_or(ParseError {
            message: String::from("duration is too large"),
            span: num_span,
        })
    }

    /// if <condition> { <body> } (else { <body> })?
    fn parse_if_stmt(&mut self) -> Result<Stmt, ParseError> {
        self.expect(TokenKind::If)?;
        let condition = self.parse_expression()?;
        let then_body = self.parse_block()?;

        let else_body = if self.peek_kind() == Some(&TokenKind::Else) {
            self.advance();
            Some(self.parse_block()?)
        } else {
            None
        };

        Ok(Stmt::If(IfStmt {
            condition,
            then_body,
            else_body,
        }))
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
    fn parse_expression(&mut self) -> Result<Expr, ParseError> {
        self.operators = 0;
        self.parse_comparison()
    }

    /// Consume a binary operator, enforcing the per-expression limit.
    fn consume_operator(&mut self) -> Result<(), ParseError> {
        if self.operators == MAX_OPERATORS_PER_EXPRESSION {
            return Err(ParseError {
                message: format!(
                    "expression has too many operators (limit {})",
                    MAX_OPERATORS_PER_EXPRESSION
                ),
                span: self.current_span(),
            });
        }
        self.operators += 1;
        self.advance();
        Ok(())
    }

    fn parse_comparison(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.parse_addition()?;

        loop {
            let op = match self.peek_kind() {
                Some(TokenKind::EqualsEquals) => BinaryOp::Eq,
                Some(TokenKind::BangEquals) => BinaryOp::NotEq,
                Some(TokenKind::Less) => BinaryOp::Less,
                Some(TokenKind::Greater) => BinaryOp::Greater,
                Some(TokenKind::LessEquals) => BinaryOp::LessEq,
                Some(TokenKind::GreaterEquals) => BinaryOp::GreaterEq,
                _ => break,
            };
            self.consume_operator()?;
            let right = self.parse_addition()?;
            left = Expr::Binary {
                left: Box::new(left),
                op,
                right: Box::new(right),
            };
        }

        Ok(left)
    }

    fn parse_addition(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.parse_multiplication()?;

        loop {
            let op = match self.peek_kind() {
                Some(TokenKind::Plus) => BinaryOp::Add,
                Some(TokenKind::Minus) => BinaryOp::Sub,
                _ => break,
            };
            self.consume_operator()?;
            let right = self.parse_multiplication()?;
            left = Expr::Binary {
                left: Box::new(left),
                op,
                right: Box::new(right),
            };
        }

        Ok(left)
    }

    fn parse_multiplication(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.parse_primary()?;

        loop {
            let op = match self.peek_kind() {
                Some(TokenKind::Star) => BinaryOp::Mul,
                Some(TokenKind::Slash) => BinaryOp::Div,
                _ => break,
            };
            self.consume_operator()?;
            let right = self.parse_primary()?;
            left = Expr::Binary {
                left: Box::new(left),
                op,
                right: Box::new(right),
            };
        }

        Ok(left)
    }

    /// Primary expressions: literals, identifiers, member access, grouped expressions.
    fn parse_primary(&mut self) -> Result<Expr, ParseError> {
        let token = self.peek().ok_or_else(|| ParseError {
            message: String::from("unexpected end of input"),
            span: self.end_span(),
        })?;

        match &token.kind {
            TokenKind::Integer => {
                let value: i32 = token.value.parse().map_err(|_| ParseError {
                    message: format!("invalid integer '{}'", token.value),
                    span: token.span.clone(),
                })?;
                self.advance();
                Ok(Expr::IntLiteral(value))
            }
            TokenKind::String => {
                let value = token.value.clone();
                self.advance();
                Ok(Expr::StringLiteral(value))
            }
            TokenKind::True => {
                self.advance();
                Ok(Expr::BoolLiteral(true))
            }
            TokenKind::False => {
                self.advance();
                Ok(Expr::BoolLiteral(false))
            }
            TokenKind::Identifier => {
                let name = token.value.clone();
                self.advance();

                // Check for member access: expr.field
                if self.peek_kind() == Some(&TokenKind::Dot) {
                    self.advance(); // consume '.'
                    let field_token = self.expect(TokenKind::Identifier)?;
                    return Ok(Expr::MemberAccess {
                        object: Box::new(Expr::Identifier(name)),
                        field: field_token.value.clone(),
                    });
                }

                Ok(Expr::Identifier(name))
            }
            TokenKind::LeftParen => {
                self.enter_nesting()?;
                self.advance(); // consume '('
                let expr = self.parse_comparison()?;
                self.expect(TokenKind::RightParen)?;
                self.depth -= 1;
                Ok(expr)
            }
            _ => Err(ParseError {
                message: format!("expected expression, got {}", describe(token)),
                span: token.span.clone(),
            }),
        }
    }

    // ================================================================
    // TYPE ANNOTATIONS
    // ================================================================

    fn parse_type_annotation(&mut self) -> Result<TypeAnnotation, ParseError> {
        let fallback = self.end_span();
        let token = self.advance().ok_or(ParseError {
            message: String::from("expected type, got end of file"),
            span: fallback,
        })?;

        if token.kind != TokenKind::Identifier {
            return Err(ParseError {
                message: format!("expected type, got {}", describe(token)),
                span: token.span.clone(),
            });
        }

        let ty = match token.value.as_str() {
            "i32" => TypeAnnotation::I32,
            "f64" => TypeAnnotation::F64,
            "string" => TypeAnnotation::Str,
            "bool" => TypeAnnotation::Bool,
            name => TypeAnnotation::Named(name.to_string()),
        };

        Ok(ty)
    }
}
/// Human-readable name of a token, for error messages.
fn describe(token: &Token) -> String {
    match token.kind {
        TokenKind::Eof => String::from("end of file"),
        TokenKind::String => String::from("a string literal"),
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

        match &program.statements[0] {
            Stmt::Let(stmt) => {
                assert_eq!(stmt.name, "x");
                match &stmt.value {
                    Expr::IntLiteral(val) => assert_eq!(*val, 10),
                    other => panic!("Expected IntLiteral(10), got {:?}", other),
                }
            }
            other => panic!("Expected Stmt::Let, got {:?}", other),
        }
    }

    #[test]
    fn test_operator_precedence() {
        let code = "2 + 3 * 4";
        let program = parse_source(code).expect("Failed to parse binary expression");

        assert_eq!(program.statements.len(), 1);

        let expr = match &program.statements[0] {
            Stmt::ExprStmt(expr) => expr,
            other => panic!("Expected Stmt::ExprStmt, got {:?}", other),
        };

        match expr {
            Expr::Binary { left, op, right } => {
                assert_eq!(op, &BinaryOp::Add);

                match left.as_ref() {
                    Expr::IntLiteral(val) => assert_eq!(*val, 2),
                    other => panic!("Expected IntLiteral(2), got {:?}", other),
                }

                match right.as_ref() {
                    Expr::Binary {
                        left: r_left,
                        op: r_op,
                        right: r_right,
                    } => {
                        assert_eq!(r_op, &BinaryOp::Mul);
                        match r_left.as_ref() {
                            Expr::IntLiteral(val) => assert_eq!(*val, 3),
                            other => panic!("Expected IntLiteral(3), got {:?}", other),
                        }
                        match r_right.as_ref() {
                            Expr::IntLiteral(val) => assert_eq!(*val, 4),
                            other => panic!("Expected IntLiteral(4), got {:?}", other),
                        }
                    }
                    other => panic!("Expected multiplication on right, got {:?}", other),
                }
            }
            other => panic!("Expected Expr::Binary, got {:?}", other),
        }
    }

    #[test]
    fn test_parse_agent_declaration() {
        let code = r#"
agent researcher {
    tools = [web_search]
    budget = { time = 30s }
}
"#;
        let program = parse_source(code).expect("Failed to parse agent declaration");

        assert_eq!(program.statements.len(), 1);

        match &program.statements[0] {
            Stmt::Agent(agent) => {
                assert_eq!(agent.name, "researcher");
                assert_eq!(agent.tools, vec!["web_search"]);

                let budget = agent.budget.as_ref().expect("Expected budget block");
                assert_eq!(budget.time_secs, Some(30));
            }
            other => panic!("Expected Stmt::Agent, got {:?}", other),
        }
    }
}
