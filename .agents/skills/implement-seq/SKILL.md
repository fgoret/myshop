---
name: implement-seq
description: "Implement a piece of work based on a spec or set of tickets"
disable-model-invocation: true
---

Implement the work described by the user in the spec or tickets. IMPORTANT: no concurrency at all; work in-session by default.

Show the full output of all tools calls, code created / modified.

Before starting, re-check the ticket's "settled design" against the current tree — prerequisite tickets may have already landed part of it; verify what remains rather than re-porting what's merged. For a large faithful-port ticket, work in-session; if delegating, run sub-agents foreground one file-group at a time (not concurrent, not one large background agent) so a single abort can't waste the whole delegation.

Use /tdd where possible, at pre-agreed seams.

Run typechecking regularly, single test files regularly, and the full test suite once at the end.

When you are finished, run the finishing gate exactly once, in this order: `cargo fmt --all`, then `cargo clippy --all-targets -- -D warnings`, then `cargo test --workspace`. Don't re-run any of them unless code changed since the last pass. Show the whole execution trace of the tools to the user.

Once done, use /code-review to review the work. IMPORTANT: instruct /code-review not to create sub-agents, no concurrency at all.

If the ticket is complete, resolve it (set `Status: done`, tick every `## Acceptance` box, add a dated `## Comments` entry, update `map.md`) — all four, per `docs/agents/issue-tracker.md`. The `pre-commit` hook enforces Status/Acceptance consistency.

Commit your work to the current branch.
