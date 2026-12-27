"""Materialize an isolated set of real Git worktrees from a fixed synthetic fixture."""

import ctypes as c
import json, os, subprocess, sys, tempfile
from pathlib import Path
from concurrent.futures import ThreadPoolExecutor
from itertools import groupby


def snapshot():
    sample = Path(__file__).with_name("sample.js")
    return json.loads(subprocess.check_output(["node", str(sample)]))


def set_birth(path, seconds):
    if sys.platform == "win32" and seconds is not None:
        from ctypes import wintypes as w
        api = c.WinDLL("kernel32", use_last_error=True)
        api.CreateFileW.restype = w.HANDLE
        api.CreateFileW.argtypes = [w.LPCWSTR, w.DWORD, w.DWORD, w.LPVOID, w.DWORD, w.DWORD, w.HANDLE]
        api.SetFileTime.argtypes = [w.HANDLE, c.POINTER(w.FILETIME), w.LPVOID, w.LPVOID]
        api.CloseHandle.argtypes = [w.HANDLE]
        # FILE_WRITE_ATTRIBUTES, OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS (directory)
        h = api.CreateFileW(str(path), 0x100, 7, None, 3, 0x02000000, None)
        if h == w.HANDLE(-1).value:
            raise c.WinError(c.get_last_error())
        try:
            ticks = (seconds + 11644473600) * 10_000_000
            birth = w.FILETIME(ticks & 0xffffffff, ticks >> 32)
            if not api.SetFileTime(h, c.byref(birth), None, None):
                raise c.WinError(c.get_last_error())
        finally:
            api.CloseHandle(h)
        assert int(path.stat().st_birthtime) == seconds
        return
    if sys.platform != "darwin" or seconds is None:
        return
    fields = (c.c_uint32 * 6)(5, 0x200, 0, 0, 0, 0)
    ts = (c.c_long * 2)(seconds, 0)
    lib = c.CDLL(None, use_errno=True)
    if lib.setattrlist(os.fsencode(path), fields, ts, c.sizeof(ts), 0):
        raise OSError(c.get_errno(), "setattrlist failed", path)
    assert int(path.stat().st_birthtime) == seconds, (
        path,
        path.stat().st_birthtime,
        seconds,
    )


def materialize(data):
    repo, branch, epoch, main, tag = (
        data[k] for k in ("repo", "branch", "time", "main", "label")
    )
    work = base / "workspace" / data["path"][2:]
    source = base / "workspace" / "Projects" / repo
    work.parent.mkdir(parents=True, exist_ok=True)

    def git(*argv, at=source):
        return (
            subprocess.check_output(
                ["git", "-c", "core.hooksPath=/dev/null", "-C", at, *argv],
                env=dict(
                    os.environ,
                    GIT_CONFIG_GLOBAL=os.devnull,
                    GIT_CONFIG_NOSYSTEM="1",
                    GIT_AUTHOR_NAME="QA",
                    GIT_COMMITTER_NAME="QA",
                    GIT_AUTHOR_EMAIL="qa@example.invalid",
                    GIT_COMMITTER_EMAIL="qa@example.invalid",
                    GIT_COMMITTER_DATE=f"@{epoch} +0800",
                    GIT_AUTHOR_DATE=f"@{epoch} +0800",
                ),
            )
            .decode()
            .strip()
        )

    if main:
        source.mkdir()
        git("init", "-q", "-b", "main")
    else:
        git("worktree", "add", "--quiet", "--detach", work)
        if branch != "HEAD":
            git("checkout", "-q", "-b", branch, at=work)
    git("commit", "-q", "--allow-empty", "-m", str(data["id"]), at=work)
    gitdir = Path(git("rev-parse", "--absolute-git-dir", at=work))
    if tag:
        if branch == "HEAD":
            tag["ref"] = git("rev-parse", "HEAD", at=work)
        (gitdir / "worktree-label.json").write_text(json.dumps(tag, ensure_ascii=False))
    for i, module in enumerate([repo, *data["modules"]]):
        lang = data["rootType"]
        folder = work if not i else work / f"internal-{i}"
        folder.mkdir(parents=True, exist_ok=True)
        if lang == "目录":
            continue
        file, content = {
            "Go": ("go.mod", "module example.com/grove\n\ngo 1.22\n"),
            "Web": (
                "package.json",
                '{"name":"grove","private":true,"dependencies":{"vue":"3"}}',
            ),
            "C": (
                "CMakeLists.txt",
                "cmake_minimum_required(VERSION 3.15)\nproject(Grove LANGUAGES C)\n",
            ),
            "Java": (
                "pom.xml",
                "<project><modelVersion>4.0.0</modelVersion><groupId>qa</groupId><artifactId>grove</artifactId><version>1</version></project>",
            ),
            "Helm": ("Chart.yaml", "name: test\n"),
            "Python": ("pyproject.toml", "[project]"),
            "文档": ("README.md", "# Grove"),
            "Rust": ("Cargo.toml", '[package]\nname="sample"\nversion="0.1.0"'),
        }[lang]
        (folder / file).write_text(
            content.replace("<artifactId>grove", "<artifactId>" + module)
        )
    set_birth(work, data["birth"])
    return str(work)


def repository(rows):
    return [materialize(row) for row in sorted(rows, key=lambda v: not v["main"])]


if __name__ == "__main__":
    data = snapshot()
    base = Path(tempfile.mkdtemp(prefix="GroveQA-")).resolve()
    print(base, flush=True)
    for row in data:
        file = base / "workspace/tasks" / row["task"] / "task.md"
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_text("# " + row["taskName"])
    with ThreadPoolExecutor(max_workers=5) as pool:
        groups = [
            list(g)
            for _, g in groupby(
                sorted(data, key=lambda v: v["repo"]), key=lambda v: v["repo"]
            )
        ]
        paths = [p for group in pool.map(repository, groups) for p in group]
    (base / "roots.json").write_text(json.dumps(paths))
    print(len(paths))
