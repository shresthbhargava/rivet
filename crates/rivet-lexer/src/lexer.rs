use crate::diagnostic::{Category, Diagnostic, MAX_DIAGNOSTICS};
use crate::source::Span;
use crate::token::{Token, TokenKind};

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

    /// Errors found so far. Lexing continues after each one.
    diagnostics: Vec<Diagnostic>,
}

impl Lexer {
    pub fn new(source: &str) -> Self {
        Lexer {
            chars: source.chars().collect(),
            position: 0,
            offset: 0,
            diagnostics: Vec::new(),
        }
    }

    /// Skips a UTF-8 byte-order mark at the very start of the file. It counts
    /// toward byte offsets, so spans still index into the source.
    fn skip_byte_order_mark(&mut self) {
        if self.position == 0 && self.peek() == Some(&'\u{feff}') {
            self.advance();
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
    fn advance(&mut self) -> Option<char> {
        let ch = self.chars.get(self.position).copied();
        if let Some(c) = ch {
            self.position += 1;
            self.offset += c.len_utf8();
        }
        ch
    }

    /// The span from `start` up to the current position.
    fn span_from(&self, start: usize) -> Span {
        Span::new(start, self.offset)
    }

    fn report(&mut self, span: Span, message: impl Into<String>) {
        if self.diagnostics.len() < MAX_DIAGNOSTICS {
            self.diagnostics
                .push(Diagnostic::new(Category::Lexical, span, message));
        }
    }

    /// Reports `message` and returns an `Error` token covering `start..here`.
    fn error_token(&mut self, start: usize, message: impl Into<String>) -> Token {
        let span = self.span_from(start);
        self.report(span, message);
        Token::new(TokenKind::Error, String::new(), span)
    }

    /// Main entry point: scan all source into tokens, ending with `Eof`.
    ///
    /// Invalid input never stops the scan. It produces a diagnostic and, where
    /// no sensible token exists, an `Error` token.
    pub fn tokenize(&mut self) -> (Vec<Token>, Vec<Diagnostic>) {
        let mut tokens = Vec::new();
        self.skip_byte_order_mark();

        loop {
            // Skip whitespace and comments before each token
            let newline_before = self.skip_whitespace_and_comments();

            let start = self.offset;

            let ch = match self.peek() {
                Some(&c) => c,
                None => {
                    // End of source — emit EOF
                    let mut eof = Token::eof(self.offset);
                    eof.newline_before = newline_before;
                    tokens.push(eof);
                    break;
                }
            };

            let mut token = match ch {
                // Single-character delimiters
                '(' => self.single_char_token(TokenKind::LeftParen),
                ')' => self.single_char_token(TokenKind::RightParen),
                '{' => self.single_char_token(TokenKind::LeftBrace),
                '}' => self.single_char_token(TokenKind::RightBrace),
                '[' => self.single_char_token(TokenKind::LeftBracket),
                ']' => self.single_char_token(TokenKind::RightBracket),
                ',' => self.single_char_token(TokenKind::Comma),
                ':' => self.single_char_token(TokenKind::Colon),
                ';' => self.single_char_token(TokenKind::Semicolon),
                '.' => self.single_char_token(TokenKind::Dot),

                // Operators
                '+' => self.single_char_token(TokenKind::Plus),
                '*' => self.single_char_token(TokenKind::Star),
                '/' => self.single_char_token(TokenKind::Slash),
                '%' => self.single_char_token(TokenKind::Percent),
                // - or ->
                '-' => {
                    self.advance();
                    if self.peek() == Some(&'>') {
                        self.advance();
                        self.make_token(TokenKind::Arrow, "->", start)
                    } else {
                        self.make_token(TokenKind::Minus, "-", start)
                    }
                }

                // = or ==
                '=' => {
                    self.advance();
                    if self.peek() == Some(&'=') {
                        self.advance();
                        self.make_token(TokenKind::EqualsEquals, "==", start)
                    } else {
                        self.make_token(TokenKind::Equals, "=", start)
                    }
                }

                // ! or !=
                '!' => {
                    self.advance();
                    if self.peek() == Some(&'=') {
                        self.advance();
                        self.make_token(TokenKind::BangEquals, "!=", start)
                    } else {
                        self.error_token(start, "unexpected character '!'")
                    }
                }

                // < or <=
                '<' => {
                    self.advance();
                    if self.peek() == Some(&'=') {
                        self.advance();
                        self.make_token(TokenKind::LessEquals, "<=", start)
                    } else {
                        self.make_token(TokenKind::Less, "<", start)
                    }
                }

                // > or >=
                '>' => {
                    self.advance();
                    if self.peek() == Some(&'=') {
                        self.advance();
                        self.make_token(TokenKind::GreaterEquals, ">=", start)
                    } else {
                        self.make_token(TokenKind::Greater, ">", start)
                    }
                }

                // String literal
                '"' => self.read_string(start),

                // Numbers
                '0'..='9' => self.read_number(start),

                // Identifiers and keywords
                c if c.is_alphabetic() || c == '_' => self.read_identifier_or_keyword(start),

                _ => {
                    self.advance();
                    let message = format!("unexpected character '{}'", ch.escape_debug());
                    self.error_token(start, message)
                }
            };

            token.newline_before = newline_before;
            tokens.push(token);
        }

        (tokens, std::mem::take(&mut self.diagnostics))
    }

    /// Reads a string literal: "hello world"
    fn read_string(&mut self, start: usize) -> Token {
        self.advance(); // consume opening "

        let mut value = String::new();

        loop {
            match self.peek() {
                None => {
                    let mut token = self.error_token(start, "unterminated string literal");
                    // Lets the parser recognize that the rest of the file is gone.
                    token.value = String::from("\"");
                    return token;
                }
                Some(&'"') => {
                    self.advance(); // consume closing "
                    break;
                }
                Some(&'\\') => {
                    // Escape sequence — for v0.1 we only handle \n, \t, \\
                    let escape_start = self.offset;
                    self.advance(); // consume backslash
                    match self.advance() {
                        Some('n') => value.push('\n'),
                        Some('t') => value.push('\t'),
                        Some('\\') => value.push('\\'),
                        Some('"') => value.push('"'),
                        // Report, then keep reading the same string.
                        Some(c) => self.report(
                            self.span_from(escape_start),
                            format!("unknown escape sequence '\\{}'", c.escape_debug()),
                        ),
                        // The next iteration reports the unterminated string.
                        None => {}
                    }
                }
                Some(&c) => {
                    value.push(c);
                    self.advance();
                }
            }
        }

        Token::new(TokenKind::String, value, self.span_from(start))
    }

    /// Reads a number: 42, 100, etc.
    fn read_number(&mut self, start: usize) -> Token {
        let mut value = String::new();

        while let Some(&c) = self.peek() {
            if c.is_ascii_digit() {
                value.push(c);
                self.advance();
            } else {
                break;
            }
        }

        Token::new(TokenKind::Integer, value, self.span_from(start))
    }

    /// Reads an identifier (like "researcher") or a keyword (like "agent").
    /// CONCEPT: We read the word first, THEN check if it's a keyword.
    /// This is simpler than checking character-by-character.
    fn read_identifier_or_keyword(&mut self, start: usize) -> Token {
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
            "fn" => TokenKind::Fn,
            "return" => TokenKind::Return,
            "mut" => TokenKind::Mut,
            "while" => TokenKind::While,
            "break" => TokenKind::Break,
            "continue" => TokenKind::Continue,
            _ => TokenKind::Identifier,
        };

        Token::new(kind, value, self.span_from(start))
    }

    /// Skips whitespace (# comments and spaces/tabs/newlines).
    /// Returns true if a newline was skipped.
    fn skip_whitespace_and_comments(&mut self) -> bool {
        let mut newline = false;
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
                    newline |= c == '\n';
                    self.advance();
                }
                _ => break,
            }
        }
        newline
    }

    /// Helper: make a single-character token.
    fn single_char_token(&mut self, kind: TokenKind) -> Token {
        let start = self.offset;
        let value = self.advance().map(String::from).unwrap_or_default();
        Token::new(kind, value, self.span_from(start))
    }

    /// Helper: make a token with a known value.
    fn make_token(&self, kind: TokenKind, value: &str, start: usize) -> Token {
        Token::new(kind, value.to_string(), self.span_from(start))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_tokenize_let_print_program() {
        let input = "let x = 10\nprint x";
        let mut lexer = Lexer::new(input);
        let (tokens, diagnostics) = lexer.tokenize();
        assert!(diagnostics.is_empty());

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
        let (tokens, diagnostics) = lexer.tokenize();
        assert!(diagnostics.is_empty());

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
        let (tokens, diagnostics) = lexer.tokenize();
        assert!(diagnostics.is_empty());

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
        let (_, diagnostics) = lexer.tokenize();

        assert_eq!(diagnostics.len(), 1);
        assert!(diagnostics[0].message.contains('@'));
    }
}
