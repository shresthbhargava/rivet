# Rivet

Rivet is an experimental programming language written in Rust.

> **Status: early prototype.** Rivet type-checks and runs small programs:
> functions, `while` loops, variables, integers, booleans, strings, `if` and
> `print`, and an optional step budget. There is no capability system or AI
> integration yet.

<p align="center">
  <img src="docs/images/demo.png" width="560"
       alt="A Rivet prime-number program, run normally and then stopped by a step budget">
</p>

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
cargo run -p rivet-cli -- run path/to/file.rivet
```

| Command | What it does |
|---|---|
| `rivet check <file>` | Checks syntax, names and types without executing |
| `rivet run <file>` | Checks the file, then executes it if there are no errors |
| `rivet run --max-steps <N> <file>` | Also stops after N function calls and loop passes |
| `rivet version` | Prints the version |

Exit codes: `0` success, `1` the command failed, `2` invalid command line.

`check` reports as many errors as it can find (up to 100), each with its location
and source line:

```text
error[syntax]: expected end of statement, got '1'
 --> example.rivet:1:5
  |
1 | foo 1
  |     ^

error: 1 error found
```

## Example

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

`rivet run` prints `hello`. The rules are in [docs/semantics.md](docs/semantics.md):
static types with local inference, no implicit conversions, and overflow or
division by zero stop the program.

Functions have typed parameters and may recurse. See
[examples/functions.rivet](examples/functions.rivet).

Variables are fixed unless declared with `let mut`. See
[examples/loops.rivet](examples/loops.rivet).

## How it works

<p align="center">
  <img src="docs/images/pipeline.png" width="480"
       alt="Source text passes through lexer, parser, type checker, compiler and virtual machine">
</p>

## Layout

| Path | Contents |
|---|---|
| `crates/rivet-lexer` | Source positions, diagnostics, and source text to tokens |
| `crates/rivet-parser` | Tokens to syntax tree |
| `crates/rivet-sema` | Name resolution and type checking |
| `crates/rivet-interp` | Compiles checked programs and runs them |
| `crates/rivet-cli` | The `rivet` binary |
| `docs/semantics.md` | What programs mean |
| `docs/STATUS.md` | Implementation status, grammar and newline rules |
| `docs/design/` | Decisions and plans that are not implemented |

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). Changes are listed in
[CHANGELOG.md](CHANGELOG.md).

## License

Licensed under either of [Apache License 2.0](LICENSE-APACHE) or
[MIT license](LICENSE-MIT), at your option.
