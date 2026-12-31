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
