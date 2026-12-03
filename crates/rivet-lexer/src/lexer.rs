use crate::token::{Span, Token, TokenKind};

/// Errors produced during lexical analysis.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LexError {
    pub message: String,
    pub line: usize,
    pub column: usize,
}

/// The lexer scans source code and produces a stream of tokens.
///
/// CONCEPT: The lexer maintains position state (where are we in the source?)
/// and advances character by character, classifying each piece of text
/// into a token.
pub struct Lexer {
    /// The source code as a vector of characters.
    /// CONCEPT: We use Vec<char> instead of &str because Vec allows
    /// easy indexing with [n]. String slicing in Rust is tricky because
    /// strings are UTF-8 — indexing by byte can panic if you land in
    /// the middle of a multi-byte character. Vec<char> avoids this.
    chars: Vec<char>,

    /// Current position in the chars vector (a character index).
    position: usize,

    /// Byte offset of `position` in the original source. Spans use this.
    offset: usize,

    /// Current line number (1-indexed, for error messages).
    line: usize,

    /// Current column number (1-indexed, counted in characters).
    column: usize,
}

impl Lexer {
    pub fn new(source: &str) -> Self {
        Lexer {
            chars: source.chars().collect(),
            position: 0,
            offset: 0,
            line: 1,
            column: 1,
        }
    }

    /// Skips a UTF-8 byte-order mark at the very start of the file. It counts
    /// toward byte offsets, so spans still index into the source, but not
    /// toward columns.
    fn skip_byte_order_mark(&mut self) {
        if self.position == 0 && self.peek() == Some(&'\u{feff}') {
            self.position += 1;
            self.offset += '\u{feff}'.len_utf8();
        }
    }

    /// Returns the current character without advancing.
    fn peek(&self) -> Option<&char> {
        self.chars.get(self.position)
    }

    /// Returns a character `n` positions ahead without advancing.
    #[allow(dead_code)]
    fn peek_ahead(&self, n: usize) -> Option<&char> {
        self.chars.get(self.position + n)
    }

    /// Takes the current character and advances position by 1.
    /// Updates line and column tracking.
    fn advance(&mut self) -> Option<char> {
        let ch = self.chars.get(self.position).copied();
        if let Some(c) = ch {
            self.position += 1;
            self.offset += c.len_utf8();
            if c == '\n' {
                self.line += 1;
                self.column = 1;
            } else {
                self.column += 1;
            }
        }
        ch
    }

    /// Creates a span for a token that starts at the current position.
    fn start_span(&self) -> Span {
        Span {
            start: self.offset,
            end: self.offset,
            line: self.line,
            column: self.column,
        }
    }

    /// Main entry point: scan all source and produce a token list.
    pub fn tokenize(&mut self) -> Result<Vec<Token>, LexError> {
        let mut tokens = Vec::new();
        self.skip_byte_order_mark();

        loop {
            // Skip whitespace and comments before each token
            let newline_before = self.skip_whitespace_and_comments();

            let start_span = self.start_span();

            let ch = match self.peek() {
                Some(&c) => c,
                None => {
                    // End of source — emit EOF
                    let mut eof = Token::eof(self.line, self.column);
                    eof.span.start = self.offset;
                    eof.span.end = self.offset;
                    eof.newline_before = newline_before;
                    tokens.push(eof);
                    break;
                }
            };

            let mut token = match ch {
                // Single-character delimiters
                '(' => self.single_char_token(TokenKind::LeftParen, &start_span),
                ')' => self.single_char_token(TokenKind::RightParen, &start_span),
                '{' => self.single_char_token(TokenKind::LeftBrace, &start_span),
                '}' => self.single_char_token(TokenKind::RightBrace, &start_span),
                '[' => self.single_char_token(TokenKind::LeftBracket, &start_span),
                ']' => self.single_char_token(TokenKind::RightBracket, &start_span),
                ',' => self.single_char_token(TokenKind::Comma, &start_span),
                ':' => self.single_char_token(TokenKind::Colon, &start_span),
                ';' => self.single_char_token(TokenKind::Semicolon, &start_span),
                '.' => self.single_char_token(TokenKind::Dot, &start_span),

                // Operators
                '+' => self.single_char_token(TokenKind::Plus, &start_span),
                '-' => self.single_char_token(TokenKind::Minus, &start_span),
                '*' => self.single_char_token(TokenKind::Star, &start_span),
                '/' => self.single_char_token(TokenKind::Slash, &start_span),

                // = or ==
                '=' => {
                    self.advance();
                    if self.peek() == Some(&'=') {
                        self.advance();
                        self.make_token(TokenKind::EqualsEquals, "==", &start_span)
                    } else {
                        self.make_token(TokenKind::Equals, "=", &start_span)
                    }
                }

                // ! or !=
                '!' => {
                    self.advance();
                    if self.peek() == Some(&'=') {
                        self.advance();
                        self.make_token(TokenKind::BangEquals, "!=", &start_span)
                    } else {
                        return Err(LexError {
                            message: String::from("unexpected character '!'"),
                            line: start_span.line,
                            column: start_span.column,
                        });
                    }
                }

                // < or <=
                '<' => {
                    self.advance();
                    if self.peek() == Some(&'=') {
                        self.advance();
                        self.make_token(TokenKind::LessEquals, "<=", &start_span)
                    } else {
                        self.make_token(TokenKind::Less, "<", &start_span)
                    }
                }

                // > or >=
                '>' => {
                    self.advance();
                    if self.peek() == Some(&'=') {
                        self.advance();
                        self.make_token(TokenKind::GreaterEquals, ">=", &start_span)
                    } else {
                        self.make_token(TokenKind::Greater, ">", &start_span)
                    }
                }

                // String literal
                '"' => self.read_string(&start_span)?,

                // Numbers
                '0'..='9' => self.read_number(&start_span),

                // Identifiers and keywords
                c if c.is_alphabetic() || c == '_' => self.read_identifier_or_keyword(&start_span),

                _ => {
                    return Err(LexError {
                        message: format!("unexpected character '{}'", ch),
                        line: start_span.line,
                        column: start_span.column,
                    });
                }
            };

            token.newline_before = newline_before;
            tokens.push(token);
        }

        Ok(tokens)
    }

    /// Reads a string literal: "hello world"
    fn read_string(&mut self, start_span: &Span) -> Result<Token, LexError> {
        self.advance(); // consume opening "

        let mut value = String::new();

        loop {
            match self.peek() {
                None => {
                    return Err(LexError {
                        message: String::from("unterminated string literal"),
                        line: start_span.line,
                        column: start_span.column,
                    });
                }
                Some(&'"') => {
                    self.advance(); // consume closing "
                    break;
                }
                Some(&'\\') => {
                    // Escape sequence — for v0.1 we only handle \n, \t, \\
                    self.advance(); // consume backslash
                                    // Position of the escaped character, taken before consuming
                                    // it: a newline there would reset the column.
                    let (line, column) = (self.line, self.column);
                    match self.advance() {
                        Some('n') => value.push('\n'),
                        Some('t') => value.push('\t'),
                        Some('\\') => value.push('\\'),
                        Some('"') => value.push('"'),
                        Some(c) => {
                            return Err(LexError {
                                message: format!(
                                    "unknown escape sequence '\\{}'",
                                    c.escape_debug()
                                ),
                                line,
                                column,
                            });
                        }
                        None => {
                            return Err(LexError {
                                message: String::from("unterminated escape sequence"),
                                line: self.line,
                                column: self.column,
                            });
                        }
                    }
                }
                Some(&c) => {
                    value.push(c);
                    self.advance();
                }
            }
        }

        let mut end_span = start_span.clone();
        end_span.end = self.offset;

        Ok(Token::new(TokenKind::String, value, end_span))
    }

    /// Reads a number: 42, 100, etc.
    fn read_number(&mut self, start_span: &Span) -> Token {
        let mut value = String::new();

        while let Some(&c) = self.peek() {
            if c.is_ascii_digit() {
                value.push(c);
                self.advance();
            } else {
                break;
            }
        }

        let mut end_span = start_span.clone();
        end_span.end = self.offset;

        Token::new(TokenKind::Integer, value, end_span)
    }

    /// Reads an identifier (like "researcher") or a keyword (like "agent").
    /// CONCEPT: We read the word first, THEN check if it's a keyword.
    /// This is simpler than checking character-by-character.
    fn read_identifier_or_keyword(&mut self, start_span: &Span) -> Token {
        let mut value = String::new();

        while let Some(&c) = self.peek() {
            if c.is_alphanumeric() || c == '_' {
                value.push(c);
                self.advance();
            } else {
                break;
            }
        }

        // Check if this identifier is actually a keyword
        let kind = match value.as_str() {
            "agent" => TokenKind::Agent,
            "behavior" => TokenKind::Behavior,
            "on" => TokenKind::On,
            "message" => TokenKind::Message,
            "spawn" => TokenKind::Spawn,
            "send" => TokenKind::Send,
            "let" => TokenKind::Let,
            "const" => TokenKind::Const,
            "print" => TokenKind::Print,
            "if" => TokenKind::If,
            "else" => TokenKind::Else,
            "true" => TokenKind::True,
            "false" => TokenKind::False,
            _ => TokenKind::Identifier,
        };

        let mut end_span = start_span.clone();
        end_span.end = self.offset;

        Token::new(kind, value, end_span)
    }

    /// Skips whitespace (# comments and spaces/tabs/newlines).
    /// Returns true if a newline was skipped.
    fn skip_whitespace_and_comments(&mut self) -> bool {
        let start_line = self.line;
        loop {
            match self.peek() {
                Some(&'#') => {
                    // Comment: skip everything until end of line
                    self.advance(); // consume #
                    while let Some(&c) = self.peek() {
                        if c == '\n' {
                            break;
                        }
                        self.advance();
                    }
                    // Don't consume the \n here — the next loop iteration
                    // will see it and handle line counting correctly
                }
                Some(&c) if c.is_whitespace() => {
                    self.advance();
                }
                _ => break,
            }
        }
        self.line != start_line
    }

    /// Helper: make a single-character token.
    fn single_char_token(&mut self, kind: TokenKind, start_span: &Span) -> Token {
        let ch = self.advance().unwrap();
        let mut span = start_span.clone();
        span.end = self.offset;
        Token::new(kind, ch.to_string(), span)
    }

    /// Helper: make a token with a known value.
    fn make_token(&self, kind: TokenKind, value: &str, start_span: &Span) -> Token {
        let mut span = start_span.clone();
        span.end = self.offset;
        Token::new(kind, value.to_string(), span)
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_tokenize_let_print_program() {
        let input = "let x = 10\nprint x";
        let mut lexer = Lexer::new(input);
        let tokens = lexer.tokenize().unwrap();

        let expected = vec![
            (TokenKind::Let, "let"),
            (TokenKind::Identifier, "x"),
            (TokenKind::Equals, "="),
            (TokenKind::Integer, "10"),
            (TokenKind::Print, "print"),
            (TokenKind::Identifier, "x"),
            (TokenKind::Eof, ""),
        ];

        assert_eq!(tokens.len(), expected.len());

        for (token, (expected_kind, expected_val)) in tokens.iter().zip(expected) {
            assert_eq!(token.kind, expected_kind);
            assert_eq!(token.value, expected_val);
        }
    }

    #[test]
    fn test_comments_are_skipped() {
        let input = "let x = 10 # this is a comment\nprint x";
        let mut lexer = Lexer::new(input);
        let tokens = lexer.tokenize().expect("Tokenization failed");

        // Comments should be completely ignored, producing the same token sequence
        assert_eq!(tokens.len(), 7);
        assert_eq!(tokens[0].kind, TokenKind::Let);
        assert_eq!(tokens[1].kind, TokenKind::Identifier);
        assert_eq!(tokens[1].value, "x");
        assert_eq!(tokens[2].kind, TokenKind::Equals);
        assert_eq!(tokens[3].kind, TokenKind::Integer);
        assert_eq!(tokens[3].value, "10");
        assert_eq!(tokens[4].kind, TokenKind::Print);
        assert_eq!(tokens[5].kind, TokenKind::Identifier);
        assert_eq!(tokens[5].value, "x");
        assert_eq!(tokens[6].kind, TokenKind::Eof);
    }

    #[test]
    fn test_agent_declaration() {
        let input = "agent researcher {";
        let mut lexer = Lexer::new(input);
        let tokens = lexer.tokenize().expect("Tokenization failed");

        assert_eq!(tokens.len(), 4);
        assert_eq!(tokens[0].kind, TokenKind::Agent);

        assert_eq!(tokens[1].kind, TokenKind::Identifier);
        assert_eq!(tokens[1].value, "researcher");

        assert_eq!(tokens[2].kind, TokenKind::LeftBrace);
        assert_eq!(tokens[3].kind, TokenKind::Eof);
    }

    #[test]
    fn test_error_on_unexpected_character() {
        let input = "let @ = 10";
        let mut lexer = Lexer::new(input);
        let result = lexer.tokenize();

        assert!(result.is_err());
        let err = result.unwrap_err();
        assert!(err.message.contains('@'));
    }
}
