# Semantics

What a Rivet program means. `rivet check` enforces the static rules;
`rivet run` follows the execution rules. The grammar is in
[STATUS.md](STATUS.md).

## Names and scope

- A name must be declared with `let` or `const` before it is used.
- Each `{ ... }` block opens a new scope. A name declared in a block is not
  visible after it.
- Declaring a name twice in the same scope is an error. An inner block may
  declare a name again, hiding the outer one until the block ends.
- A binding is not visible in its own initializer, so in an inner block
  `let x = x + 1` reads the outer `x`.
- `let` and `const` bindings cannot be changed. The two behave the same.

## Assignment

```rivet
let mut total = 0
total = total + 1
```

- Only a variable declared with `let mut` can be assigned to. Parameters cannot.
- The new value must have the variable's type, which never changes. It guides
  integer literals, as an annotation does.
- Assignment is a statement, not an expression. The `=` must be on the same line
  as the name.
- A function still cannot see, and so cannot change, outside variables.

## Loops

```rivet
let mut n = 0
while n < 10 {
    n = n + 1
    if n == 3 {
        continue
    }
    if n == 6 {
        break
    }
    print n
}
```

- `while` requires a `bool` condition, which is evaluated before every pass.
- The body is a new scope on every pass.
- `break` leaves the nearest enclosing loop; `continue` goes to its next
  condition check. Both are errors outside a loop.
- For the "every path returns" rule below, a loop never counts as returning,
  even `while true`.

## Functions

```rivet
fn factorial(n: i32) -> i32 {
    if n <= 1 {
        return 1
    }
    return n * factorial(n - 1)
}

print factorial(5)
```

- Functions are declared at the top level only. They can be called anywhere in
  the file, including before their declaration, so they may call each other.
- Every parameter needs a type. Without `-> type` a function returns `unit`.
- A function body sees its parameters, its own variables and all functions. It
  **cannot** use variables declared outside it.
- A variable or parameter cannot have the name of a function, and two functions
  cannot share a name.
- Functions are not values: a function name can only be called.
- A call needs exactly as many arguments as there are parameters, with matching
  types. Parameter types guide integer literals, as annotations do.
- A function that returns a value must reach a `return` on every path. The check
  looks only at structure: `if` needs an `else` with both branches returning,
  whatever the condition is.
- `return` is allowed only inside a function. A `return` at the end of a line
  returns nothing; the next line is a separate statement.
- The `(` of a call must be on the same line as the function name.

## Types

| Type | Values |
|---|---|
| `i32` | -2147483648 to 2147483647 |
| `i64` | -9223372036854775808 to 9223372036854775807 |
| `bool` | `true`, `false` |
| `string` | UTF-8 text |
| `unit` | the result of a function that returns nothing |

`f64` and other type names are errors. A `unit` result cannot be stored,
printed, compared or passed: `unit` is only written as a return type.

A binding without an annotation takes the type of its initializer. There are no
implicit conversions.

### Integer literals

A literal takes the integer type its context requires: the annotation, or the
other operand of an arithmetic or comparison operator. With no such context it
is `i32`. A literal that does not fit its type is an error.

```rivet
let a: i64 = 5000000000
let b = a + 1            # 1 is i64, and so is b
let c = -2147483648      # smallest i32
```

The smallest `i64` cannot be written as a literal.

## Operators

| Operator | Operands | Result |
|---|---|---|
| `-x` | `i32` or `i64` | same type |
| `+ - * / %` | two of the same integer type | that type |
| `< > <= >=` | two of the same integer type | `bool` |
| `== !=` | two of the same type: integer, `bool` or `string` | `bool` |

Strings cannot be joined. Comparisons do not chain: `1 < 2 < 3` is a type error.
Member access (`a.b`) is an error, because no value has fields.

## Statements

- `if` requires a `bool` condition.
- `print` writes one value and a newline: integers in decimal, booleans as
  `true` or `false`, strings as their raw text.
- An expression statement is evaluated and its value discarded.

## Execution

- Statements run in order. Operands and arguments are evaluated left to right.
- A program runs only if it passes every static check.
- Arithmetic that leaves the range of its type, division by zero and remainder
  by zero stop the program with `error[runtime]`. Output already printed remains. This is the
  same in debug and release builds.
- Division truncates toward zero. `%` gives the matching remainder, which has
  the sign of the left operand: `-7 % 2` is `-1`.
- The smallest value of a type `% -1` is an overflow, as for `/`, although the
  remainder itself would be zero.
- A program has no access to files, the network, the clock or randomness, so the
  same program always produces the same result.
- At most 10000 calls may be active at once, and their variables and pending
  operands may total at most 1048576 values. Going over stops the program with
  `error[runtime]`. Both limits are the same in every build.
- Loops and recursion can run forever, unless the run has a step budget.

## Step budget

Whoever runs a program may limit it: `rivet run --max-steps 1000 file.rivet`.
There is no limit by default.

- Each function call costs one step.
- Each pass through a loop body costs one step. The last condition check, which
  ends the loop, costs nothing.
- Everything else is free. Between two steps a program can only run straight
  through code, so a budget always bounds how long it runs.
- A step is charged just before the call or the pass. If none is left, the
  program stops with `error[runtime]: step budget exhausted`. Earlier output
  remains.

The count depends only on the program, not on the build or on how Rivet runs it.
A budget bounds work, not time: one step can contain a lot of code or print a
long string.
