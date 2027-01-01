# Pilot: project memory vs. plain search

5 tasks, one run per arm, Claude Sonnet 5.6, read-only tools (Read, Grep, Glob).

| task | tokens without | tokens with | change | memory tool used |
| --- | --- | --- | --- | --- |
| click-make-context | 25,165 | 14,018 | -44% | yes |
| click-help-record | 20,612 | 21,597 | +5% | no |
| tl-commit-snapshot | 22,181 | 14,414 | -35% | yes |
| hono-merge-path | 27,355 | 30,418 | +11% | yes |
| tl-process-chain | 37,971 | 39,360 | +4% | no |
| **total** | **133,284** | **119,807** | **-10%** | |

Correct: 5/5 without, 5/5 with. Total list-price cost of the 10 runs: $0.32.

**The 40% target was not met.**

Limits: one run per cell, so differences of a few percent are noise. The tasks are
read-only questions on small and medium repositories, where text search already works well.
Token totals include the fixed prompt of every turn.

Observed: in the three runs that used the memory tool, the agent still ran Grep afterwards.

Reproduce: clone the repositories at the commits in `tasks.json`, then
`python3 eval/run.py <tls> <sources> <out>`.

# Pilot 2: code changes, after the tool was improved

5 tasks (add a parameter to a function and update every call), 2 runs per arm, Claude Sonnet 5.6,
Caddy and TL Studio. Read, Grep, Glob and Edit; no shell. Correct means `go vet` passes and the
signature is the requested one. Tasks and the success criterion were committed before the runs.

| task | tokens without (mean) | tokens with (mean) | change |
| --- | --- | --- | --- |
| caddy-join-address | 41,388 | 44,564 | +8% |
| caddy-path-join | 45,853 | 48,635 | +6% |
| caddy-clean-path | 68,648 | 56,886 | -17% |
| tl-resolve-entry | 50,962 | 58,484 | +15% |
| tl-same-path | 66,408 | 54,648 | -18% |
| **total of means** | **273,260** | **263,218** | **-4%** |

Correct: 10/10 without, 10/10 with.
List-price cost: $0.87 without, $0.91 with.

**The 40% target was not met.**

Tool calls without memory: {'Grep': 15, 'Read': 86, 'Edit': 126}.
Tool calls with memory: {'mcp__tl-memory__callers': 10, 'Grep': 12, 'Read': 81, 'Edit': 128, 'mcp__tl-memory__find_symbol': 2}.

Limits: one kind of task, names that are mostly unique (the easy case for text search), one model,
two runs per cell. The agent could not run a compiler, which a real session can, and a compiler
also finds missed call sites.

# Pilot 3: plan, written before the runs

The same five code-change tasks, prompts, model, grading and two runs per arm as pilot 2. The second
arm ("edit") adds `edit_lines` to the memory tools: several call sites change in one call, without
reading the files first. The plain arm is run again alongside it.

Success criterion, unchanged: at least 40% fewer total tokens than plain, with no fewer correct runs.

## Results

| task | tokens plain (mean) | tokens edit (mean) | change |
| --- | --- | --- | --- |
| caddy-join-address | 41,308 | 30,448 | -26% |
| caddy-path-join | 46,014 | 31,664 | -31% |
| caddy-clean-path | 59,250 | 34,644 | -42% |
| tl-resolve-entry | 47,022 | 32,313 | -31% |
| tl-same-path | 66,600 | 28,138 | -58% |
| **total of means** | **260,194** | **157,208** | **-39.6%** |

| all 10 runs | plain | edit |
| --- | --- | --- |
| correct | 10 | 10 |
| turns | 234 | 47 |
| seconds | 209 | 108 |
| list-price cost | $0.87 | $0.36 |

**The 40% target was not met, by 0.4 points.**

Tool calls, plain: {'Grep': 14, 'Read': 83, 'Edit': 127}.
Tool calls, edit: {'mcp__tl-memory__callers': 10, 'mcp__tl-memory__find_symbol': 10, 'Grep': 7, 'mcp__tl-memory__edit_lines': 10}.

Limits: this is the kind of change `edit_lines` was built for (the same small edit at many call sites),
with mostly unique names, in Go, with one model and two runs per cell. Nothing here shows a saving for
other work, such as writing new features. Run through Claude Code over MCP, not through our own agent.

# Phase 1 exit check: our own agent, real model (first run, incomplete)

`eval/run_agent.py`, the ten pilot tasks, `nvidia/nemotron-3-ultra-550b-a55b:free` through OpenRouter,
one run each, no shell. Raw numbers: `eval/agent-results.json`.

| task | result | turns | tokens |
| --- | --- | --- | --- |
| click-make-context | correct | 2 | 3,320 |
| click-help-record | correct | 2 | 3,201 |
| tl-commit-snapshot | correct | 2 | 3,547 |
| hono-merge-path | **wrong** | 4 | 13,823 |
| tl-process-chain | correct | 10 | 34,978 |
| caddy-join-address | correct | 12 | 55,671 |
| caddy-path-join | correct | 18 | 187,275 |
| caddy-clean-path | not run | | |
| tl-resolve-entry | not run | | |
| tl-same-path | not run | | |

The last three hit the free tier's limit of 50 requests a day. **The exit criterion is not met yet.**

These tokens cannot be compared with the pilots: the model is different, and our system prompt and
tool list are far smaller than Claude Code's.

Problems the run showed, fixed after it and not yet re-measured:

- The wrong answer came from the memory: a named function expression was not indexed, so the call was
  attributed to the function around it.
- The model tried `run_command`, which was not offered, because the system prompt still mentioned it.
- `edit_lines` did not show the changed lines, so the model read files again to check them.
- A daily rate limit was retried and reported as a wall of JSON.

## Second run, after the daily limit reset

The code had changed since the first seven runs (the fixes listed above), so this is not one clean run.
Raw numbers: `eval/agent-results-2.json`.

| task | result | turns | tokens |
| --- | --- | --- | --- |
| hono-merge-path | **wrong** again | 2 | 4,731 |
| caddy-clean-path | correct | 7 | 30,157 |
| tl-resolve-entry | correct | 8 | 35,441 |
| tl-same-path | correct | 8 | 32,685 |
| hono-merge-path, after one more fix | correct | 3 | 9,488 |

The second wrong answer was the memory again: a class field holding a function (`request = () => {}`)
was not indexed. Both wrong answers to this task came from such gaps.

**Standing:** each of the ten tasks has now been done correctly once, across three builds. No single
build has run all ten.

### Tokens next to Claude Code

Latest correct run of each task with our agent, next to the pilot means with Claude Code
(Claude Sonnet 5.6). **Different models and different system prompts, so this is not a measure of our
agent against theirs.**

| tasks | our agent, nemotron | Claude Code, no extra tools | Claude Code with `edit_lines` |
| --- | --- | --- | --- |
| 5 questions | 54,534 | 133,284 | not run |
| 5 code changes | 341,229 | 260,194 | 157,208 |

One code change (`caddy-path-join`, 187,275) is more than half of our total; it ran before `edit_lines`
showed the changed lines and was not repeated.
