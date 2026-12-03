# Agents (design record, not implemented)

**Status:** removed from the grammar. Nothing described here works today.

## Why it was removed

`agent`, `spawn` and budgets could be parsed but had no meaning. Nothing was
enforced, so the syntax suggested guarantees that did not exist. Their design
depends on features Rivet does not have yet.

## What must exist first

1. Functions and a defined call model.
2. A capability model: how authority is held and passed.
3. Execution semantics, including how external effects are performed.

## The earlier syntax

Kept as a record of intent, not as a commitment. The implementation is in git
history at commit `26e9e1d`.

```rivet
agent researcher {
    tools = [web_search]
    budget = { time = 30s tool_calls = 10 }
    capabilities = [network]
}

spawn researcher
```

The words `agent`, `behavior`, `message`, `on`, `send` and `spawn` stay reserved,
so that adding agents later does not break programs.

## Intended concerns

- Which tools an agent may call.
- Limits on its execution, and what happens when one is reached.
- Which authority it holds.
- Tracing what it did.
- Message handling (`behavior`, `on`, `message`, `send`), which was never designed.

## Open questions

- Is an agent a language construct, or can functions, capability values and a
  budget scope express it?
- Are capabilities values that code must receive, or names listed on a
  declaration? A list of names restricts nothing unless every effect checks it.
- Should budgets count deterministic units (steps, calls) rather than wall-clock
  time? Time limits make the same program behave differently on different runs.
  `rivet run --max-steps` already counts calls and loop passes.

## Rules worth keeping

The removed parser rejected repeated fields and detected overflow when converting
durations. Any future configuration syntax should do the same.
