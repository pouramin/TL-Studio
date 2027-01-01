#!/usr/bin/env python3
"""Phase 1 exit check: the ten pilot tasks, run by our own agent against a real model.

usage: run_agent.py <tls binary> <dir holding one source copy per repo> <output dir> <model> [task id ...]
Naming task ids runs only those.
The key is read from OPENROUTER_API_KEY. Each run spends that account's credit.
The agent gets no shell. Grading is the same as in the pilots.
"""
import json, os, pathlib, re, shutil, subprocess, sys, tempfile, time

tls, sources, out = (pathlib.Path(a).resolve() for a in sys.argv[1:4])
model = sys.argv[4]
only = set(sys.argv[5:])
here = pathlib.Path(__file__).parent
SUFFIX = ('\nAnswer only from this source tree. End your reply with one line holding a JSON '
          'array of bare function names, for example ["a","b"].')
out.mkdir(parents=True, exist_ok=True)


def names(text):
    for found in reversed(re.findall(r"\[[^\[\]]*\]", text)):
        try:
            return {str(n).split(".")[-1].split(":")[-1].removesuffix("()") for n in json.loads(found)}
        except ValueError:
            pass
    return set()


def run(task, kind):
    work = pathlib.Path(tempfile.mkdtemp(prefix="tl-eval-"))
    repo = work / "repo"
    shutil.copytree(sources / task["repo"], repo, ignore=shutil.ignore_patterns(".tlstudio"))
    stats_file = work / "stats.json"
    env = dict(os.environ, TL_CONFIG_DIR=str(work / "config"), TL_NO_KEYCHAIN="1")
    question = task["question"] + (SUFFIX if kind == "read" else "")
    cmd = [str(tls), "--root", str(repo), "run", "--provider", "openrouter", "--model", model,
           "--max-turns", "60", "--stats", str(stats_file), question]
    started = time.time()
    proc = subprocess.run(cmd, env=env, capture_output=True, text=True, timeout=900,
                          stdin=subprocess.DEVNULL)
    seconds = round(time.time() - started)
    (out / f'{task["id"]}.log').write_text(proc.stdout + "\n--- stderr ---\n" + proc.stderr)
    stats = json.loads(stats_file.read_text()) if stats_file.exists() else {}
    if kind == "read":
        correct = names(proc.stdout) == set(task["expected"])
    else:
        go = dict(os.environ, CGO_ENABLED="0", GOTOOLCHAIN="local", GOFLAGS="-trimpath -mod=readonly")
        go.pop("OPENROUTER_API_KEY", None)
        vet = subprocess.run(["go", "vet", "./..."], cwd=repo, env=go, capture_output=True, text=True)
        changed = re.search(task["signature"], (repo / task["file"]).read_text()) is not None
        correct = vet.returncode == 0 and changed
    shutil.rmtree(work)
    return {"task": task["id"], "kind": kind, "correct": correct and stats.get("done", False),
            "seconds": seconds, "exit": proc.returncode, **stats}


rows = []
for file, kind in (("tasks.json", "read"), ("tasks-edit.json", "edit")):
    for task in json.loads((here / file).read_text())["tasks"]:
        if only and task["id"] not in only:
            continue
        rows.append(run(task, kind))
        print(json.dumps({k: v for k, v in rows[-1].items() if k != "tools"}), flush=True)
        (out / "results.json").write_text(json.dumps(rows, indent=1))
