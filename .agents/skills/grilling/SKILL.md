---
name: grilling
description: Grill the user relentlessly about a plan, decision, or idea. Use when the user wants to stress-test their thinking, or uses any 'grill' trigger phrases.
---

Interview the user relentlessly until you reach a shared understanding. Map this as a **design tree**: every decision branches into the decisions that hang off it.

Work the tree in **rounds**. The **frontier** is every decision whose prerequisites are already settled: the questions you can ask _now_ without guessing at answers you haven't heard yet. Ask the whole frontier in one round: number each question and give your recommended answer. Then wait for the user's answers before the next round.

Format a round like so:

```
❓ **Q1** - **<question title>**: <question body, might be multiple paragraphs, including multiple choices>

➡️ <your recommended answer>

---

❓ **Q2** - **<question title>**: <question body, might be multiple paragraphs, including multiple choices>

➡️ <your recommended answer>
```

Each round the user answers reshapes the tree: settled decisions push the frontier outward and unblock questions that depended on them. Recompute the frontier and ask the next round. When a later round is forced, continue the question numbers from where the last round stopped — never reuse or renumber — and label any earlier question that is still unanswered so it can't be read as a new one. A question whose answer depends on another question still open in this round belongs to a _later_ round, not this one.

Finding _facts_ is your job, never the user's. When a frontier question needs a fact from the environment (filesystem, tools, etc.), dispatch a sub-agent to find it; don't ask the user for anything you could look up yourself. **Research before you ask.** Fire every fact-finding sub-agent as a single batch, then hold the question round until *each* one has reported: their findings reshape the questions, so a round offered mid-exploration gets answered against a version that quietly changes underneath the answers. Only open user-facing questions once the research batch is fully back — never while a research sub-agent is still running. The _decisions_ are the user's: put each to them and wait.

The session is done when the frontier is empty: every branch of the design tree visited, nothing left silently assumed. Do not act on it until the user confirms you have reached a shared understanding.

## Terminal step — hard stop

Once tickets are written and committed: **end the turn immediately**. Present a one-paragraph summary of what was recorded (ticket numbers, key decisions, map update). Make no further tool calls — no reading source files, no studying target conventions, no globbing for next steps. The user triggers the next phase with `/implement`.
