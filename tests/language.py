"""Exercise Grove's native language picker using an isolated, disposable profile."""
import json
import os
from pathlib import Path
import sqlite3
import subprocess
import sys
import tempfile

from driver_io import request


def run(binary, home, check):
    env = dict(os.environ, GROVE_HOME=str(home), CODEX_HOME=str(home / "codex"),
               CLAUDE_CONFIG_DIR=str(home / "claude"), GEMINI_CLI_HOME=str(home / "gemini"),
               GPUI_KIT_DRIVER="stdin", GPUI_KIT_DRIVER_SIZE="1280x800")
    proc = subprocess.Popen([binary], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                            text=True, cwd=home, env=env)

    def cmd(line):
        response = request(proc, line)
        assert response["ok"], (line, response)
        return response

    def click(*ids):
        for key in ids:
            cmd("click id:" + key)

    def label(key, expected):
        items = cmd("find id:" + key)["elements"]
        assert any(i["visible"] and i["label"] == expected for i in items), (key, expected, items)

    try:
        cmd("wait 500")
        check(cmd, click, label)
    finally:
        proc.stdin.close()
        assert proc.wait(timeout=15) == 0


def preview(cmd, click, label):
    label("settings", "设置")
    click("settings", "tab:0")
    label("option:ui-language", "简体中文")
    click("option:ui-language", "popup:pref:ui-language:1")
    label("tab:0", "General")
    label("save", "Save")
    label("option:surface", "Tasks")
    click("cancel")
    label("settings", "设置")
    click("settings", "tab:0", "option:ui-language", "popup:pref:ui-language:1", "save")
    label("settings", "Settings")


def restart(cmd, click, label):
    label("settings", "Settings")
    click("settings")
    for i, title in enumerate(["General", "Appearance", "Workspaces", "Open with", "Tasks",
                               "AI labels", "Shortcuts", "AI & Terminal"]):
        click("tab:" + str(i))
        label("tab:" + str(i), title)
        cmd("wait 100")
        cmd(f"screenshot en-{i}.png")
    click("tab:0")
    label("option:ui-language", "English")
    click("pref:reset")
    label("save", "保存")
    click("cancel")
    label("settings", "Settings")
    click("settings", "tab:0", "option:ui-language", "popup:pref:ui-language:0", "save")
    label("settings", "设置")


def main():
    binary = Path(sys.argv[1]).resolve()
    with tempfile.TemporaryDirectory() as d:
        home = Path(d)
        for scenario, code in [(preview, "en"), (restart, "zh-CN")]:
            run(binary, home, scenario)
            with sqlite3.connect(home / "Grove.sqlite3") as db:
                cfg = json.loads(db.execute("SELECT value FROM config").fetchone()[0])
                assert cfg["language"] == code
        run(binary, home, lambda cmd, click, label: label("settings", "设置"))
    print("PASS language preview, cancel, save, all eight tabs, reset and restart")


if __name__ == "__main__":
    main()
