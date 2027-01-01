#!/usr/bin/env python3
"""Builds the sample web apps from nothing with a real model and records whether
each passes the checklist in docs/WEB_CHECKLIST.md. The provider and model are
the ones chosen with `tls connect`.

    python3 eval/run_web.py target/release/tls [--provider ID --model ID]

Uses the model's tokens, so it is run by hand."""

import json
import pathlib
import subprocess
import sys
import tempfile
import time

# Fixed in advance; do not adjust them to what a model does well.
TASKS = {
    "expenses": "یک دفترچه‌ی خرج روزانه بساز که جمع خرج‌ها را نشان بدهد و بشود هر مورد را حذف کرد.",
    "todo": "A to-do list where I can add tasks, tick them off and filter to unfinished ones.",
    "booking": "صفحه‌ای برای ثبت نوبت آرایشگاه بساز: نام، شماره، روز و ساعت؛ نوبت‌ها فهرست شوند.",
    "converter": "A unit converter for length and weight that updates as I type.",
    "menu": "منوی آنلاین یک کافه با دسته‌بندی نوشیدنی و کیک و قیمت‌ها.",
}


def main():
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    tls = str(pathlib.Path(sys.argv[1]).resolve())
    options = sys.argv[2:]
    results = {}
    with tempfile.TemporaryDirectory() as top:
        for name, task in TASKS.items():
            project = pathlib.Path(top) / name
            project.mkdir()
            stats = pathlib.Path(top) / f"{name}.json"
            started = time.time()
            run = subprocess.run(
                [tls, "--root", str(project), "run", *options, "--stats", str(stats), task],
                stdin=subprocess.DEVNULL,
            )
            check = subprocess.run(
                [tls, "--root", str(project), "check"],
                stdin=subprocess.DEVNULL,
                capture_output=True,
                text=True,
                encoding="utf-8",
                errors="replace",
            )
            built = (project / "index.html").is_file()
            results[name] = {
                "finished": run.returncode == 0,
                "built": built,
                "passes": built and check.returncode == 0,
                "seconds": round(time.time() - started),
                "tokens": json.loads(stats.read_text())["tokens"] if stats.exists() else None,
                "report": check.stdout[-2000:],
            }
            print(name, {k: v for k, v in results[name].items() if k != "report"})
    out = pathlib.Path(__file__).with_name("web-results.json")
    out.write_text(json.dumps(results, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
    passed = sum(r["passes"] for r in results.values())
    print(f"{passed}/{len(results)} pass; written to {out}")


if __name__ == "__main__":
    main()
