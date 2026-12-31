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
