# Changelog

Rivet has made no release. Versions below 1.0 carry no compatibility promise.

## [Unreleased]

### Added (remainder)

- The `%` operator, with the precedence of `*` and `/`.

### Added (budgets)

- `rivet run --max-steps <N>` limits function calls plus loop passes. No limit by
  default.
- `rivet_interp::run_with_budget` in the library.

### Added (loops)

- `let mut`, assignment, `while`, `break` and `continue`.

### Changed (loops; may reject older input)

- `mut`, `while`, `break` and `continue` are keywords and can no longer be names.
- Programs can now run forever; there is no time limit yet.

### Added (functions)

- `fn` declarations with typed parameters and optional return type, `return`,
  calls and recursion.
- Call depth limit of 10000 and stack limit of 1048576 values.

### Changed (functions; may reject or reinterpret older input)

- `fn` and `return` are keywords and can no longer be names.
- `name(...)` on one line is a call. It used to be a syntax error.
- `unit` is only accepted as a return type.
- The interpreter now compiles to instructions and runs them on its own stack.
  `rivet_sema::ir::Program` holds functions and a top-level body.

### Added (execution)

- `rivet run <file>` executes programs.
- Name resolution, block scoping and static type checking, specified in
  `docs/semantics.md`.
- `name`, `type` and `runtime` diagnostic categories.
- Dual license: MIT or Apache-2.0.

### Changed (execution; may reject input that used to be accepted)

- `rivet check` now reports name and type errors, not only syntax errors, and
  prints `OK` instead of `syntax OK`.
- Rejected: unknown or redeclared names, type mismatches, `f64` and unknown type
  names, member access, chained comparisons, and literals that do not fit their
  type.

### Added

- `rivet check <file>` reads, tokenizes and parses a file, and exits non-zero on
  any error.
- Source spans on every syntax tree node.
- Structured diagnostics with category, location, source line and optional help,
  shared by the lexer and parser.
- Error recovery: up to 100 errors are reported per file.
- `i64` and `unit` type names.
- End-to-end, parser and source-position tests.
- README, contributing guide, language status and design documents, CI workflow.

### Changed (may reject input that used to be accepted)

- A statement must be followed by a newline, `}` or end of file. Previously
  `foo(1)` silently parsed as two statements.
- A complete expression no longer continues onto a line that starts with an
  operator or `.`, except inside parentheses.
- A type annotation must be an identifier.
- Nesting is limited to 128 levels and expressions to 512 binary operators.
- Integer literals may be as large as `i64::MAX` (was `i32::MAX`).
- The binary is named `rivet` (was `rivet-cli`).
- `rivet run` no longer reports success without executing anything.

### Added (unary)

- Unary minus, `-x`. It binds tighter than `*` and `/`.
- `error[limit]`, a new diagnostic category for input beyond a fixed limit.
- `rivet` runs the front end on an 8 MiB thread, because debug builds need more
  stack than the 1 MiB main-thread default for deep nesting.

### Removed

- `agent`, `spawn`, agent fields and budget syntax. The words stay reserved. See
  `docs/design/agents.md`.

### Changed (Rust API)

- `Span` is a byte range only; use `SourceFile` for lines and columns.
- `Lexer::tokenize` and `Parser::parse` return their output together with all
  diagnostics. `LexError` and `ParseError` are replaced by `Diagnostic`.
- Syntax tree types are restructured into `kind` and `span`.

### Fixed

- `rivet check` reported success without reading the file.
- Huge or deeply nested input could overflow the stack.
- Errors at the end of input reported line 1, column 1.
- Token positions were character indexes although documented as byte offsets.
- A backslash before a newline in a string reported column 0.
- A leading UTF-8 byte-order mark was a lex error.
- `rivet version` printed 1.0.0 instead of the package version.
