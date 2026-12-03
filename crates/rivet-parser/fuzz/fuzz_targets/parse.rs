//! Any input must either parse or produce diagnostics that point inside the
//! source and render without panicking. The parser must never crash.
#![no_main]

use libfuzzer_sys::fuzz_target;
use rivet_parser::{parse_source, SourceFile};

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    match parse_source(text) {
        Ok(program) => assert!(program.span.end <= text.len()),
        Err(diagnostics) => {
            let file = SourceFile::new("fuzz", text);
            for d in diagnostics {
                assert!(d.span.start <= d.span.end && d.span.end <= text.len());
                assert!(text.is_char_boundary(d.span.start));
                assert!(text.is_char_boundary(d.span.end));
                let _ = d.render(&file);
            }
        }
    }
});
