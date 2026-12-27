"""Small cross-platform transport for the test-only stdin driver."""
import json
import os
from pathlib import Path
import queue
import subprocess
import threading


def request(proc, line, timeout=20):
    # On Windows select() accepts sockets only. One reader per process also
    # handles the final buffered reply before the child closes the pipe.
    if not hasattr(proc, "replies"):
        proc.replies = queue.Queue()

        def reader():
            try:
                for reply in proc.stdout:
                    proc.replies.put(reply)
            finally:
                proc.replies.put(None)

        threading.Thread(target=reader, daemon=True).start()
    if os.name == "nt" and line.startswith("key cmd-"):
        line = "key ctrl-" + line[len("key cmd-"):]
    proc.stdin.write(line + "\n")
    proc.stdin.flush()
    try:
        reply = proc.replies.get(timeout=timeout)
    except queue.Empty:
        raise TimeoutError(f"No GPUI driver response to {line!r}") from None
    if reply is None:
        raise RuntimeError(f"Driver stopped during {line!r}, status {proc.poll()}")
    return json.loads(reply)


def windows_probe(path, receipt):
    """Record native .exe argv without a shell or opening an IDE."""
    path = Path(path).with_suffix(".exe")
    src = path.with_suffix(".rs")
    src.write_text("""
use std::{env, fs::OpenOptions, io::Write};
fn main() {
    let args = env::args().skip(1).collect::<Vec<_>>();
    let receipt = env::current_exe().unwrap().with_file_name("RECEIPT");
    if receipt.ends_with("opened") {
        assert!(std::path::Path::new(&args[0]).join(".git").exists());
    }
    let mut file = OpenOptions::new().create(true).append(true).open(receipt).unwrap();
    writeln!(file, "{}", args.join("\\n")).unwrap();
}
""".replace("RECEIPT", receipt.name), encoding="utf-8")
    subprocess.run(["rustc", "--crate-name", "probe", src, "-o", path], check=True)
    return path
