# Type system (design record, not implemented)

**Status:** no type checking exists. The parser records annotations only.

## Decided

- Static typing.
- Local type inference for variables, with optional explicit annotations.
- Initial types: `i32`, `i64`, `f64`, `bool`, `string`, `unit`.
- Type-checking rules are written down before execution is implemented.

## To decide before type checking

- The type of an unannotated integer literal, and how a literal adapts to an
  annotation (`let x: i64 = 1`).
- Whether any implicit numeric conversion exists.
- Unary minus, including how the smallest `i32` and `i64` values are written.
- Syntax for `f64` literals and for the `unit` value.
- Which types each operator accepts; whether `+` joins strings.
- Whether comparisons may chain.
- Overflow and division by zero.
- Shadowing and block scope.
- How `const` differs from `let`, given that assignment does not exist yet.
- What member access (`a.b`) means without structured types.
