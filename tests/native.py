"""Native GPUI regression. Only pass the controlled workspace from fixtures.py."""

from pathlib import Path
import json
import os
from driver_io import request, windows_probe
import shlex
import shutil
import sqlite3
import subprocess
import sys
import tempfile
import time

binary = Path(sys.argv[1]).resolve()
root = Path(sys.argv[2]).resolve()
out = Path(sys.argv[3]).resolve()
assert (root.parent / "roots.json").is_file() and root.parent.name.startswith(
    "GroveQA-"
)
out.mkdir(parents=True, exist_ok=True)
home = Path(tempfile.mkdtemp(prefix="profile-", dir=out))
codex_home = out / "codex-home"
themes = home / "themes"
themes.mkdir()
for f in (Path(__file__).resolve().parents[1] / "themes").glob("*.theme.json"):
    shutil.copy(f, themes)
(themes / "bad.theme.json").write_text("{")
log = (out / "native.jsonl").open("w")
print(home, flush=True)


def start(*args, driver_size="1440x850"):
    global proc
    proc = subprocess.Popen(
        [binary, *args],
        cwd=out,
        env=dict(
            os.environ,
            GROVE_HOME=str(home),
            CODEX_HOME=str(codex_home),
            CLAUDE_CONFIG_DIR=str(out/"claude"),
            GEMINI_CLI_HOME=str(out/"gemini"),
            GPUI_KIT_DRIVER="stdin",
            GPUI_KIT_DRIVER_SIZE=driver_size,
        ),
        text=True,
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
    )
    cmd("wait 470")
    if os.name == "nt" and args:
        # These interaction tests need the full fixture inventory. The
        # separate startup suite measures first results without this barrier.
        for _ in range(150):
            status = cmd("find id:refresh")["elements"]
            if status and status[0]["label"] == "刷新":
                break
            cmd("wait 100")
        else:
            raise TimeoutError(f"Fixture scan did not finish: {status}")


def stop():
    proc.stdin.close()
    assert proc.wait(timeout=12) == 0


def cmd(line):
    result = request(proc, line)
    print(json.dumps([line, result], ensure_ascii=False), file=log, flush=True)
    assert result["ok"], (line, result)
    return result


def find(key):
    data = cmd("find id:" + key)
    if data["count"] != 1:
        shot("failure")
        raise AssertionError((key, data))
    return data["elements"][0]


def label(key, v):
    observed = find(key)["label"]
    if not (v == observed if key == "count" else v in observed):
        shot("failure")
        raise AssertionError((key, v, observed))


def click(*keys):
    for key in keys:
        if key.startswith("pref:zoom:"):
            cmd("click id:option:zoom")
            key = "popup:" + key
        cmd("click id:" + key)


def key(keys):
    cmd("key " + keys)


def shot(n):
    cmd("frame 2")
    cmd("screenshot " + n + ".png")


def task_toggle():
    def double(target):
        cmd("wait 530")
        assert cmd("click id:" + target + " count=2")["clicks"] == 2
        cmd("frame 2")

    start(root)
    cmd("wait 850")
    click("groups", "collapse-all")
    label("task-fold:0", "展开任务")
    click("task-detail:0")
    find("detail-favorite")
    label("task-fold:0", "展开任务")
    double("task-detail:0")
    label("task-fold:0", "折叠任务")
    label("task-fold:4", "展开任务")
    shot("expanded")
    double("task-detail:0")
    label("task-fold:0", "展开任务")
    shot("collapsed")
    double("task-fold:0")
    label("task-fold:0", "折叠任务")
    click("settings", "tab:6", "pref:shortcuts", "save")
    double("task-detail:0")
    label("task-fold:0", "展开任务")
    click("groups", "iteration-groups:1", "groups", "collapse-all")
    label("task-fold:1", "展开任务")
    double("task-detail:1")
    label("task-fold:1", "折叠任务")
    click("groups", "iteration-groups:0", "groups", "collapse-all")
    cmd("resize 530 430")
    cmd("wait 350")
    double("task-detail:0")
    cmd("wait 550")
    label("task-fold:0", "折叠任务")
    assert cmd("find id:detail-favorite")["count"] == 0
    shot("narrow")
    click("task-detail:0")
    cmd("wait 550")
    find("detail-favorite")
    stop()
    print("PASS task row single and double clicks, arrow, grouping, shortcuts off and narrow overlay")


def shortcut_preferences():
    def absent(name):
        assert cmd("find id:" + name)["count"] == 0, name

    def enabled():
        key("cmd-k")
        find("quick-count")
        key("escape")
        key("cmd-shift-w")
        key("cmd-shift-k")
        absent("quick-count")
        key("cmd-,")
        click("tab:6")
        label("pref:shortcuts", "已开启")

    def disabled():
        label("quick", "快速打开")
        assert not any(k in find("quick")["label"] for k in ("⌘", "Ctrl+"))
        key("cmd-,")
        absent("settings-dialog")
        key("cmd-k")
        absent("quick-count")
        key("f1")
        absent("about")
        click("quick")
        find("quick-count")
        key("escape")
        click("help")
        find("about")
        key("escape")

    start(root)
    cmd("wait 850")
    assert cfg()["shortcuts"]
    enabled()
    shot("enabled")
    click("pref:shortcuts")
    label("pref:shortcuts", "已关闭")
    shot("off-draft")
    click("escape")
    assert cfg()["shortcuts"]
    enabled()
    click("pref:shortcuts", "save")
    assert not cfg()["shortcuts"]
    disabled()
    shot("disabled")
    stop()
    start()
    cmd("wait 800")
    disabled()
    click("settings", "tab:6")
    label("pref:shortcuts", "已关闭")
    shot("off-restarted")
    click("cancel", "task-detail:0")
    key("space")
    assert not cfg()["task_stars"]
    click("surface:trees")
    search("订单导出", 3)
    key("cmd-a")
    cmd("type 支付对账")
    label("count", "3/108")
    key("escape")
    label("count", "108/108")
    before = find("detail-路径")["label"]
    key("down")
    assert find("detail-路径")["label"] != before
    key("up")
    assert find("detail-路径")["label"] == before
    click("settings", "tab:6", "pref:reset")
    label("pref:shortcuts", "已开启")
    click("save")
    assert cfg()["shortcuts"]
    enabled()
    click("cancel")
    key("cmd-f")
    cmd("type 订单导出")
    label("count", "3/108")
    stop()
    start()
    cmd("wait 800")
    enabled()
    stop()
    print("PASS shortcut defaults, cancel, disable, keyboard navigation, menus, editing, reset and restart")


def window_memory():
    def dimensions(name):
        cmd("frame 2")
        image = cmd("screenshot " + name + ".png")
        return tuple(round(image[k] / image["scale"]) for k in ("width", "height"))

    def stored():
        with sqlite3.connect(home / "Grove.sqlite3") as db:
            return db.execute("SELECT width,height,maximized FROM main_window").fetchone()

    start(driver_size="")
    original = dimensions("initial")
    click("settings")
    cmd("resize 912 583")
    cmd("wait 375")
    click("cancel")
    first = dimensions("resized")
    assert first == (912, 583) and stored() == (*first, 0), (first, stored())
    stop()
    start(driver_size="")
    assert dimensions("after-restart") == first
    cmd("resize 943 610")
    cmd("resize 1018 624")
    cmd("wait 65")
    stop()
    assert stored() == (1018, 624, 0), stored()
    start(driver_size="")
    assert dimensions("after-immediate-quit") == (1018, 624)
    stop()
    with sqlite3.connect(home / "Grove.sqlite3") as db:
        db.execute("UPDATE main_window SET maximized=1")
    for i in range(3):
        start(driver_size="")
        zoomed = dimensions(f"maximized-{i}")
        assert zoomed[0] >= 1018 and zoomed[1] > 624, zoomed
        stop()
        assert stored() == (1018, 624, 1), stored()
    with sqlite3.connect(home / "Grove.sqlite3") as db:
        db.execute("UPDATE main_window SET width=-1, height=0")
    start(driver_size="")
    assert dimensions("after-invalid-size") == original
    stop()
    print("PASS main window size after settings cancel, restart, quick exit, zoom and invalid data", original, zoomed)


def search(s, n):
    click("search")
    key("cmd-a")
    if s:
        cmd("type " + s)
    else:
        key("backspace")
    label("count", str(n) + "/108")


def cfg():
    with sqlite3.connect(home / "Grove.sqlite3") as db:
        return json.loads(db.execute("select value from config").fetchone()[0])


def resumed_projects():
    settings = cfg()
    assert "recent" not in settings and "stars" not in settings
    return [m["last_project"] for m in settings["task_info"].values() if m.get("last_project")]


def write(value):
    key("cmd-a")
    cmd("type " + value)


def page(n):
    click("tab:" + str(n))


def task_navigation():
    """Exercise the same-task list, return point and main checkout visibility."""
    global home
    home = Path(tempfile.mkdtemp(prefix="navigation-", dir=out))
    start(root)
    click("surface:trees")
    label("count", "108/108")
    names = ["订单导出 · 导出接口", "订单导出 · 筛选面板", "订单导出 · 异步队列"]

    def positions():
        ys = []
        for title in names:
            matches = cmd(f'find label:"{title}" within=inspector')
            assert matches["count"] == 1, matches
            ys.append(matches["elements"][0]["bounds"]["y"])
        assert ys[0] < ys[1] < ys[2], ys

    previous = None
    for i in (0, 1, 1, 2, 0):
        # Re-selecting the same row must be a second single click, not
        # a double click (which intentionally launches the configured IDE).
        if previous == i:
            cmd("wait 600")
        positions()
        cmd(f'click label:"{names[i]}" within=inspector')
        label("detail-仓库", ["atlas-api", "atlas-console", "atlas-worker"][i])
        label("count", "108/108")
        previous = i
    click("settings", "tab:2")
    assert cmd("find id:pref:main")["count"] == 0
    cmd("move id:linked-tree-help")
    cmd("wait 700")
    label("linked-tree-tip", "Git 登记")
    shot("scan-help")
    cmd("move id:save")
    cmd("wait 400")
    assert cmd("find id:linked-tree-tip")["count"] == 0
    click("ws-mode:1", "save")
    assert not cfg()["linked"]
    stop()
    start()
    click("settings", "tab:2", "save")
    assert not cfg()["linked"]
    click("settings", "tab:2", "pref:reset", "save")
    assert cfg()["linked"]
    cmd("wait 500")
    label("count", "108/108")
    click("groups", "group:1")
    for _ in range(34):
        key("down")
    path = find("detail-路径")["label"]

    def row_y():
        return cmd('find label:"主题适配 · 对比度" within=worktrees')["elements"][0][
            "bounds"
        ]["y"]

    before = row_y()
    shot("long-list")
    click("same-task")
    label("same-task", "返回原列表")
    click("same-task")
    label("count", "108/108")
    label("detail-路径", path)
    assert abs(before - row_y()) < 1
    shot("long-return")
    stop()
    print("PASS same-task order, return and main checkouts")


def resume_projects():
    start(root)
    cmd("wait 950")
    stop()
    receiver = out / "Project probe"
    probe = out / "projects.txt"
    probe.unlink(missing_ok=True)
    if os.name == "nt":
        receiver = windows_probe(receiver, probe)
    else:
        receiver.write_text('#!/bin/sh\nprintf "%s\\n" "$1" >> ' + shlex.quote(str(probe)) + "\n")
        receiver.chmod(0o700)
    s = cfg()
    s["commands"]["Probe"] = {"program": str(receiver), "args": ["{path}"]}
    for k in ("Java", "Go", "Web"):
        s["mappings"][k] = "Probe"
    last = str(root / "Worktrees/atlas-api-export-orders")
    # Simulate the old config, then check the upgrade writes only task-level state.
    s["recent"] = {last: {"at": 111}}
    with sqlite3.connect(home / "Grove.sqlite3") as db:
        db.execute("update config set value=?", [json.dumps(s)])
    start()
    cmd("wait 1400")
    search("订单导出", 3)
    click("only-changed", "task-detail:0")
    label("count","3/108")
    click("resume-task")
    cmd("wait 700")
    assert probe.read_text().splitlines() == [last]
    assert any(info.get("last_project") == last for info in cfg()["task_info"].values())
    click("open-changed")
    cmd("wait 900")
    assert len(set(probe.read_text().splitlines()[1:])) == 3
    assert cfg()["recent"] == s["recent"]
    shot("resume")
    click("task-delivery")
    cmd("wait 400")
    click("target-branch")
    write("dev")
    click("check-local")
    cmd("wait 400")
    assert any(i["target"] == "dev" for i in cfg()["task_info"].values())
    find("copy-check")
    shot("delivery")
    click("task-overview")
    click("maintenance")
    cmd("wait 600")
    find("audit-clean")
    assert cmd("find id:cleanup-confirm")["count"] == 0
    shot("maintenance")
    click("task-overview")
    stop()
    print("PASS resume one project and open changed projects")


def session_links():
    a, b, c = [f"0000000{n}-1111-4222-8333-123456789abc" for n in range(1, 4)]
    codex_home.mkdir(exist_ok=True)
    dbpath = codex_home / "state_5.sqlite"
    cwd = str(root / "Worktrees/atlas-api-export-orders")
    assert Path(cwd).is_dir()
    with sqlite3.connect(dbpath) as db:
        db.execute("CREATE TABLE threads (id TEXT, cwd TEXT, name TEXT, updated_at INTEGER, archived INTEGER, source TEXT)")
        db.execute("INSERT INTO threads VALUES (?,?,?,1798311111,0,'vscode')", (a, cwd, "订单导出 · 接口实现"))
        db.execute("INSERT INTO threads VALUES (?,?,?,1798311112,0,'vscode')", (c, cwd + "-other", "同仓其他任务"))

    def selected():
        return next(iter(cfg()["sessions"].values()))

    def show_task():
        cmd("wait 1050")
        search("订单导出", 3)
        click("task-detail:0")
        cmd("wait 280")

    start(root)
    show_task()
    label("session-open:" + a, "接口实现")
    find("session-return")
    assert not cfg()["sessions"]
    shot("single")
    click("session-manage")
    label("session-accept:" + a, "固定")
    click("session-accept:" + a)
    assert selected()["saved"][0]["id"] == a
    click("session-unlink:" + a)
    assert a in selected()["ignored"]
    key("escape")
    stop()
    start()
    show_task()
    assert cmd("find id:session-return")["count"] == 0
    click("session-manage")
    label("session-accept:" + a, "重新关联")
    with sqlite3.connect(dbpath) as db:
        db.execute("INSERT INTO threads VALUES (?,?,?,1798311142,0,'cli')", (b, cwd, "订单导出 · 验证结果"))
    click("session-refresh")
    cmd("wait 280")
    find("session-accept:" + b)
    assert cmd("find id:session-accept:" + c)["count"] == 0
    shot("candidates")
    click("session-accept:" + a, "session-accept:" + b, "session-primary:" + b)
    assert [x["id"] for x in selected()["saved"]] == [b, a]
    click("form:session-name:" + b)
    write("联调复核")
    click("apply")
    assert selected()["saved"][0]["name"] == "联调复核"
    click("form:session-link")
    write("file:///tmp/ignore")
    click("apply")
    find("field-0")
    assert len(selected()["saved"]) == 2
    click("field-0")
    write("codex://threads/" + c)
    click("field-1")
    write("补充说明")
    shot("paste")
    click("apply")
    assert len(selected()["saved"]) == 3
    shot("manage")
    key("escape")
    click("settings", "tab:7", "pref:discover-sessions", "save")
    assert not cfg()["discover_sessions"]
    stop()
    start()
    show_task()
    label("session-open:" + b, "联调复核")
    label("session-open:" + c, "补充说明")
    click("session-manage", "session-unlink:" + b)
    assert selected()["saved"][0]["id"] == a
    key("escape")
    search("支付对账", 3)
    click("task-detail:0")
    assert cmd("find id:session-return")["count"] == 0
    stop()
    print("PASS automatic match, suppression, ambiguity, manual links, primary, alias, restart, scope")


def multi_ai():
    a, b = [f"0000000{n}-1111-4222-8333-123456789abc" for n in (1,2)]
    cwd = (root / "Worktrees/atlas-api-export-orders").resolve()
    encoded = "".join(c if c.isascii() and c.isalnum() else "-" for c in str(cwd))
    claude = out / "claude/projects" / encoded
    gemini = out / "gemini/.gemini/tmp/any-project"
    claude.mkdir(parents=True)
    (gemini / "chats").mkdir(parents=True)
    (claude / (a + ".jsonl")).write_text(json.dumps(dict(sessionId=a, cwd=str(cwd))))
    (gemini / ".project_root").write_text(str(cwd))
    (gemini / "chats/session-one.jsonl").write_text(json.dumps(dict(sessionId=a)))
    def get():
        return next(iter(cfg()["sessions"].values()))["saved"]
    start(root)
    cmd("wait 1100")
    search("订单导出", 3)
    click("task-detail:0")
    cmd("wait 350")
    label("session-manage","选择关联 · 2")
    click("session-manage")
    shot("providers")
    click("session-accept:claude@" + a,"session-accept:gemini@" + a)
    click("form:session-link","option:ai-client","popup:session-client:3")
    click("option:ai-root","popup:session-root:0","field-0")
    write(b)
    click("field-1")
    write("联调复核")
    shot("manual")
    click("apply")
    click("session-primary:agy@"+b)
    assert get()[0]["id"]=="agy@"+b and get()[0]["cwd"]
    shot("linked")
    key("escape")
    click("option:ai-target")
    find("popup:session-open:claude@"+a)
    shot("return")
    key("escape")
    click("session-terminals")
    find("session-terminal:2")
    shot("terminals")
    key("escape")
    click("settings","tab:7")
    shot("settings")
    click("option:claude-client","popup:pref:claude-client:1")
    click("pref:hook:0","pref:hook:1","cancel")
    assert not (out/"claude/settings.json").exists()
    click("settings","tab:7","pref:hook:0","pref:hook:1","save")
    assert cfg()["ai"]["hooks"]==[True,True] and not cfg()["ai"]["claude_desktop"]
    for p in (out/"claude/settings.json",out/"gemini/.gemini/settings.json"):
        c=json.loads(p.read_text())["hooks"]["SessionStart"][0]["hooks"][0]["command"]
        argv=shlex.split(c,comments=True)
        assert Path(argv[0]).resolve()==binary and argv[1]=="--session-hook"
        result=subprocess.run(c if os.name=="nt" else argv,shell=os.name=="nt",input=json.dumps(dict(hook_event_name="SessionStart",cwd=str(cwd),session_id=b)),text=True,timeout=5,check=True,capture_output=True,env=dict(os.environ,GROVE_HOME=str(home)))
        assert result.stdout.strip()=="{}"
    click("session-manage","session-refresh")
    cmd("wait 430")
    find("session-accept:claude@"+b)
    find("session-accept:gemini@"+b)
    shot("hooks")
    key("escape")
    click("settings","tab:7","pref:hook:0","pref:hook:1","save")
    assert json.loads((out/"claude/settings.json").read_text())=={}
    assert json.loads((out/"gemini/.gemini/settings.json").read_text())=={}
    stop()
    start()
    cmd("wait 1050")
    search("订单导出",3)
    click("task-detail:0")
    label("session-open:agy@"+b,"联调复核")
    assert len(get())==3
    stop()
    print("PASS multi-client discovery, manual worktree, primary, menu, terminals, settings, real hook subprocess and removal, restart")


def task_hub():
    start(root)
    cmd("wait 920")
    search("订单导出", 3)
    click("task-detail:0", "option:phase")
    phases = ["待开始", "进行中", "等待中", "已完成"]
    for index, title in enumerate(phases):
        label(f"popup:phase:{index}", title)
    assert cmd("find id:popup:phase:4")["count"] == 0
    shot("four-phases")
    click("popup:phase:3")
    label("option:phase", "已完成")
    assert cmd("find id:memo-2")["count"] == 0
    click("option:phases")
    for index, title in enumerate(["全部状态", *phases]):
        label(f"popup:phase-filter:{index}", title)
    assert cmd("find id:popup:phase-filter:5")["count"] == 0
    click("popup:phase-filter:4")
    label("count", "3/108")
    click("option:phases", "popup:phase-filter:0")
    stop()
    start()
    cmd("wait 900")
    search("订单导出", 3)
    click("task-detail:0")
    label("option:phase", "已完成")
    click("option:phase", "popup:phase:2")
    label("option:phase", "等待中")
    click("memo-0")
    write("安排接口复测")
    click("memo-2")
    write("等待测试环境")
    shot("tasks")
    assert any(i["next"] == "安排接口复测" and i["waiting"] == "等待测试环境" for i in cfg()["task_info"].values())
    assert cmd("find id:archive-task")["count"] == 0
    find("task-cleanup")
    click("task-delivery", "pending-acceptance")
    assert any(i["pending_acceptance"] and i["phase"] == 2 for i in cfg()["task_info"].values())
    shot("delivery-flag")
    stop()
    start()
    cmd("wait 900")
    search("待验收", 3)
    search("安排接口复测", 3)
    click("task-detail:0")
    label("option:phase", "等待中")
    click("task-delivery", "pending-acceptance", "task-overview")
    assert not any(i["pending_acceptance"] for i in cfg()["task_info"].values())
    label("option:phase", "等待中")
    click("groups", "iteration-groups:1")
    find("group-0")
    click("group-0", "group-0")
    click("groups", "iteration-groups:0")
    click("iteration-tab")
    shot("iterations")
    stop()
    print("PASS four task phases, filtering, delivery flag, notes, cleanup, grouping and restart")


def favorite_from_details(restart=False):
    assert cmd("find id:task-star:0")["count"] == 0
    cmd("click id:task-detail:0 right")
    assert cmd("find id:popup")["count"] == 0
    click("task-detail:0")
    label("detail-favorite", "收藏")
    click("detail-favorite")
    label("detail-favorite", "取消收藏")
    assert len(cfg()["task_stars"]) == 1 and "stars" not in cfg()
    click("tasks")
    assert cmd("find id:facet-star:export-orders")["count"] == 0
    if restart:
        shot("favorite")
        stop()
        start()
        cmd("wait 900")
    click("scope:5")
    label("count", "3/108")
    click("task-detail:0")
    label("detail-favorite", "取消收藏")
    click("detail-favorite")
    label("count", "0/108")
    assert not cfg()["task_stars"] and "stars" not in cfg()
    click("all-tasks", "repos")


def tests():
    start()
    label("count", "0/0")
    shot("empty")
    click("settings", "tab:2", "form:root")
    write(str(root))
    click("apply", "save")
    cmd("wait 730")
    assert cfg()["task_view"]
    find("task-fold:0")
    search("订单导出", 3)
    click("groups", "collapse-all")
    assert cmd("find id:open")["count"] == 0
    click("task-fold:0")
    label("detail-仓库", "atlas-api")
    label("task-detail:0", "改动 3")
    label("detail-改动", "未提交")
    favorite_from_details()
    search("订单导出 未提交", 3)
    search("订单导出 已提交", 0)
    search("订单导出 有改动", 3)
    search("订单导出 order-core", 1)
    label("task-detail:0", "1/3")
    click("same-task")
    label("count", "3/108")
    click("same-task")
    label("count", "1/108")
    click("surface:trees")
    label("count", "1/108")
    click("scope:0")
    label("scope:1", "待标注")
    label("scope:2", "分离 HEAD")
    for name in ("收藏的工作树", "最近打开"):
        assert cmd(f'find label:"{name}"')["count"] == 0
    assert cmd("find id:star")["count"] == 0
    click("settings", "tab:0")
    assert cmd("find id:pref:recent")["count"] == 0
    click("cancel", "sort")
    assert cmd("find id:sort:7")["count"] == 0
    key("escape")
    label("count", "108/108")
    assert cfg()["group"] == 0 and not cfg()["task_tab"]
    shot("main")
    assert find("group-0")["visible"]
    click("group-0")
    click("group-0")
    search("订单导出", 3)
    search("订单导出 order-core", 1)
    label("open", "IntelliJ IDEA")
    shot("stats")
    assert cmd("find id:modules")["count"] == 0
    click("actions")
    for action in (
        "open",
        "once",
        "reveal",
        "copy",
        "copy-branch",
        "same-task",
        "label",
    ):
        find("popup:" + action)
    assert cmd("find id:popup:pick")["count"] == 0
    assert cmd("find id:popup:star")["count"] == 0
    key("down")
    shot("detail-actions")
    key("escape")
    click("actions", "popup:label")
    find("repair")
    key("escape")
    click("crumbtask")
    label("count", "3/108")
    click("crumbrepo")
    label("count", "7/108")
    click("back", "back")
    label("count", "1/108")
    click("forward", "back", "path")
    shot("path")
    click("locate")
    click("task-id")
    label("count", "3/108")
    label("same-task", "返回原列表")
    click("same-task")
    label("count", "1/108")
    label("detail-仓库", "atlas-api")
    cmd('click label:"订单导出 · 筛选面板"')
    label("count", "3/108")
    label("detail-仓库", "atlas-console")
    shot("task-return")
    click("actions")
    label("popup:same-task", "返回原列表")
    click("popup:same-task")
    label("count", "1/108")
    label("detail-仓库", "atlas-api")
    click("home")
    search("订单导出 order-contract", 1)
    key("escape")
    key("space")
    assert not cfg()["task_stars"] and "stars" not in cfg()
    click("scope:1")
    label("count", "18/108")
    shot("untagged")
    click("scope:2")
    label("count", "7/108")
    click("scope:0")
    search("订单导出", 3)
    click("sort:0", "iterations", "iteration:2033.2.1.0")
    label("count", "3/108")
    click("languages", "lang:Go")
    label("count", "1/108")
    label("open", "GoLand")
    key("cmd-k")
    cmd("type 订单导出")
    label("choose:0", "2033.2.1.0")
    assert cmd("find id:choose:1")["count"] == 0
    key("escape")
    click("iterations", "iteration:", "languages", "lang:")
    search("音频降噪 滤波算法", 1)
    label("open", "CLion")
    search("订单导出 Web", 1)
    label("open", "WebStorm")
    click("once")
    cmd("type GoLand")
    shot("once")
    key("escape")
    click("actions")
    shot("context")
    key("escape")
    click("settings")
    shot("general")

    def dialog():
        return find("settings-dialog")["bounds"]

    initial_dialog = dialog()
    assert (initial_dialog["width"], initial_dialog["height"]) == (824, 650)
    for i in range(1, 7):
        page(i)
        assert dialog() == initial_dialog
        shot("settings-" + str(i))
    cmd("drag id:settings-right 1220 400")
    wide = dialog()
    assert wide["width"] > 824 and wide["height"] == 650
    cmd("drag id:settings-bottom 700 810")
    large = dialog()
    assert large["width"] == wide["width"] and large["height"] > 650
    for k in ("x", "y"):
        assert initial_dialog[k] == wide[k] == large[k]
    for i in range(8):
        page(i)
        assert dialog() == large
    click("cancel", "settings")
    assert dialog() == initial_dialog
    cmd("drag id:settings-right 1190 400")
    assert dialog()["width"] > 824
    click("save", "settings")
    assert dialog() == initial_dialog
    click("option:time")
    key("escape")
    assert dialog() == initial_dialog
    print("PASS 8 constant settings tabs, right/bottom resize and reset", flush=True)
    page(3)
    click("apps:lang:Web")
    assert dialog() == initial_dialog
    cmd("type cursor")
    click("use:Cursor", "save")
    label("open", "Cursor")
    repo = str(root / "Projects/atlas-console/.git")
    click("settings", "tab:3", "by-project", "repo-search")
    cmd("type atlas-console")
    click("apps:project:" + repo)
    cmd("type Visual Studio Code")
    click('use:"Visual Studio Code"', "save")
    label("open", "Visual Studio Code")
    search("登录保护 验证码", 1)
    label("open", "Visual Studio Code")
    search("支付对账 差额校验", 1)
    click("settings", "tab:4", "pref:prefix", "save")
    assert not cfg()["prefix"]
    label("detail-迭代", "—")
    click("period", "range:3")
    label("count", "0/108")
    stop()
    start()
    assert not cfg()["prefix"] and not cfg()["created"] and not cfg()["task_tab"]
    label("count", "108/108")
    search("支付对账 差额校验", 1)
    label("detail-迭代", "—")
    label("detail-分支", "2033.2.1.0/")
    search("订单导出 Web", 1)
    label("open", "Visual Studio Code")
    click("settings", "tab:4", "pref:reset", "tab:0", "pref:reset", "save")
    assert cfg()["prefix"] and cfg()["task_view"]
    click("surface:trees", "home")
    search("order-core", 7)
    key("cmd-k")
    cmd("type order-core")
    assert find("quick-count")["label"] == "7"
    key("escape")
    search("订单导出 order-core", 1)
    key("cmd-k")
    assert find("quick-count")["label"] == "108"
    assert cmd("find id:choose:100")["count"] == 0
    for _ in range(25):
        key("down")
    cmd("frame 2")
    assert find("choose:25")["visible"]
    shot("quick-scroll")
    cmd("type 订单导出 order-core")
    assert find("quick-count")["label"] == "1"
    label("choose:0", "atlas-api")
    shot("quick")
    key("escape")
    click("home", "groups", "group:2")
    assert cfg()["group"] == 2
    click("groups", "group:3")
    assert cfg()["group"] == 3
    click("groups", "group:1")
    shot("flat")
    click("sort")
    shot("sort")
    cmd("click id:sort:1 within=sheet-content")
    assert cfg()["sort"] == 1
    click("sort")
    cmd("click id:sort:5 within=sheet-content")
    cmd("resize 822 863")
    cmd("wait 100")
    initial = cfg()
    left = find("resize-0")["bounds"]["x"]
    cmd("drag id:resize-0 128 90")
    assert find("resize-0")["bounds"]["x"] > left + 12
    click("info")
    shot("narrow")
    cmd("wait 550")
    click("resize-0")
    before = find("resize-0")["bounds"]["x"]
    key("left")
    assert abs(find("resize-0")["bounds"]["x"] - before + 4) <= 1
    cmd("wait 550")
    click("resize-0", "resize-0")
    assert cfg()["widths"][:2] == initial["widths"][:2]
    cmd("wait 550")
    before = find("resize-0")["bounds"]["x"]
    cmd(f"drag id:resize-0 {int(before + 19)} 90")
    assert find("resize-0")["bounds"]["x"] > before + 10
    width = cfg()["widths"]
    assert (cfg()["sort"], cfg()["desc"]) == (initial["sort"], initial["desc"])
    click("info")
    click("crumbs")
    shot("crumbs")
    key("escape")
    cmd("resize 1440 850")
    cmd("wait 100")
    click("settings", "tab:1", "theme:松林", "form:color:7")
    write("#3254AA")
    click("apply", "cancel")
    assert cfg()["theme"] == "跟随系统"
    click("settings", "tab:1", "theme:松林", "form:color:7")
    write("#3254AA")
    click("apply", "save")
    assert cfg()["colors"]["松林"]["selection"] == "#3254AA"
    assert len(cfg()["themes"]) == 2
    shot("pine")
    click("errors")
    shot("warnings")
    key("escape")
    for i in range(5):
        click("settings", "tab:1", "pref:zoom:" + str(i), "save")
        assert cfg()["zoom"] == [90, 100, 110, 125, 150][i]
    click("settings", "tab:1", "pref:zoom:1", "save")
    click("period", "range:1")
    shot("week")
    click("period", "basis:1", "period", "range:2")
    shot("month")
    click("period", "form:date")
    write("2026-12-23")
    click("field-1")
    write("2026-12-25")
    click("apply")
    label("count", "20/108")
    click("iterations", "iteration:2033.2.1.0", "languages", "lang:Go")
    label("count", "2/108")
    click("languages", "lang:", "iterations", "iteration:")
    label("count", "20/108")
    click("period", "basis:0")
    label("count", "24/108")
    click("period", "basis:1", "period", "range:3")
    label("count", "0/108")
    key("cmd-k")
    assert find("quick-count")["label"] == "0"
    key("enter")
    assert not resumed_projects()
    key("escape")
    click("tasks", "side-filter")
    cmd("type 订单导出")
    click("facet:export-orders")
    label("count", "3/108")
    search("not-an-existing-task", 0)
    key("enter")
    assert not resumed_projects()
    stop()
    start()
    label("count", "108/108")
    s = cfg()
    assert s["created"] and s["group"] == 1 and s["task_tab"] and s["widths"] == width
    assert s["theme"] == "松林" and s["colors"]["松林"]["selection"] == "#3254AA"
    click("repos", "side-filter")
    cmd("type atlas-api")
    click("facet:" + str(root / "Projects/atlas-api/.git"))
    label("count", "7/108")
    stop()
    start()
    assert not cfg()["task_tab"]
    label("count", "108/108")
    assert not find("side-filter").get("value")
    click("help")
    shot("help")
    click("about")
    manifest = (Path(__file__).resolve().parents[1] / "Cargo.toml").read_text()
    label("copy-version", manifest.split('version = "', 1)[1].split('"', 1)[0])
    shot("about")
    key("escape")
    click("settings", "pref:reset", "save")
    assert cfg()["group"] == 0 and cfg()["task_view"]
    click("surface:trees")
    click("settings", "tab:1", "theme:瓷白", "save")
    shot("light")
    check_open()
    compact()
    for w, h in [
        (1204, 673),
        (1440, 820),
        (1470, 876),
        (1710, 1027),
        (1512, 902),
        (1728, 1037),
        (1920, 1000),
        (2560, 1360),
        (3840, 2080),
        (735, 600),
    ]:
        cmd(f"resize {w} {h}")
        cmd("frame 2")
        label("count", "108/108")
        shot(f"size-{w}-{h}")
    stop()
    print("PASS native UI", len(list(out.glob("*.png"))), "screenshots", flush=True)


def in_window(k, w, h):
    info = find(k)
    box = info["bounds"]
    assert info["visible"] and box["width"] > 0 and box["height"] > 0, info
    assert (
        box["x"] >= 0
        and box["y"] >= 0
        and box["x"] + box["width"] <= w + 1
        and box["y"] + box["height"] <= h + 1
    ), info


def compact():

    for i in range(5):
        cmd("resize 1440 850")
        click("settings", "tab:1", "pref:zoom:" + str(i), "save")
        for w, h in [
            (530, 430),
            (822, 650),
            (1204, 673),
            (1512, 902),
            (1920, 1000),
            (2560, 1360),
        ]:
            cmd(f"resize {w} {h}")
            cmd("frame 2")
            for k in ["settings", "sort", "help", "sort:0", "sort:1", "sort:5"]:
                in_window(k, w, h)
            click("settings")
            in_window("save", w, h)
            click("cancel")
            if w == 530:
                click("info")
                for k in ["open", "copy", "once", "reveal"]:
                    in_window(k, w, h)
                if i == 4:
                    shot("compact-details")
                    key("escape")
                    assert cmd("find id:copy")["count"] == 0
                    click("side")
                    in_window("scope:0", w, h)
                    shot("compact-side")
                    key("escape")
                else:
                    click("info")
        stop()
        start()
        assert cfg()["zoom"] == [90, 100, 110, 125, 150][i]
        label("count", "108/108")
    click("settings", "tab:1", "pref:zoom:1", "save")
    print("PASS 30 window/zoom combinations", flush=True)


def recovery():
    # Work only on new disposable repositories. Never change the snapshot or a user repo.
    global home
    home = Path(tempfile.mkdtemp(prefix="recovery-", dir=out))
    folder = home / "中文 空格目录"
    folder.mkdir()
    one = folder / "alpha"
    two = folder / "beta"
    branch = "2027.0.4.1/feat/feature"
    for path in (one, two):
        subprocess.run(["git", "init", "-q", "-b", branch, path], check=True)
        (path / "go.mod").write_text("module example.com/test")
    f = one / ".git/worktree-label.json"
    data = dict(
        version=1,
        name="工作树补标",
        purpose="演练",
        features=["检索"],
        ref="refs/heads/" + branch,
        iteration="Sprint 12",
    )
    start(folder)
    # With only unassigned trees the empty-state CTA and the top switch
    # should work independently, even once the task view has no rows.
    find("surface:trees")
    click("surface:empty-trees")
    cmd("frame 2")
    label("count", "2/2")

    def choose():
        click("search")
        write("alpha")
        label("count", "1/2")

    def rescan():
        key("cmd-r")
        cmd("wait 500")

    choose()
    label("detail-标签", "未标注")
    label("detail-迭代", "2027.0.4.1")
    for content, state in [
        ("{", "格式错误"),
        ('{"version": 2}', "版本不支持"),
        (json.dumps(dict(data, ref="refs/heads/old")), "待复核"),
    ]:
        f.write_text(content)
        rescan()
        label("detail-标签", state)
    click("stale")
    shot("stale")
    key("escape")
    click("search")
    write("工作树补标")
    label("count", "0/2")
    f.write_text(json.dumps(data, ensure_ascii=False))
    rescan()
    label("count", "1/2")
    label("detail-迭代", "Sprint 12")
    click("settings", "tab:4", "pref:prefix", "save")
    label("detail-迭代", "Sprint 12")
    click("groups", "group:3", "iterations", 'iteration:"Sprint 12"')
    label("count", "1/2")
    click("home")
    choose()
    # chmod cannot block directory reads on Windows. Make the selected root
    # temporarily unavailable there, then restore it for the same retry path.
    if os.name == "nt":
        two.rename(home / "hidden-beta")
        (two / ".git").mkdir(parents=True)
    else:
        two.chmod(0)
    try:
        rescan()
        label("errors", "项提示")
        label("count", "1/2")
        click("errors")
        shot("permission")
    finally:
        if os.name == "nt":
            (two / ".git").rmdir()
            two.rmdir()
            (home / "hidden-beta").rename(two)
        else:
            two.chmod(0o700)
    click("retry")
    # Restoring permissions also triggers the file watcher. Its successful
    # incremental refresh can replace the completed full-scan status.
    for _ in range(50):
        cmd("wait 100")
        status = find("errors")["label"]
        if status.startswith(("扫描完成", "增量更新完成")):
            break
    else:
        raise AssertionError(status)
    click("search")
    write("beta")
    label("count", "1/2")
    label("detail-路径", str(two))
    label("detail-分支", branch)
    label("detail-迭代", "未标明")  # Prefix fallback was disabled above.
    choose()
    moved = home / "moved"
    one.rename(moved)
    try:
        click("open")
        cmd("wait 500")
        find("popup:label")
        assert not resumed_projects()
        shot("moved")
        key("escape")
    finally:
        moved.rename(one)
    rescan()
    label("count", "1/2")
    web = one / "web"
    web.mkdir()
    (web / "package.json").write_text('{"dependencies":{"vue":"3"}}')
    rescan()
    label("open", "GoLand")
    click("scope:2")
    label("count", "0/2")
    earlier = one / "api"
    earlier.mkdir()
    (earlier / "pom.xml").write_text("<project/>")
    rescan()
    click("back")
    label("count", "1/2")
    label("open", "GoLand")
    click("search")
    write("web/")
    label("count", "0/2")
    assert not resumed_projects()
    stop()
    print("PASS recovery")


def check_open():
    # Test command-line launch using a local argv receiver. No IDE preferences are changed.
    receiver = out / "path probe"
    probe = out / "received.txt"
    probe.unlink(missing_ok=True)
    if os.name == "nt":
        receiver = windows_probe(receiver, probe)
    else:
        receiver.write_text(
            '#!/bin/sh\nprintf "%s\\n" "$@" >> ' + shlex.quote(str(probe)) + "\n"
        )
        receiver.chmod(0o700)

    def receipt(count):
        deadline = time.monotonic() + 8
        while time.monotonic() < deadline:
            if (
                probe.is_file()
                and len(probe.read_text().splitlines()) == count
                and resumed_projects()
            ):
                # The receiver writes before the launcher finishes its exit-status
                # check. Let Grove clear the double-launch guard before the next case.
                cmd("wait 200")
                return probe.read_text().splitlines()
            cmd("wait 100")
        raise AssertionError("CLI receiver did not report the expected arguments")

    click("settings", "tab:3", "form:command")
    write("ArgvProbe")
    click("field-1")
    write(str(receiver))
    click("field-2")
    write('["--project", "{path}"]')
    click("apply", "save")
    search("订单导出 导出接口", 1)
    click("once")
    cmd("type ArgvProbe")
    click("use:ArgvProbe")
    assert receipt(2) == [
        "--project",
        str(root / "Worktrees/atlas-api-export-orders"),
    ]
    label("open", "IntelliJ IDEA")
    assert resumed_projects() == [str(root / "Worktrees/atlas-api-export-orders")]
    click("scope:6")
    label("count", "3/108")
    click("scope:0")
    search("订单导出 导出接口", 1)
    cmd('click label:"订单导出 · 导出接口" within=worktrees right')
    find("popup:label")
    key("escape")
    click("settings", "tab:3", "apps:lang:Java", "use:ArgvProbe", "save")
    click("actions", "popup:open")
    expected = str(root / "Worktrees/atlas-api-export-orders")
    assert receipt(4)[-1] == expected
    key("cmd-k")
    cmd("type order-core 导出接口")
    key("enter")
    assert receipt(6)[-1] == expected
    click("scope:0")
    search("订单导出 导出接口", 1)
    click("open")
    assert receipt(8)[-1] == expected
    cmd("wait 600")
    cmd('click label:"订单导出 · 导出接口" within=inspector count=2')
    assert receipt(10)[-2:] == ["--project", expected]
    click("settings", "tab:3", "apps:lang:Java", "use:", "save")
    click("scope:0")
    click("settings", "tab:2", "ws-more:0", "form:alias:0")
    write("样本目录")
    click("apply", "save")
    cmd("wait 600")
    assert cfg()["roots"][0]["alias"] == "样本目录"
    click("settings", "tab:3", "form:rule")
    write(".rs")
    click("field-1")
    write("Rust")
    click("apply", "save")
    cmd("wait 440")
    assert cfg()["rules"][".rs"] == "Rust"
    click("settings", "tab:2", "ws-more:0", "remove:0", "cancel")
    assert len(cfg()["roots"]) == 1
    click("home")
    key("cmd-r")
    cmd("wait 500")
    label("count", "108/108")
    click("settings", "tab:1", "theme:瓷白", "save")


def real_ides(webstorm):
    # Only the opt-in macOS run starts vendor applications. The Windows
    # variant checks each actual child process's argv using one isolated exe.
    import random

    if webstorm is not None:
        assert webstorm.name == "WebStorm.app" and webstorm.is_dir()
        start(root)
        click("settings", "tab:3", "apps:lang:Web")
        write(str(webstorm.resolve()))
        click("local-app", "save")
        stop()
    else:
        assert os.name == "nt"
        start(root)
        cmd("wait 1300")
        stop()
        proof = out / "ide.txt"
        receiver = windows_probe(out / "IDE 测试 & 接收", proof)
        prefs = cfg()
        for app in ["IntelliJ IDEA", "GoLand", "WebStorm", "CLion"]:
            prefs["commands"][app] = {"program": str(receiver), "args": [app, "{path}"]}
        with sqlite3.connect(home / "Grove.sqlite3") as db:
            db.execute("UPDATE config SET value=?", [json.dumps(prefs)])
    cases = [
        ("订单导出 导出接口", "IntelliJ IDEA", "atlas-api-export-orders"),
        ("支付对账 差额校验", "IntelliJ IDEA", "atlas-api-reconcile"),
        ("订单导出 Go", "GoLand", "atlas-worker-export-orders"),
        ("订单导出 Web", "WebStorm", "atlas-console-export-orders"),
        ("音频降噪 滤波算法", "CLion", "audio-engine-denoise"),
    ]
    random.shuffle(cases)
    for phrase, app, suffix in cases:
        t0 = time.monotonic()
        start()
        search(phrase, 1)
        label("open", app)
        label("detail-路径", suffix)
        key("enter")
        while time.monotonic() - t0 < 10:
            if any(Path(p).name == suffix for p in resumed_projects()):
                break
            cmd("wait 100")
        else:
            raise AssertionError(phrase)
        if webstorm is None:
            inventory = json.loads((root.parent / "roots.json").read_text())
            expected, = [p for p in inventory if Path(p).name == suffix]
            received = proof.read_text().splitlines()[-2:]
            assert received == [app, expected], (received, app, expected)
        print(f"{app}: {suffix} {time.monotonic() - t0:.3f}s", flush=True)
        stop()
    print("PASS five launches, native argv verified" if webstorm is None else
          "PASS five launches. Confirm receipt in each IDE separately.")


def edit_iterations():
    # All writes stay within this disposable test directory, including the simulated AI writer.
    base = Path(tempfile.mkdtemp(prefix="iteration-", dir=out)).resolve()
    workspace = base / "workspace"
    roots = [workspace / "runs/issue" / name for name in ("alpha", "beta", "gamma")]

    def git(path, *args):
        return subprocess.check_output(
            ["git", "-c", "user.name=QA", "-c", "user.email=qa@example.invalid",
             "-c", "commit.gpgsign=false", *args], text=True, cwd=path,
            stderr=subprocess.PIPE).strip()

    def checkouts():
        return [(git(p, "symbolic-ref", "HEAD"), git(p, "rev-parse", "HEAD"),
                 git(p, "status", "--porcelain")) for p in roots]

    def read(i):
        p = labels[i]
        return json.loads(p.read_text()) if p.exists() else {}

    def values():
        return [read(i).get("iteration") for i in range(3)]

    def editor(action):
        click(action)
        cmd("wait 400")
        find("iteration-status")

    def change(v):
        click("field-0")
        write(v)
        cmd("wait 120")

    def save():
        click("iteration-save")
        cmd("wait 800")

    labels = []
    for n, path in enumerate(roots):
        path.mkdir(parents=True)
        git(path, "init", "-b", "2033.2.1.0/feat/sample")
        git(path, "commit", "--allow-empty", "-m", "fixture")
        lab = Path(git(path, "rev-parse", "--absolute-git-dir")) / "worktree-label.json"
        assert lab.is_relative_to(base)
        labels.append(lab)
        if n < 2:
            lab.write_text(json.dumps(dict(version=1, name=["导出接口","筛选面板"][n],
                purpose="构建订单导出功能", features=["订单"], taskId="issue", taskName="订单导出",
                iteration=["2033.2.1.0","2033.2.2.0"][n], extension={"preserve":n},
                ref=git(path, "symbolic-ref", "HEAD")), ensure_ascii=False))
    original = checkouts()
    start(workspace)
    cmd("wait 600")
    click("search")
    write("alpha")
    click("task-detail:0")
    shot("task")
    editor("edit-task-iteration")
    change("2034.0.0.0")
    label("iteration-status", "将修改 3")
    click("iteration-row:1")
    label("iteration-status", "将修改 2")
    shot("batch")
    click("escape")
    assert values() == ["2033.2.1.0", "2033.2.2.0", None]
    editor("edit-task-iteration")
    change("2034.0.0.0")
    click("iteration-row:1")
    save()
    assert values() == ["2034.0.0.0","2033.2.2.0","2034.0.0.0"], values()
    assert set(read(2)) == {"version","ref","iteration"}
    click("surface:trees")
    label("detail-仓库","alpha")
    label("detail-迭代","2034.0.0.0")
    shot("tree")
    editor("edit-tree-iteration")
    click("iteration-clear")
    shot("clear")
    save()
    assert values()==[None,"2033.2.2.0","2034.0.0.0"], values()
    label("detail-迭代","分支前缀")
    editor("edit-tree-iteration")
    click("option:iteration-value","popup:iteration-pick:1")
    save()
    assert values()==["2034.0.0.0","2033.2.2.0","2034.0.0.0"], values()
    editor("edit-tree-iteration")
    change("2035.0.0.0")
    click("iteration-sync")
    label("iteration-status", "将修改 3")
    newer = read(1)
    newer.update(iteration="2036.0.0.0", added="其他工具的更新")
    labels[1].write_text(json.dumps(newer, ensure_ascii=False))
    save()
    shot("conflict")
    assert values()==["2035.0.0.0","2036.0.0.0","2035.0.0.0"], values()
    label("iteration-status","1 棵需核对")
    click("iteration-retry")
    cmd("wait 470")
    label("iteration-state:1","2036.0.0.0")
    save()
    assert values()==["2035.0.0.0"]*3
    assert read(1)["added"]=="其他工具的更新" and read(0)["extension"]=={"preserve":0}
    assert original == checkouts()
    stop()
    start()
    cmd("wait 650")
    label("detail-迭代", "2035.0.0.0")
    click("surface:tasks", "task-detail:0")
    label("edit-task-iteration","2035.0.0.0")
    shot("saved")
    stop()
    print("PASS task selection across filters, cancel, private minimal label, clear, "
          "prefix fallback, dropdown, concurrent writer, retry, stable refs and restart")


def workspace_scan():
    global codex_home
    # Two tools use a shared Git worktree and a completely independent clone.
    base = Path(tempfile.mkdtemp(prefix="workspace-", dir=out)).resolve()
    primary, linked = base / "repo", base / "outside"
    provider = base / "provider"
    extra = provider / "worktrees"
    nested = linked / "runs/issue/api"
    # start() always injects this isolated path into the child environment.
    codex_home = provider

    def git(cwd, *args):
        return subprocess.check_output(
            ["git", "-c", "user.name=QA", "-c", "user.email=qa@example.invalid",
             "-c", "commit.gpgsign=false", *args], cwd=cwd, text=True,
            stderr=subprocess.PIPE).strip()

    def init(p):
        p.mkdir(parents=True)
        git(p, "init", "-b", "main")
        git(p, "commit", "--allow-empty", "-m", "test")

    def wait_for(n, task=None):
        for _ in range(60):
            cmd("wait 250")
            with sqlite3.connect(home / "Grove.sqlite3") as db:
                rows = [json.loads(v[0]) for v in db.execute("select value from tree_cache")]
            if len(rows) == n and (not task or any(t["task"] == task for t in rows)):
                label("count", f"{n}/{n}")
                return
        raise AssertionError((n, task, [(t["path"], t["task"]) for t in rows]))

    def preview(n):
        for _ in range(40):
            cmd("wait 150")
            if f"· {n} 棵工作树" in find("scan-count")["label"]:
                return
        raise AssertionError((n, find("scan-count")))

    init(primary)
    init(extra / "detached-copy")
    start(primary)
    click("surface:trees")
    wait_for(1)
    cmd("wait 900")
    git(primary, "worktree", "add", "-b", "task/issue", str(linked))
    wait_for(2)
    cmd("wait 900")
    init(nested)
    wait_for(3)
    lab = Path(git(nested, "rev-parse", "--absolute-git-dir")) / "worktree-label.json"
    lab.write_text(json.dumps(dict(version=1, name="API", purpose="Implement API",
                                   features=["api"], taskId="qa-42", taskName="QA",
                                   ref="refs/heads/main")))
    wait_for(3, "qa-42")
    click("settings", "tab:2", "ws-detail:2")
    shot("sources")
    click("ws-detail", "ws-mode:1")
    preview(1)
    click("ws-mode:0", "ws-advanced", "option:nested-depth", "popup:pref:nested-depth:0")
    preview(2)
    click("option:nested-depth", "popup:pref:nested-depth:1")
    preview(3)
    click("form:exclude")
    write(str(nested))
    click("apply")
    preview(2)
    click("ws-unexclude:0", "ws-advanced", "ws-discover", "ws-suggest:0")
    preview(4)
    click("ws-more:1", "ws-pause:1")
    preview(3)
    click("ws-pause:1")
    preview(4)
    shot("extra")
    click("cancel")
    assert len(cfg()["roots"]) == 1
    click("settings", "tab:2", "form:extra")
    write(str(extra))
    click("apply")
    preview(4)
    click("pref:automatic", "save")
    wait_for(4)
    assert not cfg()["automatic"] and cfg()["roots"][1]["owner"] == str(primary)
    init(extra / "new")
    cmd("wait 2800")
    label("count", "4/4")
    key("cmd-r")
    wait_for(5)
    click("settings", "tab:2", "pref:automatic", "save")
    cmd("wait 1400")
    git(primary, "worktree", "remove", "--force", str(linked))
    wait_for(3)
    stop()
    print("PASS filesystem events, nested registration, labels, depth, discovery, pause, "
          "exclude, preview/cancel, persisted extra root, manual refresh and removal")


def batch_cleanup():
    sandbox = Path(tempfile.mkdtemp(prefix="batch-",dir=root.parent))
    workspace = sandbox / "Workspace"
    workspace.mkdir()
    base = sandbox / "atlas"

    def git(*args, cwd=base, old=False):
        env = dict(os.environ)
        if old:
            date = f"@{int(time.time()-60*86400)} +0800"
            env.update(GIT_AUTHOR_DATE=date, GIT_COMMITTER_DATE=date)
        return subprocess.check_output(["git", "-c", "user.name=QA", "-c", "user.email=qa@example.invalid",
            "-c", "commit.gpgsign=false", "-c", "core.hooksPath=/dev/null", *args],
            cwd=cwd, env=env, stderr=subprocess.PIPE, text=True).strip()

    git("init", "-b", "main", "atlas", cwd=sandbox)
    (base / "readme").write_text("a" * 8192)
    git("add", ".")
    git("commit", "-m", "base", old=True)
    git("branch", "3.9/dev")
    git("branch", "3.10/dev")
    originals = [
        ("api", "订单导出", "3.9"), ("jobs", "订单导出", "3.9"),
        ("console", "支付对账", "3.9"), ("latest", "订单查询", "3.10"),
        ("unknown", "问题定位", ""), ("free", "", "3.9"), ("active", "登录保护", "3.9"),
    ]
    for name, task, version in originals:
        work = workspace / name
        if name == "active":
            git("commit", "--allow-empty", "-m", "today")
        git("worktree", "add", "-b", f"feat/{name}", str(work))
        folder = Path(git("rev-parse", "--absolute-git-dir", cwd=work))
        data = dict(version=1, name=name, purpose="批量清理验证", features=["测试"], ref=f"refs/heads/feat/{name}")
        if task:
            data.update(taskId=task, taskName=task)
        if version:
            data.update(iteration=version)
        (folder / "worktree-label.json").write_text(json.dumps(data,ensure_ascii=False))
    git("clone", "--bare", "atlas", "origin.git", cwd=sandbox)
    git("remote", "add", "origin", str(sandbox / "origin.git"))
    start(workspace)
    cmd("wait 900")
    assert cmd("find id:batch-item:0")["count"]==0
    shot("normal")
    click("batch-start")
    label("batch-count", "已选 0 个任务")
    click("batch-recommend")
    label("batch-count", "已选 2 个任务 · 3 棵工作树")
    shot("task-batch")
    cmd("resize 530 430")
    cmd("frame 2")
    for key_id in ["batch-exit", "batch-recommend", "batch-review", "batch-all", "batch-item:0"]:
        in_window(key_id, 530, 430)
    shot("narrow")
    cmd("resize 1440 850")
    click("batch-all")
    label("batch-count", "已选 5 个任务")
    click("batch-all", "batch-item:0")
    label("batch-count", "已选 1 个任务")
    key("escape")
    assert cmd("find id:batch-item:0")["count"]==0
    click("surface:trees","batch-start","batch-recommend")
    label("batch-count", "已选 4 棵工作树")
    shot("tree-batch")
    click("batch-review")
    cmd("wait 700")
    label("cleanup-status", "已选 4 棵")
    click("cleanup-close")
    label("batch-count", "已选 4 棵工作树")
    click("batch-exit","surface:tasks","batch-start","batch-recommend","batch-review")
    cmd("wait 700")
    label("cleanup-status", "已选 3 棵")
    shot("task-preview")
    click("cleanup-review")
    shot("batch-confirm")
    cmd("resize 530 430")
    cmd("frame 2")
    for key_id in ["cleanup-back","cleanup-confirm","cleanup-close"]:
        in_window(key_id,530,430)
    shot("narrow-confirm")
    cmd("resize 1440 850")
    assert all((workspace / name).exists() for name, _, _ in originals)
    click("cleanup-confirm")
    cmd("wait 1250")
    label("cleanup-result", "已清理 3 棵")
    click("cleanup-close")
    assert {p.name for p in workspace.iterdir()} == {"latest","unknown","free","active"}
    click("surface:trees","batch-start","batch-recommend")
    label("batch-count","已选 1 棵工作树")
    click("batch-review")
    cmd("wait 700")
    click("cleanup-review","cleanup-confirm")
    cmd("wait 1200")
    label("cleanup-result", "已清理 1 棵")
    assert {p.name for p in workspace.iterdir()} == {"latest","unknown","active"}
    assert len(git("worktree","list","--porcelain").split("worktree "))==5
    for name,_,_ in originals:
        git("show-ref","--verify",f"refs/heads/feat/{name}")
    stop()
    print("PASS task and tree mode, old age and latest exclusion, unassigned, manual selection, cancel, confirmation and retained branches")


def safe_maintenance():
    # Use an entirely disposable worktree and a filesystem remote, never the user's roots.
    sandbox = Path(tempfile.mkdtemp(prefix="task-check-", dir=root.parent))
    workspace = sandbox / "workspace"
    workspace.mkdir()
    trees = []

    def git(*args, cwd=sandbox):
        return subprocess.check_output(
            ["git", "-c", "user.name=QA", "-c", "user.email=qa@example.invalid",
             "-c", "commit.gpgsign=false", "-c", "core.hooksPath=/dev/null", *args],
            cwd=cwd, stderr=subprocess.PIPE, text=True).strip()

    def wait_label(name, expected):
        for _ in range(60):
            cmd("wait 150")
            if cmd("find id:" + name)["count"] and expected in find(name)["label"]:
                return
        raise AssertionError((name, expected))

    for i, name in enumerate(["atlas-api", "billing", "console", "worker"]):
        base = sandbox / name
        work = workspace / (name + " 订单")
        trees.append(work)
        git("init", "-b", "main", name)
        (base / "readme").write_text("demo")
        (base / ".gitignore").write_text("build/\n")
        git("add", ".", cwd=base)
        git("commit", "-m", "initial", cwd=base)
        mode = ["--detach"] if i == 1 else ["-b", "feat/export"]
        git("worktree", "add", *mode, str(work), cwd=base)
        git("clone", "--bare", name, name + ".git")
        git("remote", "add", "origin", str(sandbox / (name + ".git")), cwd=base)
        ref = git("rev-parse", "HEAD", cwd=work) if i == 1 else "refs/heads/feat/export"
        label_path = Path(git("rev-parse", "--absolute-git-dir", cwd=work)) / "worktree-label.json"
        label_path.write_text(json.dumps(dict(version=1, taskId="qa-export", taskName="订单导出",
            name=name, purpose="检查工作树清理", features=["导出"], ref=ref)))
    (trees[3] / "build").mkdir()
    cache = trees[3] / "build" / "local.cfg"
    cache.write_text("keep")
    start(workspace)
    cmd("wait 700")
    click("search")
    write("atlas-api")
    label("count", "1/8")
    click("task-detail:0", "memo-1")
    write("清理复查")
    click("task-cleanup")
    wait_label("cleanup-status", "已选 3 棵")
    shot("cleanup")
    assert cmd("find id:cleanup-item:3")["count"] == 0
    click("cleanup-all")
    assert cmd("find id:cleanup-review")["count"] == 0
    click("cleanup-all", "cleanup-item:2", "cleanup-review")
    label("cleanup-confirm", "确认移除 2 棵")
    assert cmd("find id:cleanup-path:2")["count"] == 0
    key("enter")
    shot("confirm")
    click("cleanup-back")
    label("cleanup-status", "已选 2 棵")
    click("cleanup-review", "cleanup-close")
    assert all(t.is_dir() for t in trees)
    click("search")
    key("cmd-a")
    key("backspace")
    click("task-detail:0", "maintenance", "audit-clean")
    wait_label("cleanup-status", "已选 3 棵")
    click("cleanup-item:2", "cleanup-review")
    (trees[0] / "note").write_text("new file")
    click("cleanup-confirm")
    wait_label("cleanup-result", "已清理 1 棵 · 未移除 1 棵 · 未选择 2 棵")
    shot("partial")
    assert (trees[0] / "note").read_text() == "new file" and not trees[1].exists()
    assert trees[2].is_dir() and cache.read_text() == "keep"
    (trees[0] / "note").unlink()
    cache.unlink()
    cache.parent.rmdir()
    cmd("wait 800")
    click("cleanup-recheck")
    wait_label("cleanup-status", "已选 3 棵")
    click("cleanup-review", "cleanup-confirm")
    wait_label("cleanup-result", "已清理 3 棵")
    shot("done")
    click("cleanup-close")
    cmd("wait 900")
    assert not any(t.exists() for t in trees)
    for repo in ["atlas-api", "console", "worker"]:
        git("show-ref", "--verify", "refs/heads/feat/export", cwd=sandbox / repo)
        assert (sandbox / repo / "readme").is_file()
    stop()
    start()
    click("scope:7", "search")
    write("清理复查")
    click("task-detail:0")
    shot("history")
    find("memo-1")
    assert len(next(iter(cfg()["history"].values()))["removed"]) == 4
    stop()
    print("PASS task cleanup selection across filters, cancel, recheck, partial failure, detached, branches and history")


try:
    if "--favorites" in sys.argv:
        start(root)
        cmd("wait 900")
        search("订单导出", 3)
        favorite_from_details(restart=True)
        stop()
        print("PASS favorite from task details, restart, unfavorite, no row stars or context menu")
    elif "--iteration" in sys.argv:
        edit_iterations()
    elif "--workspace" in sys.argv:
        workspace_scan()
    elif "--care" in sys.argv:
        safe_maintenance()
    elif "--batch" in sys.argv:
        batch_cleanup()
    elif "--window" in sys.argv:
        window_memory()
    elif "--shortcuts" in sys.argv:
        shortcut_preferences()
    elif "--task-toggle" in sys.argv:
        task_toggle()
    elif "--resume" in sys.argv:
        resume_projects()
    elif "--sessions" in sys.argv:
        session_links()
    elif "--multi-ai" in sys.argv:
        multi_ai()
    elif "--hub" in sys.argv:
        task_hub()
    elif "--compact-only" in sys.argv:
        start(root)
        click("surface:trees")
        compact()
        stop()
    elif "--navigation-only" in sys.argv:
        task_navigation()
    elif "--real-ides" in sys.argv:
        real_ides(Path(sys.argv[sys.argv.index("--real-ides") + 1]))
    elif "--windows-ides" in sys.argv:
        real_ides(None)
    elif "--recovery-only" in sys.argv:
        recovery()
    elif "--launch-only" in sys.argv:
        start(root)
        click("surface:trees")
        check_open()
        stop()
        print("PASS launch")
    else:
        tests()
        recovery()
        task_navigation()
finally:
    if "proc" in globals() and proc.poll() is None:
        proc.stdin.close()
        try:
            proc.wait(timeout=12)
        except subprocess.TimeoutExpired:
            proc.kill()
            proc.wait(timeout=5)
            raise
