# Contributing to Rivet

## Before you open a change

All of these must pass; CI runs the same commands on Linux and Windows.

```sh
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

## Principles

- Correctness before features.
- Define the semantics before implementing them.
- The core language must never require an AI model or network access.
- Add a dependency only when the need is clear, and say why in the change.
- Documentation describes what the code does, not what is planned.

## Expectations for changes

- Keep each change small and focused.
- Every bug fix comes with a test that fails without it.
- A change to accepted syntax or behavior updates `docs/STATUS.md`,
  `docs/semantics.md` and `CHANGELOG.md` in the same change.
- Lexer, parser, checker, compiler and machine must return errors, never panic,
  whatever the input. Any new recursion needs a depth bound.
- Report source errors as a `Diagnostic` with the span of the offending text,
  not as a string.
- Every syntax tree node has a span. A new node type needs a case in
  `crates/rivet-parser/tests/spans.rs`.

## Where tests go

| Kind | Location |
|---|---|
| Unit tests | Next to the code, in `mod tests` |
| Public API and regression tests | `crates/<crate>/tests/` |
| End-to-end CLI tests | `crates/rivet-cli/tests/cli.rs` |

Tests placed in a top-level `tests/` directory are never compiled, because the
workspace root is not a package.

## Licensing

Rivet is licensed under MIT OR Apache-2.0. Unless you state otherwise, any
contribution you intentionally submit for inclusion is dual licensed the same
way, without additional terms or conditions.
