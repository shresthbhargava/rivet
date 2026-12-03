# Rivet

Rivet is an experimental programming language written in Rust.

> **Status: early prototype.** Rivet can check the *syntax* of a source file.
> It cannot run programs. There is no interpreter, runtime, type checker,
> capability system or AI integration.

See [docs/STATUS.md](docs/STATUS.md) for exactly what is and is not implemented.

## Goals

These describe the intended direction, **not current behavior**:

- Deterministic-first: ordinary programs need no model, API key or network.
- Explicit uncertainty and provenance (`belief<T>`).
- Capability-based control over external effects, with budgets and traceability.
- AI integration as an optional layer.

## Build and use

You need a recent stable Rust toolchain.

```sh
cargo build --workspace
cargo run -p rivet-cli -- check path/to/file.rivet
```

| Command | What it does |
|---|---|
| `rivet check <file>` | Reads, tokenizes and parses the file |
| `rivet run <file>` | Always fails: execution is not implemented |
| `rivet version` | Prints the version |

Exit codes: `0` success, `1` the command failed, `2` invalid command line.

`check` reports as many errors as it can find (up to 100), each with its location
and source line:

```text
error[syntax]: expected end of statement, got '('
 --> example.rivet:1:4
  |
1 | foo(1)
  |    ^

error: 1 error found
```

## Example

This program passes `rivet check`. Passing means only that it is well formed:
nothing here executes, and names and types are not checked.

```rivet
# Comments start with '#'.
let limit: i32 = 10
const greeting = "hello"

if limit > 5 {
    print greeting
} else {
    print limit * 2
}
```

## Layout

| Path | Contents |
|---|---|
| `crates/rivet-lexer` | Source positions, diagnostics, and source text to tokens |
| `crates/rivet-parser` | Tokens to syntax tree |
| `crates/rivet-cli` | The `rivet` binary |
| `docs/STATUS.md` | Implementation status, grammar and newline rules |
| `docs/design/` | Decisions and plans that are not implemented |

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). Changes are listed in
[CHANGELOG.md](CHANGELOG.md).

## License

No license has been chosen yet.
