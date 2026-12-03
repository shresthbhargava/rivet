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
| Parameter types are required; no inference across functions | Signatures document themselves and errors stay local |
| `return` is explicit; no value from the last expression | Adding tail values later is compatible |
| Functions cannot read top-level variables | Everything a function depends on is visible in its signature, which capabilities will need |
| Functions only at top level, not values | Closures and function types are a separate design |
| `unit` cannot be stored, printed or compared | Nothing needs it yet |
| Variables are fixed unless declared `let mut` (confirmed by the owner) | Change is visible where it is declared |
| Parameters cannot be assigned | Same rule as `let` |
| Assignment is a statement | `if x = 1` cannot happen by accident |

## Open

- `f64`: literal syntax, operators, and equality of floating-point values.
- How a `unit` value is written, or whether it needs to be.
- `const` and `let` are now identical: give `const` a meaning, such as a value
  known before running, or remove it.
- How to write the smallest `i64`.
- Whether programs can set budgets of their own, inside the one the runner sets.
- Whether a runtime error should show the chain of calls that led to it.
