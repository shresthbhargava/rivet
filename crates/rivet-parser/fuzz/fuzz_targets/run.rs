//! Whatever parses must check or be rejected, and whatever checks must run or
//! stop with a runtime error. Nothing may panic, including the interpreter's
//! "malformed program" path.
#![no_main]

use libfuzzer_sys::fuzz_target;
use rivet_parser::parse_source;

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    let Ok(tree) = parse_source(text) else {
        return;
    };
    let Ok(program) = rivet_sema::check(&tree) else {
        return;
    };
    // Recursion can run practically forever, so bound the work.
    let result = rivet_interp::run_bounded(&program, &mut std::io::sink(), 100_000);
    if let Err(error) = result {
        assert!(!error.message.starts_with("internal error"), "{error:?}");
    }
});
