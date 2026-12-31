#!/usr/bin/env python3
"""Code-change tasks, with and without tl-memory. Correct means it still compiles.

usage: run_edit.py <tls binary> <dir holding one source copy per repo> <output dir> [repeats] [arm]
The second arm is "memory" (read-only tools) or "edit" (memory and edit_lines).
Each run spends model credit. The agent can read and edit a throwaway copy, not run commands.
`go vet` then type-checks the copy, tests included, without executing it.
"""
import json, os, pathlib, re, shutil, subprocess, sys, tempfile, time

tls, sources, out = (pathlib.Path(a).resolve() for a in sys.argv[1:4])
repeats = int(sys.argv[4]) if len(sys.argv) > 4 else 2
second = sys.argv[5] if len(sys.argv) > 5 else "memory"
assert second in ("memory", "edit")
spec = json.loads((pathlib.Path(__file__).parent / "tasks-edit.json").read_text())
MODEL = "claude-sonnet-5-6"
out.mkdir(parents=True, exist_ok=True)


def run(task, arm, repeat):
    work = pathlib.Path(tempfile.mkdtemp(prefix="tl-eval-"))
    repo = work / "repo"
    shutil.copytree(sources / task["repo"], repo, ignore=shutil.ignore_patterns(".tlstudio"))
    servers = {}
    if arm != "plain":
        flags = ["--edits"] if arm == "edit" else []
        servers["tl-memory"] = {"command": str(tls), "args": ["--root", str(repo), "mcp", *flags]}
    config = work / "mcp.json"
    config.write_text(json.dumps({"mcpServers": servers}))
    allowed = ["Read", "Grep", "Glob", "Edit"] + (["mcp__tl-memory"] if servers else [])
    cmd = ["claude", "-p", task["question"], "--model", MODEL,
           "--output-format", "stream-json", "--verbose",
           "--strict-mcp-config", "--mcp-config", str(config),
           "--setting-sources", "", "--disable-slash-commands", "--no-session-persistence",
           "--tools", "Read,Grep,Glob,Edit", "--allowedTools", ",".join(allowed),
           "--permission-mode", "acceptEdits", "--max-budget-usd", "1"]
    started = time.time()
    proc = subprocess.run(cmd, cwd=repo, capture_output=True, text=True, timeout=900,
                          stdin=subprocess.DEVNULL)
    seconds = round(time.time() - started)
    (out / f'{task["id"]}.{arm}.{repeat}.jsonl').write_text(proc.stdout)
    events = [json.loads(l) for l in proc.stdout.splitlines() if l.startswith("{")]
    tools = [c["name"] for e in events if e.get("type") == "assistant"
             for c in e["message"]["content"] if c.get("type") == "tool_use"]
    result = next((e for e in events if e.get("type") == "result"), {})
    tokens = sum(u.get(k, 0) for u in result.get("modelUsage", {}).values() for k in
                 ("inputTokens", "outputTokens", "cacheReadInputTokens", "cacheCreationInputTokens"))
    env = dict(os.environ, CGO_ENABLED="0", GOTOOLCHAIN="local", GOFLAGS="-trimpath -mod=readonly")
    vet = subprocess.run(["go", "vet", "./..."], cwd=repo, env=env, capture_output=True, text=True)
    changed = re.search(task["signature"], (repo / task["file"]).read_text()) is not None
    shutil.rmtree(work)
    return {"task": task["id"], "arm": arm, "repeat": repeat,
            "correct": vet.returncode == 0 and changed, "compiles": vet.returncode == 0,
            "signature": changed, "tokens": tokens,
            "cost_usd": round(result.get("total_cost_usd", 0), 4),
            "turns": result.get("num_turns"), "seconds": seconds,
            "tools": tools, "error": result.get("is_error", True)}


rows = []
for repeat in range(repeats):
    for i, task in enumerate(spec["tasks"]):
        for arm in (("plain", second) if (i + repeat) % 2 == 0 else (second, "plain")):
            rows.append(run(task, arm, repeat))
            print(json.dumps({k: v for k, v in rows[-1].items() if k != "tools"}), flush=True)
            (out / "results.json").write_text(json.dumps(rows, indent=1))
