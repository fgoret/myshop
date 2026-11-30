---
name: implement-spec-one-by-one
description: "Implement the result of /to-spec and /to-tickets in code, one ticket at a time"
disable-model-invocation: true
---

You have been provided a spec. This spec should have tickets associated with it, describing how to implement the spec.

The issue tracker should have been provided to you. If not, tell the user to run `/setup-matt-pocock-skills`.

The goal is the entire spec implemented on a single **integration branch**, with every ticket resolved the way the issue tracker closes work.

The tickets are not a list of steps. They are a **task graph** with blocking relationships between them. This means there is always a **frontier** of tickets which are ready to be grabbed.

Communication to and from subagents should be sparse. Communicate primarily through **context pointers**: to the spec, tickets, research notes, and previous commits. Don't duplicate information already available via pointers.

**Implementer subagents** exist to keep each ticket's exploration, tool traffic, and debugging out of the orchestrator's context. Do not use concurrency **context isolation is the point**, and it still holds when the frontier is a single ticket. Route *every* ticket through its own subagent rather than building it inline in the orchestrator. The orchestrator's context should hold the ticket text, the context pointers, and each subagent's completion report — never the ticket's raw tool output. Wait for a ticket to be completed before starting the next one.

**Verify against the exact acceptance command.** Before marking a ticket done, run the command exactly as its `## Acceptance` names it (e.g. `cd node && npm test`), not a hand-assembled variant. The committed test entrypoint *is* the contract — if the fix only passes via ad-hoc CLI flags, fix the entrypoint (the `npm test` script, the Makefile target, etc.) so the documented command reproduces green.

## Steps

1. Read the spec and tickets to understand the task graph.

2. (optional) Use an **exploration subagent** to conduct any exploration required by the tickets - relevant codebase files or external documentation. Ensure the exploration subagent can save files - it should save its markdown notes in a directory outside the repo, accessible by all future subagents. This lets **implementer subagents** focus on implementation rather than exploration.

3. Create the integration branch. If the issue tracker closes work through PRs, or the user asks for one, open a draft PR after the first merge in step 5 (a branch with no commits ahead of main can't open one), marked as closing the spec and tickets.

4. Use an **implementer subagent** to implement each ticket — even when the frontier holds a single ticket (a serial chain still pays the context-isolation benefit). Launch implementers with `run_in_background: true` so a stalled run stays resumable via `send_message` instead of forcing a fresh re-dispatch. Each subagents get their own worktree on its own branch; run one subagent at a time and it may work directly on the integration branch in the main working directory (avoids per-worktree setup cost such as re-running `npm install` or native builds). Each implementer subagent:
   - if given a worktree, confirms it is based on the integration branch before starting, and resets onto it if not;
   - calls the Skill tool with `tdd` to build the ticket;
   - call the Skill tool with `code-review` on the integration branch, fix all issues raised by the code review;
   - runs the ticket to completion — committed, gate green, ticket resolved — before returning; decisions that follow documented conventions (the porting doc, `map.md` precedents such as forward stub extension) are made autonomously and reported, not held for sign-off mid-ticket;
   - if it worked in a worktree, merges the integration branch tip into its own branch before reporting done
   - reports in this shape: branch + final commit hashes; the exact acceptance commands it ran and their outcome; the decisions it made (stub reconciliations, conventions followed); and handoff notes for the next ticket — what the following ticket must know about this ticket's surface and seams.

**Interruption recovery.** If an implementer's notification arrives as `failed`/`terminated` rather than `completed`: check the roster (`list_agents`) first — a still-resumable task continues via `send_message`. Otherwise assess the tree (`git status`): the files the interrupted run left are neither trusted nor discarded; re-dispatch a fresh implementer with a continue-from-partial-state brief that lists each leftover file and asks for a keep / fix / rewrite call on each, reported back in its completion report.

5. Once an **implementer subagent** completes, integrate its work into the integration branch. If it worked in a separate worktree, merge with a **merger subagent**. If it worked directly on the integration branch, no merge is needed — verify its commit landed and its acceptance command passes.

6. If this changes the **frontier** of available tickets, kick off more **implementer subagents** to work on the new tickets, only one at a time.

7. If a draft PR exists, mark it ready for review. Otherwise, resolve each ticket the way the issue tracker closes work, and report the integration branch. End with one closeout question: fast-forward merge into the base branch and push to all remotes now, or hold for review?

8. Clean up all **implementer subagent** worktrees.
