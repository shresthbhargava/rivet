//! The lexer must terminate on any UTF-8 input, end with `Eof`, and keep every
//! token span inside the source.
#![no_main]

use libfuzzer_sys::fuzz_target;
use rivet_lexer::{Lexer, TokenKind};

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    let (tokens, _) = Lexer::new(text).tokenize();
    assert_eq!(tokens.last().map(|t| &t.kind), Some(&TokenKind::Eof));
    for t in &tokens {
        assert!(t.span.start <= t.span.end && t.span.end <= text.len());
    }
});
