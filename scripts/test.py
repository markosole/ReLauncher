"""Run the Windows checks against temporary data and the in-memory catalog."""
from pathlib import Path
import json
import os
import subprocess
import tempfile


def run(*cmd, **kwargs):
    print(">", *cmd, flush=True)
    subprocess.run(cmd, check=True, **kwargs)


def smoke(exe):
    with tempfile.TemporaryDirectory(prefix="relauncher-check-") as directory:
        run(exe, "--self-test", cwd=directory, timeout=30)
        if list(Path(directory).iterdir()):
            raise RuntimeError("Self-test wrote unexpected data")


def checks(target):
    os.environ["CARGO_TARGET_DIR"] = str(target)
    run("cargo", "fetch", "--locked", "--target", "x86_64-pc-windows-msvc")
    run("cargo", "fmt", "--check")
    run("cargo", "clippy", "--locked", "--all-targets", "--all-features", "--", "-D", "warnings")
    run("cargo", "test", "--locked", "--all-targets", "--all-features")
    run("cargo", "build", "--locked")
    exe = target / "debug" / "ReLauncher.exe"
    smoke(exe)
    with tempfile.TemporaryDirectory(prefix="relauncher-render-") as tmp:
        directory = Path(tmp)
        script = directory / "search.json"
        script.write_text(json.dumps([{"t": 0.1, "type": "type", "text": "calc", "every": 0.02}]))
        for name, args in [
            ("panel", []), ("light", ["--light"]), ("settings", ["--settings"]),
            ("query", ["--script", script, "--at", "0.5"]),
        ]:
            png = directory / f"{name}.png"
            tree = directory / f"{name}.json"
            run(exe, "--sandbox", *args, "--snap", png, "--tree", tree, "--settle",
                cwd=directory, timeout=45)
            data = png.read_bytes()
            if not data.startswith(b"\x89PNG\r\n\x1a\n") or len(data) < 5000:
                raise RuntimeError("Missing or blank render")
            nodes = json.dumps(json.loads(tree.read_text(encoding="utf-8")))
            if "Calculator" not in nodes or ("Command Prompt" in nodes) == (name == "query"):
                raise RuntimeError(f"Incomplete or unfiltered {name} tree")
        if (directory / "light.png").read_bytes() == (directory / "panel.png").read_bytes():
            raise RuntimeError("Panel theme did not change")
    print("Smoke check and 4 headless scenarios passed")


if __name__ == "__main__":
    root = Path(__file__).resolve().parents[1]
    os.chdir(root)
    checks(root / "target")
