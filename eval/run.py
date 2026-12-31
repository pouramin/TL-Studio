#!/usr/bin/env python3
"""Run each task with and without tl-memory and record tokens and correctness.

usage: run.py <tls binary> <dir holding one source copy per repo> <output dir>
Each run spends model credit. The agent gets read-only tools.
"""
import json, pathlib, re, shutil, subprocess, sys, tempfile, time

tls, sources, out = (pathlib.Path(a).resolve() for a in sys.argv[1:4])
spec = json.loads((pathlib.Path(__file__).parent / "tasks.json").read_text())
MODEL = "claude-sonnet-5-6"
SUFFIX = ('\nAnswer only from this source tree. End your reply with one line holding a JSON '
          'array of bare function names, for example ["a","b"].')
out.mkdir(parents=True, exist_ok=True)


def run(task, arm):
    work = pathlib.Path(tempfile.mkdtemp(prefix="tl-eval-"))
    repo = work / "repo"
    shutil.copytree(sources / task["repo"], repo, ignore=shutil.ignore_patterns(".tlstudio"))
    servers = {}
    if arm == "memory":
        servers["tl-memory"] = {"command": str(tls), "args": ["--root", str(repo), "mcp"]}
    config = work / "mcp.json"
    config.write_text(json.dumps({"mcpServers": servers}))
    allowed = ["Read", "Grep", "Glob"] + (["mcp__tl-memory"] if servers else [])
    cmd = ["claude", "-p", task["question"] + SUFFIX, "--model", MODEL,
           "--output-format", "stream-json", "--verbose",
           "--strict-mcp-config", "--mcp-config", str(config),
           "--setting-sources", "", "--disable-slash-commands", "--no-session-persistence",
           "--tools", "Read,Grep,Glob", "--allowedTools", ",".join(allowed),
           "--max-budget-usd", "1"]
    started = time.time()
    proc = subprocess.run(cmd, cwd=repo, capture_output=True, text=True, timeout=600,
                          stdin=subprocess.DEVNULL)
    (out / f'{task["id"]}.{arm}.jsonl').write_text(proc.stdout)
    shutil.rmtree(work)
    events = [json.loads(l) for l in proc.stdout.splitlines() if l.startswith("{")]
    tools = [c["name"] for e in events if e.get("type") == "assistant"
             for c in e["message"]["content"] if c.get("type") == "tool_use"]
    result = next((e for e in events if e.get("type") == "result"), {})
    usage = result.get("modelUsage", {})
    tokens = sum(u.get(k, 0) for u in usage.values() for k in
                 ("inputTokens", "outputTokens", "cacheReadInputTokens", "cacheCreationInputTokens"))
    answer = []
    for found in reversed(re.findall(r"\[[^\[\]]*\]", result.get("result", ""))):
        try:
            answer = [str(n).split(".")[-1].split(":")[-1].removesuffix("()") for n in json.loads(found)]
            break
        except ValueError:
            pass
    expected, got = set(task["expected"]), set(answer)
    return {"task": task["id"], "arm": arm, "correct": got == expected,
            "missing": sorted(expected - got), "extra": sorted(got - expected),
            "tokens": tokens, "cost_usd": round(result.get("total_cost_usd", 0), 4),
            "turns": result.get("num_turns"), "seconds": round(time.time() - started),
            "tools": tools, "error": result.get("is_error", True)}


rows = []
for i, task in enumerate(spec["tasks"]):
    for arm in (("plain", "memory") if i % 2 == 0 else ("memory", "plain")):
        rows.append(run(task, arm))
        print(json.dumps(rows[-1]), flush=True)
        (out / "results.json").write_text(json.dumps(rows, indent=1))
