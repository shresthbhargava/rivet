# Language status

This describes what the code does today. Update it in the same change as any
behavior it covers.

## Implementation status

| Area | Status |
|---|---|
| Lexer | Implemented for the grammar below |
| Parser | Implemented for the grammar below; stops at the first error |
| Syntax tree | Implemented, but nodes carry no source positions |
| Name resolution and scopes | Not implemented |
| Type checking | Not implemented; annotations are recorded and ignored |
| Interpreter and runtime | Not implemented |
| Functions, loops, assignment | Not implemented |
| Capabilities | Not implemented. `capabilities = [...]` is parsed and **enforces nothing** |
| Budgets | Not implemented. `budget = {...}` is parsed and **limits nothing** |
| Agents | Syntax only; `spawn` does not check that the agent exists |
| `belief<T>`, provenance | Not implemented, no syntax |
| AI integration | Not implemented |

## Lexical rules

- Source files must be UTF-8. A leading byte-order mark is skipped.
- `#` starts a comment that runs to the end of the line.
- Identifiers start with a letter or `_`, followed by letters, digits or `_`.
  Non-ASCII letters are allowed.
- Integers are ASCII digits. As an expression, the largest is `2147483647`.
- Strings use double quotes, may span lines, and support `\n`, `\t`, `\\` and `\"`.
- Reserved words: `agent`, `behavior`, `const`, `else`, `false`, `if`, `let`,
  `message`, `on`, `print`, `send`, `spawn`, `true`. Of these, `behavior`,
  `message`, `on` and `send` have no syntax yet.
- `;` is recognized as a token but no grammar rule accepts it.

Source spans are byte offsets. Lines and columns start at 1, and columns count
characters.

## Grammar

`{ x }` means zero or more, `[ x ]` means optional. `END` is described below.

```ebnf
program     = { statement END } ;
block       = "{" { statement END } "}" ;

statement   = let | const | print | spawn | if | agent | expr ;
let         = "let"   IDENT [ ":" IDENT ] "=" expr ;
const       = "const" IDENT [ ":" IDENT ] "=" expr ;
print       = "print" expr ;
spawn       = "spawn" IDENT ;
if          = "if" expr block [ "else" block ] ;

agent       = "agent" IDENT "{" { agent_field } "}" ;
agent_field = "tools" "=" list
            | "capabilities" "=" list
            | "budget" "=" budget ;
list        = "[" IDENT { "," IDENT } "]" ;
budget      = "{" { "time" "=" INTEGER ( "s" | "m" )
                  | "tool_calls" "=" INTEGER } "}" ;

expr        = additive { ( "==" | "!=" | "<" | ">" | "<=" | ">=" ) additive } ;
additive    = term    { ( "+" | "-" ) term } ;
term        = primary { ( "*" | "/" ) primary } ;
primary     = INTEGER | STRING | "true" | "false"
            | IDENT [ "." IDENT ]
            | "(" expr ")" ;
```

### Statement ends

`END` is satisfied when the next token is on a new line, is `}`, or is the end of
the file. It consumes nothing. Newlines are otherwise ordinary whitespace, so an
expression continues onto the next line if that line can extend it:

```rivet
let x = 1
- 2          # parses as: let x = 1 - 2
```

### Further rules

- A field may appear only once in an `agent` or `budget`.
- `time` is converted to seconds and must fit in an unsigned 64-bit integer.
  `tool_calls` must fit in an unsigned 32-bit integer.
- Blocks and parentheses may nest at most 128 levels in total.
- One expression may contain at most 512 binary operators.

## Known limitations

- No unary operators, so negative numbers cannot be written.
- No `!`, `&&`, `||`, floating-point literals or `else if`. `f64` is accepted as
  a type name although no `f64` value can be written.
- Comparisons chain: `1 < 2 < 3` parses as `(1 < 2) < 3`.
- `a.b.c` and `(a).b` are rejected.
- Lists cannot be empty and cannot have a trailing comma.
- Budget fields are not comma-separated.
- Repeated names inside one list (`tools = [x, x]`) are accepted.
- Only the first error is reported, without a source snippet.
