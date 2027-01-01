#!/usr/bin/env python3
"""Compare what the index says with each language's own parser, on real projects.

usage: run.py <tls binary built with --features ruby>
Needs python3, node (after `npm ci` in ts/), go, cargo, java, php, composer and ruby. The projects in
corpus.json are downloaded into work/ at fixed commits.

For every call the reference parser finds, the index should have a call of that
name on that line, inside the same named function. Fails when a language falls
below its floor in floors.json. This measures reading the syntax; which of two
same-named functions a call reaches is not measured (the index matches by name).
"""
import collections, json, pathlib, shutil, sqlite3, subprocess, sys

HERE = pathlib.Path(__file__).resolve().parent
WORK = HERE / "work"
TS = (".ts", ".tsx", ".js", ".jsx", ".mjs", ".cjs", ".mts", ".cts")


def sh(*cmd, **kw):
    return subprocess.run([str(c) for c in cmd], check=True, **kw)


def fetch(name, url, commit):
    repo = WORK / name
    if not (repo / ".fetched").exists():
        shutil.rmtree(repo, ignore_errors=True)
        repo.mkdir(parents=True)
        sh("git", "init", "-q", cwd=repo)
        sh("git", "fetch", "-q", "--depth", "1", url, commit, cwd=repo)
        sh("git", "checkout", "-q", "FETCH_HEAD", cwd=repo)
        strip_minified(repo)
        (repo / ".fetched").touch()
    return repo


def strip_minified(repo):
    """Minified files are not source a person or an agent edits."""
    for path in repo.rglob("*"):
        if path.suffix in TS and path.is_file() and not path.is_symlink():
            if any(len(line) > 2000 for line in path.read_text(errors="ignore").splitlines()):
                path.unlink()


def false_alarms(tls, repos):
    """`tls problems` on working projects. Whatever it says that has not been
    read and found true (problems.json) is counted as a false alarm."""
    known = json.loads((HERE / "problems.json").read_text())
    alarms = []
    for name, repo in repos.items():
        # Nothing may be missing, or imports of it would rightly be reported.
        sh("git", "checkout", "-q", ".", cwd=repo)
        found = subprocess.run([tls, "--root", repo, "problems"], check=True,
                               capture_output=True, text=True).stdout.splitlines()
        strip_minified(repo)
        found = [f for f in found if f != "No contradictions found."]
        print(f"{name}: {len(found)} contradictions, {len(known.get(name, []))} known true")
        alarms += [f"{name}: {f}" for f in found if f not in known.get(name, [])]
    print(f"false alarms: {len(alarms)}")
    for alarm in alarms:
        print("  ", alarm)
    return not alarms


def build_oracles():
    sh("cargo", "build", "-q", "--release", cwd=HERE / "rust")
    sh("composer", "install", "-q", cwd=HERE / "php")
    sh("go", "build", "-o", HERE / "oracle-go", ".", cwd=HERE / "go")
    return (
        ("Python", (".py",), ["python3", "-I", HERE / "oracle.py"]),
        ("TypeScript/JavaScript", TS, ["node", HERE / "ts" / "oracle.js"]),
        ("Go", (".go",), [HERE / "oracle-go"]),
        ("Rust", (".rs",), [HERE / "rust" / "target" / "release" / "oracle"]),
        ("Java", (".java",), ["java", HERE / "java" / "Oracle.java"]),
        ("PHP", (".php",), ["php", HERE / "php" / "oracle.php"]),
        ("Ruby", (".rb",), ["ruby", HERE / "oracle.rb"]),
    )


def compare(repo, tls, oracles, totals, examples):
    shutil.rmtree(repo / ".tlstudio", ignore_errors=True)
    sh(tls, "--root", repo, "index", capture_output=True)
    db = sqlite3.connect(repo / ".tlstudio" / "index.db")
    files = [row[0] for row in db.execute("select path from files")]
    rows = db.execute(
        "select f.path, c.line, c.name, s.name from calls c join files f on f.id = c.file_id"
        " left join symbols s on s.id = c.caller_id"
    ).fetchall()
    for language, extensions, command in oracles:
        mine = [f for f in files if f.endswith(extensions)]
        if not mine:
            continue
        found = sh(*command, repo, input="\n".join(mine), capture_output=True, text=True)
        truth, ours = collections.defaultdict(list), collections.defaultdict(list)
        for file, line, name, caller, kind in json.loads(found.stdout):
            truth[file, line, name].append((caller, kind))
        for file, line, name, caller in rows:
            if file.endswith(extensions):
                ours[file, line, name].append(caller)
        total = totals[language]
        for key in sorted(truth.keys() | ours.keys()):
            got, unmatched = list(ours.get(key, [])), []
            for caller, kind in truth.get(key, []):
                total["calls"] += 1
                if caller in got:
                    got.remove(caller)
                    total["right"] += 1
                else:
                    unmatched.append((caller, kind))
            where = f"{repo.name}/{key[0]}:{key[1]} {key[2]}"
            for caller, kind in unmatched:
                why = f"wrong caller ({kind})" if got else f"missed ({kind})"
                if got:
                    got.pop()
                examples[language, why].append(f"{where} in {caller}")
            for _ in got:
                total["extra"] += 1
                examples[language, "extra"].append(where)


def main():
    tls = pathlib.Path(sys.argv[1]).resolve()
    floors = json.loads((HERE / "floors.json").read_text())
    corpus = json.loads((HERE / "corpus.json").read_text())
    oracles = build_oracles()
    totals = collections.defaultdict(collections.Counter)
    examples = collections.defaultdict(list)
    repos = {}
    for name, (url, commit) in corpus.items():
        repos[name] = fetch(name, url, commit)
        compare(repos[name], tls, oracles, totals, examples)
    # This project's own code as well.
    own = WORK / "tl-studio"
    shutil.rmtree(own, ignore_errors=True)
    shutil.copytree(HERE.parent / "crates", own)
    compare(own, tls, oracles, totals, examples)

    failed = []
    for language, floor in (floors or {k: {'calls': 0, 'right': 0, 'extra': 100} for k in totals}).items():
        total = totals[language]
        right = 100 * total["right"] / max(total["calls"], 1)
        extra = 100 * total["extra"] / max(total["calls"], 1)
        print(f"{language}: {total['calls']} calls, {right:.3f}% right, {extra:.3f}% extra")
        for (lang, why), found in sorted(examples.items()):
            if lang == language:
                print(f"    {len(found):6} {why}, e.g. " + " | ".join(found[:3]))
        if total["calls"] < floor["calls"] or right < floor["right"] or extra > floor["extra"]:
            failed.append(language)
    if not false_alarms(tls, repos):
        failed.append("contradictions")
    if failed:
        sys.exit(f"below the floor: {', '.join(failed)}")


if __name__ == "__main__":
    main()
