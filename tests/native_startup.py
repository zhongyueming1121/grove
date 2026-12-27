"""GPUI release driver. Read only the source DB and Git trees, use isolated profiles.
Print aggregate timings only. Pass one driver, or an old and a new driver for AB/BA.
"""
import argparse
import json
import os
from pathlib import Path
from driver_io import request, windows_probe
import sqlite3
import statistics
import subprocess
import tempfile
from time import monotonic, sleep


def run(binary, snapshot, cold, tmp, probe):
    def command(text):
        reply = request(proc, text, 15)
        if not reply["ok"]:
            raise RuntimeError("driver failed at " + text)
        return reply

    def visible(key):
        data = command("find id:" + key)
        return next((e["label"] for e in data["elements"] if e["visible"]), "")

    def elapsed():
        return round((monotonic() - start) * 1000, 1)

    target = tmp / "Grove.sqlite3"
    db = sqlite3.connect(target)
    snapshot.backup(db)
    with db:
        if cold:
            db.execute("DELETE FROM tree_cache")
        # Do not allow unrelated file events to overwrite the completion label.
        db.execute("""UPDATE config SET value=json_set(value,
            '$.automatic',json('false'),'$.task_view',json('true'))""")
        if probe:
            receiver = tmp / "Project probe"
            if os.name == "nt":
                receiver = windows_probe(receiver, tmp / "opened")
            else:
                receiver.write_text('#!/bin/sh\n[ -e "$1/.git" ] && printf ok > "$GROVE_HOME/opened"\n')
                receiver.chmod(0o700)
            config = json.loads(db.execute("SELECT value FROM config").fetchone()[0])
            languages = ["Java", "Go", "C", "Web", "Python", "Rust", "文档", "Helm", "目录"]
            config.update(repo_apps={}, by_iteration=False,
                          mappings=dict.fromkeys(languages, "GroveQA"),
                          commands={"GroveQA": {"program": str(receiver), "args": ["{path}"]}})
            db.execute("UPDATE config SET value=?", [json.dumps(config)])
    db.close()
    result = {"mode": "empty" if cold else "cached"}
    start = monotonic()
    proc = subprocess.Popen(
        [binary], cwd=tmp, text=True, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
        env=dict(os.environ, GROVE_HOME=str(tmp), GPUI_KIT_DRIVER="stdin",
                 GPUI_KIT_DRIVER_SIZE="1440x850", GIT_OPTIONAL_LOCKS="0"),
    )
    try:
        last_click = -1000
        while elapsed() < 90000:
            count = visible("count")
            if count:
                result.setdefault("window", elapsed())
            status = visible("errors")
            complete = "扫描完成" in status
            if complete:
                result.setdefault("full", elapsed())
            if "detail" not in result and visible("task-detail:0"):
                result.setdefault("first_row", elapsed())
                if complete or elapsed() - last_click >= 350:
                    command("click id:task-detail:0")
                    last_click = elapsed()
                    result.setdefault("first_click", last_click)
                if visible("detail-favorite"):
                    result["detail"] = elapsed()
            if "detail" in result and "changes" not in result:
                if visible("task-check-status").startswith("改动 "):
                    result["changes"] = elapsed()
            if probe and "detail" in result and "open_request" not in result:
                if visible("task-fold:0") == "展开任务":
                    command("click id:task-fold:0")
                candidates = command('find label:"用 GroveQA 打开"')["elements"]
                member = next((e for e in candidates if e["visible"]
                               and e["label"] == "用 GroveQA 打开"
                               and e["path"][-1].startswith("launch-member")), None)
                if member:
                    command("click id:" + member["path"][-1])
                    result["open_request"] = elapsed()
            if probe and "opened" not in result and (tmp / "opened").is_file():
                result["opened"] = elapsed()
            if complete and "detail" in result:
                result["count"] = visible("count")
                if not probe or "opened" in result:
                    break
                if elapsed() > result["full"] + 2500:
                    raise RuntimeError("project receiver did not confirm the Git path")
            sleep(0.022 if "detail" not in result else 0.045)
        else:
            raise TimeoutError("scan or first actionable task did not finish")
        sleep(0.3)
        if os.name == "nt":
            rss = int(subprocess.check_output([
                "powershell.exe", "-NoProfile", "-NonInteractive", "-Command",
                f"(Get-Process -Id {proc.pid}).WorkingSet64",
            ]))
        else:
            rss = int(subprocess.check_output(["ps", "-o", "rss=", "-p", str(proc.pid)])) * 1024
        result["rss_mib"] = round(rss / (1024 * 1024), 1)
        command("click id:search")
        searches, controls, counts = [], [], {}
        for query in ["a", "Go", "Java", "Grove", "Rust"] * 10:
            at = monotonic()
            command("key cmd-a")
            controls.append((monotonic() - at) * 1000)
            at = monotonic()
            command("type " + query)
            count = visible("count")
            searches.append((monotonic() - at) * 1000)
            assert count and counts.setdefault(query, count) == count
        result["control_med"] = round(statistics.median(controls), 2)
        result["search_med"] = round(statistics.median(searches), 2)
        result["search_p95"] = round(sorted(searches)[47], 2)
    finally:
        proc.stdin.close()
        try:
            proc.wait(timeout=6)
        except subprocess.TimeoutExpired:
            proc.terminate()
            proc.wait(timeout=8)
    assert proc.returncode == 0
    db = sqlite3.connect(target)
    rows = [json.loads(row[0]) for row in db.execute("SELECT value FROM tree_cache")]
    db.close()
    result["trees"] = len(rows)
    result["tasks"] = len({t["task_identity"] for t in rows if t["task_identity"]})
    return result, {t["path"]: (t["task_identity"], t["detected"], t["sha"]) for t in rows}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("database", type=Path)
    parser.add_argument("drivers", nargs="+", type=Path)
    parser.add_argument("--rounds", type=int, default=3)
    parser.add_argument("--probe", action="store_true",
                        help="send the first project to a private path receiver instead of an IDE")
    args = parser.parse_args()
    source = args.database.resolve(strict=True)
    snapshot = sqlite3.connect(":memory:")
    db = sqlite3.connect(source.as_uri() + "?mode=ro", uri=True)
    db.backup(snapshot)
    db.close()
    ref = None
    for n in range(args.rounds):
        for cold in (True, False):
            order = list(enumerate(args.drivers))
            if (n + int(cold)) % 2:
                order.reverse()
            for index, driver in order:
                with tempfile.TemporaryDirectory(prefix="GroveStartup-") as tmp:
                    result, data = run(driver.resolve(strict=True), snapshot, cold, Path(tmp), args.probe)
                    if ref is None:
                        ref = data
                    result.update(driver=index, round=n+1, same_inventory=data == ref)
                    print(json.dumps(result), flush=True)
    snapshot.close()


if __name__ == "__main__":
    main()
