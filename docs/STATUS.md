# Language status

This describes what the code does today. Update it in the same change as any
behavior it covers.

## Implementation status

| Area | Status |
|---|---|
| Lexer | Implemented for the grammar below; recovers from errors |
| Parser | Implemented for the grammar below; recovers from errors |
| Syntax tree | Implemented; every node has a source span |
| Diagnostics | Lexical, syntax, name, type and runtime errors, with source lines |
| Name resolution and scopes | Implemented; see [semantics.md](semantics.md) |
| Type checking | Implemented for `i32`, `i64`, `bool`, `string`; no `f64` |
| Functions | Implemented, top level only, with recursion |
| Interpreter | Implemented; compiles to instructions for a stack machine |
| Assignment (`let mut`), `while`, `break`, `continue` | Implemented |
| `for`, compound assignment (`+=`) | Not implemented |
| Step budget | `rivet run --max-steps`; see [semantics.md](semantics.md#step-budget) |
| Agents, in-language budgets, capabilities | Not in the grammar; see [design/agents.md](design/agents.md) |
| `belief<T>`, provenance | Not implemented, no syntax |
| AI integration | Not implemented |

Names, types and execution are specified in [semantics.md](semantics.md).

## Lexical rules

- Source files must be UTF-8. A leading byte-order mark is skipped.
- `#` starts a comment that runs to the end of the line.
- Identifiers start with a letter or `_`, followed by letters, digits or `_`.
  Non-ASCII letters are allowed.
- Integers are ASCII digits, at most `9223372036854775807`. The type checker
  rejects a literal that does not fit its type.
- Strings use double quotes, may span lines, and support `\n`, `\t`, `\\` and `\"`.
- Keywords: `break`, `const`, `continue`, `else`, `false`, `fn`, `if`, `let`,
  `mut`, `print`, `return`, `true`, `while`.
- Reserved for later, with no syntax today: `agent`, `behavior`, `message`, `on`,
  `send`, `spawn`.

## Grammar

`{ x }` means zero or more, `[ x ]` means optional. `END` is described below.

```ebnf
program   = { statement END } ;
block     = "{" { statement END } "}" ;

statement = let | const | assign | print | if | while | "break" | "continue"
          | fn | return | expr ;
let       = "let" [ "mut" ] IDENT [ ":" type ] "=" expr ;
const     = "const" IDENT [ ":" type ] "=" expr ;
assign    = IDENT "=" expr ;
print     = "print" expr ;
while     = "while" expr block ;
if        = "if" expr block [ "else" block ] ;
fn        = "fn" IDENT "(" [ param { "," param } ] ")" [ "->" type ] block ;
param     = IDENT ":" type ;
return    = "return" [ expr ] ;
type      = IDENT ;

expr      = additive { ( "==" | "!=" | "<" | ">" | "<=" | ">=" ) additive } ;
additive  = term    { ( "+" | "-" ) term } ;
term      = unary   { ( "*" | "/" | "%" ) unary } ;
unary     = "-" unary | primary ;
primary   = INTEGER | STRING | "true" | "false"
          | IDENT [ "." IDENT ]
          | IDENT "(" [ expr { "," expr } ] ")"
          | "(" expr ")" ;
```

The type names `i32`, `i64`, `f64`, `bool`, `string` and `unit` are recognized.
Any other name is accepted and recorded as a named type.

## Newlines and statement ends

`END` is satisfied when the next token is on a new line, is `}`, or is the end of
the file. It consumes nothing. Semicolons are not supported.

A newline ends a statement **only where the statement could already end**:

1. **An incomplete statement continues.** If something is still required, such as
   an operand, a name, `=`, a type or a block, it may be on a later line.

   ```rivet
   let total =
       first +
       second
   ```

2. **Inside parentheses, newlines are ordinary whitespace.**

   ```rivet
   let total = (first
       + second)
   ```

3. **A complete expression does not continue.** A line beginning with an operator
   or `.` starts a new statement, which is currently an error:

   ```rivet
   let x = 1
   - 2          # error: expected expression, got '-'
   ```

4. **A line beginning with `(` is a new statement**, never a continuation:

   ```rivet
   print x
   (y)          # two statements
   ```

   For the same reason the `(` of a call must be on the same line as the name,
   even inside parentheses.

5. **`return` takes a value only from its own line.** `return` is already
   complete, so a following line is a separate statement.

6. **`else` may start a new line.** This is the only token that attaches to a
   complete construct from a following line; it cannot begin a statement.

Rule 3 also applies to the `=` of an assignment, and to conditions: `if x`, newline, `== 1 {` is an error.

## Syntax tree

Every node records the byte range of the source it came from, from its first
token to its last. This includes statements, blocks, expressions, operators,
names and type annotations. Parentheses are kept as their own node. The program
node covers the whole file.

## Diagnostics

```text
error[syntax]: expected end of statement, got '1'
 --> example.rivet:1:5
  |
1 | foo 1
  |     ^
```

- Categories: `lexical`, `syntax`, `limit`, `name`, `type` and `runtime`.
- Name and type errors are reported only once the file has no syntax errors.
- Lines and columns start at 1. A column counts Unicode characters, not bytes; a
  tab counts as one. Lines end at `\n`.
- Characters wider than one terminal cell, such as many CJK characters and emoji,
  can leave the caret visually misaligned. The reported column is still correct.
- Control and text-direction characters from the source are shown as `�`.

### Recovery

Several errors can be reported in one run, up to 100 per file. After a syntax
error the parser skips to the next line, passing over complete `{ ... }` groups,
so **further errors inside the skipped text are not reported**. A syntax error
caused only by an already reported lexical error is suppressed.

## Limits

- Blocks, parentheses, calls and unary `-` may nest at most 128 levels in total. Going
  over is reported as `error[limit]: maximum expression nesting exceeded`.
- One expression may contain at most 512 binary operators.
- Running programs have call depth and stack limits; see
  [semantics.md](semantics.md).
- The parser, checker and compiler are recursive. A debug build of the parser
  needs about 9 KB of stack per block level, so `rivet` runs on an 8 MiB thread.
  Release builds need far less. Code that calls these libraries on a small thread
  must give it a comparable stack.

## Unary minus

`-x` negates an operand. It binds tighter than `*` and `/`, so `-2 * 3` is
`(-2) * 3`, and it can repeat: `- -1`.

A newline before `-` does not continue a complete statement, exactly as for the
binary operators. A line beginning with `-` after a finished statement is an
error; write `(-x)` or join it to the line above. At the start of a block or
file, or after an operator that still needs an operand, `-` is ordinary:

```rivet
let x =
    -1
```

Writing the smallest `i64` as `-9223372036854775808` is not possible:
the literal is rejected as too large before the minus is applied.

## Known limitations

- No `!`, `&&`, `||`, floating-point literals, unit values or `else if`.
- `1 < 2 < 3` parses as `(1 < 2) < 3` and is then rejected by the type checker.
- `a.b.c` and `(a).b` are rejected.
