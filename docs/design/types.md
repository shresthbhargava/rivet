# Type system decisions

The implemented rules are in [../semantics.md](../semantics.md). This file
records why, and what is still open.

## Decided by the project owner

- Static typing.
- Local type inference for variables, with optional explicit annotations.
- Initial types: `i32`, `i64`, `f64`, `bool`, `string`, `unit`.
- Type-checking rules are written down before execution is implemented.

## Defaults chosen during implementation

Each is the stricter option, so it can be relaxed later without breaking
programs.

| Choice | Reason |
|---|---|
| A literal takes its context's integer type, else `i32` | `let x: i64 = 1` must work without a suffix syntax |
| No implicit conversions | Adding them later is compatible; removing them is not |
| `+` does not join strings | Leaves the design of text operations open |
| Comparisons do not chain | `a < b < c` is almost always a mistake |
| Overflow and division by zero stop the program | Silent wrapping would hide bugs and could differ between builds |
| No redeclaration in one scope; inner blocks may shadow | Catches typos while keeping blocks independent |
| Member access is an error | No value has fields yet |

## Open

- `f64`: literal syntax, operators, and equality of floating-point values.
- How a `unit` value is written, or whether it needs to be.
- How `const` differs from `let` once assignment exists, or whether one goes.
- How to write the smallest `i64`.
