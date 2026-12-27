"""Measure the native window with a fresh Grove profile, never on a user checkout."""

import json
import os
from driver_io import request
import sys
import subprocess
import tempfile
from pathlib import Path
from time import monotonic, sleep
from concurrent.futures import ThreadPoolExecutor


def populate(i):
    work = root / f"project-{i:03}"
    subprocess.run(
        ["git", "init", "-q", "--template=", "-b", "2028.0.1.1/feat/check", work],
        check=True,
        env={**os.environ, "GIT_CONFIG_NOSYSTEM": "1", "GIT_CONFIG_GLOBAL": os.devnull},
    )
    (work / "go.mod").write_text("module example.invalid/grove")
    for j in range(199):
        (work / f"pkg-{j}").mkdir()


def cmd(line):
    result = request(proc, line, 15)
    assert result["ok"], (line, result)
    return result


def label(id):
    result = cmd("find id:" + id)
    if not result["count"]:
        return ""
    element = result["elements"][0]
    return element["label"] if element["visible"] else ""


def until(predicate, seconds):
    deadline = monotonic() + seconds
    while monotonic() < deadline:
        if predicate():
            return
        sleep(0.015)
    raise AssertionError((label("count"), label("errors")))


def measure():
    cmd("click id:surface:trees")
    until(lambda: label("count") not in ("", "0/0") and label("group-0"), 10)
    first = monotonic() - started
    print(f"First visible result {first:.3f}s", flush=True)
    until(lambda: label("count") == "500/500" and "扫描完成" in label("errors"), 120)
    complete = monotonic() - started
    print(f"Complete {complete:.3f}s", flush=True)
    assert "100001" in label("errors"), label("errors")
    cmd("click id:search")
    queries = [
        ("project-0", 100),
        ("Go", 500),
        ("project-399", 1),
        ("never", 0),
        ("2028.0.1.1", 500),
    ]
    times = []
    for _ in range(10):
        for query, expected in queries:
            cmd("key cmd-a")
            before = monotonic()
            cmd("type " + query)
            actual = label("count")
            times.append((monotonic() - before) * 1000)
            assert actual == f"{expected}/500", (query, actual)
    p95 = sorted(times)[47]
    print(
        f"Native text input to visible count: 50 searches, P95 {p95:.2f}ms, max {max(times):.2f}ms",
        flush=True,
    )
    print(json.dumps([round(x, 2) for x in times]))
    # GPUI's driver sends one input event per character. Report the final edit
    # separately without replacing the budget for the complete input sequence.
    edits = []
    for _ in range(10):
        for query, expected in queries:
            cmd("key cmd-a")
            cmd("type " + query[:-1])
            before = monotonic()
            cmd("type " + query[-1])
            actual = label("count")
            edits.append((monotonic() - before) * 1000)
            assert actual == f"{expected}/500", (query, actual)
    print(
        f"Last keystroke to visible count: 50 edits, P95 {sorted(edits)[47]:.2f}ms, max {max(edits):.2f}ms",
        flush=True,
    )
    assert first < 2 and p95 < 100
    # The last repository is outside the sidebar viewport until it is
    # searched for. The selection must still point at the right Git root.
    cmd("key escape")
    cmd("click id:repos")
    last = "facet:" + str(root.resolve() / "project-499/.git")
    assert not cmd("find id:" + last)["count"]
    cmd("click id:side-filter")
    cmd("type project-499")
    assert label(last) == "project-499"
    cmd("click id:" + last)
    assert label("count") == "1/500"
    print("PASS offscreen repository search and selection")


if __name__ == "__main__":
    binary = Path(sys.argv[1]).resolve(strict=True)
    with tempfile.TemporaryDirectory(prefix="GroveScale-") as tmp:
        root = Path(tmp) / "workspace"
        root.mkdir()
        with ThreadPoolExecutor(max_workers=5) as workers:
            list(workers.map(populate, range(500)))
        print("500 Git roots, 100000 directories ready", flush=True)
        started = monotonic()
        proc = subprocess.Popen(
            [binary, root],
            cwd=tmp,
            env={
                **os.environ,
                "GROVE_HOME": str(Path(tmp) / "profile"),
                "GPUI_KIT_DRIVER": "stdin",
                "GPUI_KIT_DRIVER_SIZE": "1440x850",
            },
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            text=True,
        )
        try:
            measure()
        finally:
            proc.stdin.close()
            try:
                proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                proc.terminate()
                proc.wait(timeout=10)
        assert proc.returncode == 0
        print("PASS native scale")
