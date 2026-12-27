"""Exercise Grove's test-only GPUI driver against isolated Git worktrees on Windows."""

from contextlib import closing
import json
import os
from pathlib import Path
import sqlite3
import subprocess
import sys
import tempfile
import threading


binary = Path(sys.argv[1]).resolve(strict=True)
out = Path(sys.argv[2]).resolve()
out.mkdir(parents=True, exist_ok=True)
# Keep the scanned fixture outside the output path, which may match **/runs/{task}/**.
fixture = tempfile.TemporaryDirectory(prefix="grove-")
base = Path(fixture.name)
root = base / "中文 工作区 & SDK"
repo = root / "api"
profile = base / "settings"
repo.mkdir(parents=True)


def git(*args, cwd=repo):
    return subprocess.check_output(
        [
            "git",
            "-c",
            "core.hooksPath=NUL",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "user.email=test@example.invalid",
            "-c",
            "user.name=Grove",
            *args,
        ],
        cwd=cwd,
        encoding="utf-8",
    ).strip()


git("init", "-b", "main")
git("commit", "--allow-empty", "-m", "fixture")
(repo / "pom.xml").touch()
admin = Path(git("rev-parse", "--absolute-git-dir"))
(admin / "worktree-label.json").write_text(
    json.dumps(dict(version=1, name="统计接口", purpose="后端查询", features=["API"],
                    ref="refs/heads/main", taskId="DemoTask")),
    encoding="utf-8",
)
for index, filename in enumerate(["go.mod", "CMakeLists.txt", "package.json"]):
    path = root / ["Go 服务", "C 项目", "web page"][index]
    ref = "2028.0.1.1/feat/demo" + str(index)
    git("init", "-b", ref, str(path))
    git("commit", "--allow-empty", "-m", "fixture", cwd=path)
    if index == 2:
        git("checkout", "--detach", cwd=path)
    (path / filename).write_text('{"dependencies":{"react":"*"}}', encoding="utf-8")
    if index == 0:
        label = dict(
            version=1,
            name="汇总服务",
            purpose="验证启动",
            features=["统计"],
            ref="refs/heads/" + ref,
            iteration="Sprint 12",
            taskId="DemoTask",
            taskName="核对跨仓统计",
        )
        admin = Path(git("rev-parse", "--absolute-git-dir", cwd=path))
        (admin / "worktree-label.json").write_text(json.dumps(label, ensure_ascii=False), encoding="utf-8-sig")
        assert "worktree-label" not in git("status", "--porcelain", cwd=path)


def command(line):
    proc.stdin.write(line + "\n")
    proc.stdin.flush()
    reply = proc.stdout.readline()
    assert reply, (line, proc.poll())
    data = json.loads(reply)
    assert data["ok"], (line, data)
    return data


def click(*ids):
    for element in ids:
        if element.startswith(("pref:zoom:", "pref:time:")):
            command("click id:option:" + element.split(":")[1])
            element = "popup:" + element
        command("click id:" + element)


def reveal_if_collapsed(element, toggle):
    if not command("find id:" + element)["count"]:
        click(toggle)


def expect(element, label):
    results = command("find id:" + element)["elements"]
    assert len(results) == 1 and label in results[0]["label"], (element, label, results)
    print(element, label, flush=True)


def settings():
    # sqlite3's transaction context keeps the file open, blocking removal on Windows.
    with closing(sqlite3.connect(profile / "Grove.sqlite3")) as db:
        return json.loads(db.execute("SELECT value FROM config").fetchone()[0])


def check_layout():
    # Logical viewport equivalents only. This does not simulate WM_DPICHANGED.
    cases = [(530, 380), (530, 430), (822, 650)]
    for width, height in [(1920, 1080), (2560, 1440), (3840, 2160)]:
        for dpi in range(100, 251 if width == 3840 else 201, 25):
            cases.append((width * 100 // dpi, height * 100 // dpi - 80))
    for zoom in range(5):
        command("resize 1280 800")
        click("settings", "tab:1", f"pref:zoom:{zoom}", "save")
        reveal_if_collapsed("surface:tasks", "side")
        click("surface:tasks")
        for width, height in [(1280, 800), (822, 650)]:
            command(f"resize {width} {height}")
            command("frame 2")
            for element in ["sort:0", "sort:8", "task-fold:0"]:
                item = command("find id:" + element)["elements"][0]
                assert item["visible"] and item["bounds"]["width"] > 0, item
        command("resize 1280 800")
        reveal_if_collapsed("surface:trees", "side")
        click("surface:trees")
        for width, height in cases:
            command(f"resize {width} {height}")
            command("frame 2")
            actual = command("windows")["windows"][0]
            print(
                "viewport", width, height, actual["width"], actual["height"], flush=True
            )
            # This profile deliberately restored the creation-time column.
            for element in ["search", "settings", "sort", "help", "sort:0", "sort:1", "sort:6"]:
                matches = command("find id:" + element)["elements"]
                assert len(matches) == 1, (element, actual, matches)
                found = matches[0]
                box = found["bounds"]
                if element == "search" and width == 530 and zoom == 4:
                    assert box["width"] >= 180, box
                assert found["visible"] and min(box["width"], box["height"]) > 0, found
                assert (
                    box["x"] >= -1 and box["x"] + box["width"] <= actual["width"] + 1
                ), found
                assert (
                    box["y"] >= -1 and box["y"] + box["height"] <= actual["height"] + 1
                ), found
        print("layout", zoom, len(cases), flush=True)
    command("resize 1280 800")
    click("settings", "tab:1", "pref:zoom:3", "save")


for run in range(2):
    proc = subprocess.Popen(
        [binary, *([str(root)] if run == 0 else [])],
        cwd=out,
        env=dict(
            os.environ,
            GROVE_HOME=str(profile),
            CODEX_HOME=str(base / "codex"),
            CLAUDE_CONFIG_DIR=str(base / "claude"),
            GEMINI_CLI_HOME=str(base / "gemini"),
            GPUI_KIT_DRIVER="stdin",
            GPUI_KIT_DRIVER_SIZE="1280x800",
        ),
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        encoding="utf-8",
    )
    watchdog = threading.Timer(90, proc.kill)
    watchdog.start()
    try:
        command("wait 1300")
        if run == 0:
            assert settings()["task_view"]
            expect("count", "2/4")
            command("key ctrl-f")
            command("type 核对跨仓统计")
            expect("count", "2/4")
            expect("task-detail:0", "核对跨仓统计")
            expect("task-fold:0", "折叠任务")
            command("screenshot windows-tasks.png")
            command("key ctrl-a")
            command("type 核对跨仓统计 Go")
            expect("count", "1/4")
            expect("task-detail:0", "1/2")
            reveal_if_collapsed("open", "info")
            expect("open", "GoLand")
            click("same-task")
            expect("count", "2/4")
            expect("same-task", "返回原列表")
            click("same-task")
            expect("count", "1/4")
            reveal_if_collapsed("surface:trees", "side")
            click("surface:trees")
            expect("count", "1/4")
            click("scope:0")
        expect("count", "4/4")
        if run == 0:
            assert settings()["group"] == 0
            command("screenshot windows-main.png")
            for query, ide in [
                ("Java", "IntelliJ IDEA"),
                ("Web", "WebStorm"),
                ("C 项目", "CLion"),
                ("DemoTask Go", "GoLand"),
            ]:
                command("key ctrl-f")
                command("key ctrl-a")
                command("type " + query)
                expect("count", "1/4")
                reveal_if_collapsed("open", "info")
                expect("open", ide)
            expect("detail-迭代", "Sprint 12")
            click("actions")
            expect("popup:open", "打开工作树")
            expect("popup:reveal", "在文件资源管理器中显示")
            command("key escape")
            command("key ctrl-k")
            command("type DemoTask")
            expect("quick-count", "2")
            command("key escape")
            reveal_if_collapsed("tasks", "side")
            click("tasks", "groups", "group:1")
            command("key ctrl-,")

            def dialog():
                return command("find id:settings-dialog")["elements"][0]["bounds"]

            original = dialog()
            for tab in [1, 2, 3, 4, 5, 6, 7, 0]:
                click(f"tab:{tab}")
                assert dialog() == original
                if tab == 2:
                    command("move id:linked-tree-help")
                    command("wait 800")
                    expect("linked-tree-tip", "Git 登记")
                    command("screenshot windows-tooltip.png")
                    command("move id:save")
                    command("wait 400")
                    assert command("find id:linked-tree-tip")["count"] == 0
            command("screenshot windows-settings.png")
            assert (original["width"], original["height"]) == (824, 650), original
            command(f"drag id:settings-right {int(original['x']) + 875} 390")
            command(f"drag id:settings-bottom 550 {int(original['y']) + 679}")
            enlarged = dialog()
            assert enlarged["width"] > 824 and enlarged["height"] > 650
            click("tab:2")
            assert dialog() == enlarged
            click("cancel", "settings")
            assert dialog() == original
            print("PASS temporary dialog resize", flush=True)
            click("pref:time:1", "tab:1", "pref:zoom:3", "save")
            reveal_if_collapsed("scope:2", "side")
            click("scope:2")
            expect("count", "1/4")
            command("key ctrl-f")
            command("type no-matches")
            expect("count", "0/4")
        else:
            cfg = settings()
            assert (
                not cfg["task_view"]
                and cfg["created"]
                and cfg["task_tab"]
                and cfg["group"] == 1
                and cfg["zoom"] == 125
            )
            command("screenshot windows-restart.png")
            click("settings", "tab:3", "apps:lang:Go")
            command("type " + sys.executable)
            click("local-app", "save")
            assert Path(settings()["mappings"]["Go"]) == Path(sys.executable)
            if "--layout" in sys.argv:
                check_layout()
    finally:
        proc.stdin.close()
        proc.wait(timeout=20)
        watchdog.cancel()
    assert proc.returncode == 0, proc.returncode
fixture.cleanup()
print("Windows GPUI smoke passed", out)
