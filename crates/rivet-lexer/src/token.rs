/// Token types produced by the Rivet lexer.
///
/// Each variant represents a category of token.
/// The actual text is stored separately in the Token struct.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenKind {
    // Keywords — reserved words with special meaning
    Agent,
    Behavior,
    On,
    Message,
    Spawn,
    Send,
    Let,
    Const,
    Print,
    If,
    Else,
    True,
    False,

    // Literals
    Identifier,
    Integer,
    String,

    // Operators
    Plus,
    Minus,
    Star,
    Slash,
    Equals,
    EqualsEquals,
    BangEquals,
    Less,
    Greater,
    LessEquals,
    GreaterEquals,
    Dot,

    // Delimiters
    LeftParen,
    RightParen,
    LeftBrace,
    RightBrace,
    LeftBracket,
    RightBracket,
    Comma,
    Colon,
    Semicolon,
    Hash, // for comments, though comments are skipped

    // Special
    Eof,
}

/// A span represents a range of characters in the source code.
/// Used for error reporting — "error at line 3, column 12".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    pub start: usize,  // byte offset of first character
    pub end: usize,    // byte offset one past last character
    pub line: usize,   // line number (1-indexed)
    pub column: usize, // column number (1-indexed)
}

/// A token is a categorized piece of source code.
/// It knows WHAT it is (kind), WHAT it says (value), and WHERE it came from (span).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub value: String,
    pub span: Span,
    /// True if at least one newline separates this token from the previous one.
    /// The parser uses it to find where statements end.
    pub newline_before: bool,
}

impl Token {
    pub fn new(kind: TokenKind, value: String, span: Span) -> Self {
        Token {
            kind,
            value,
            span,
            newline_before: false,
        }
    }

    pub fn eof(line: usize, column: usize) -> Self {
        Token {
            kind: TokenKind::Eof,
            value: String::new(),
            span: Span {
                start: 0,
                end: 0,
                line,
                column,
            },
            newline_before: false,
        }
    }
}
