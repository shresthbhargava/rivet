# Changelog

Rivet has made no release. Versions below 1.0 carry no compatibility promise.

## [Unreleased]

### Added

- `rivet check <file>` reads, tokenizes and parses a file, and exits non-zero on
  any error.
- End-to-end, parser and source-position regression tests.
- README, contributing guide, language status document and CI workflow.

### Changed (may reject input that used to be accepted)

- A statement must be followed by a newline, `}` or end of file. Previously
  `foo(1)` silently parsed as two statements.
- A type annotation must be an identifier.
- A duration unit must be the identifier `s` or `m`; the string `"m"` is no
  longer accepted.
- A repeated `agent` or `budget` field is an error.
- Nesting is limited to 128 levels and expressions to 512 binary operators.
- The binary is named `rivet` (was `rivet-cli`).
- `rivet run` fails with "not implemented" instead of reporting success.
- Token spans are byte offsets, as documented (they were character indexes).
- `Token` has a new field, `newline_before`.

### Fixed

- `rivet check` reported success without reading the file.
- Huge durations panicked in debug builds and wrapped in release builds.
- Deeply nested input overflowed the stack.
- Errors at the end of input reported line 1, column 1.
- Unknown-field errors pointed at the value instead of the field name.
- A backslash before a newline in a string reported column 0.
- A leading UTF-8 byte-order mark was a lex error.
- `rivet version` printed 1.0.0 instead of the package version.
