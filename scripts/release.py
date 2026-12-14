"""Single local build entry point. Never signs or uploads."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import tomllib

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))
from test import run, checks, smoke

QA = ROOT / ".qa"
EXE = "ReLauncher.exe"
SUSPECT = re.compile(r"(^|/)(\.env|credentials|secrets|id_rsa)|\.(pdb|map|key|pem|pfx|db|log|bak|dmp|exe|dll|zip|sqlite)$", re.I)
SIGNATURES = re.compile(
    rb"(?:AKIA|ASIA)[A-Z0-9]{16}|gh[pousr]_[A-Za-z0-9]{30,}|github_pat_[\w]{40,}|"
    rb"sk-[a-zA-Z0-9_-]{32,}|xox[baprs]-[A-Za-z0-9-]{25,}|-----BEGIN [A-Z ]*PRIVATE KEY-----|"
    rb"(?i:authorization: bearer |(?:api_key|password|secret)\s*=\s*)[a-zA-Z0-9_\-+/=]{8,}"
)


def require(ok, reason):
    if not ok:
        raise RuntimeError(reason)


def git(*args):
    return subprocess.check_output(["git", "-C", ROOT, *args])


def environment():
    paths = [ROOT, ROOT.parent, Path.home(), Path(tempfile.gettempdir())]
    for key in ("USERPROFILE", "HOME", "CARGO_HOME", "RUSTUP_HOME", "GITHUB_WORKSPACE",
                "CI_PROJECT_DIR", "BUILD_SOURCESDIRECTORY", "RUNNER_TEMP"):
        if os.getenv(key):
            paths.append(Path(os.environ[key]))
    return sorted(set(paths), key=lambda p: len(str(p)))


def markers():
    values = {str(p) for p in environment()}
    values.update((Path.home().name, ROOT.parent.name))
    for key in ("USERNAME", "COMPUTERNAME", "USER", "RUNNER_NAME", "USERPROFILE", "HOME"):
        if os.getenv(key):
            values.add(Path(os.environ[key]).name)
    terms = Path(os.getenv("RELAUNCHER_TERMS", QA / "terms.local")).resolve()
    require(not terms.is_relative_to(ROOT) or terms.is_relative_to(QA), "Use private local terms")
    private = {line.strip() for line in terms.read_text(encoding="utf-8-sig").splitlines() if line.strip()}
    require(private, "Private terms file is empty")
    values.update(private)
    expanded = set()
    for name in values:
        if name:
            for word in (name, name.replace("\\", "/"), name.replace("\\", "\\\\")):
                for encoding in ("utf-8", "utf-16le", "utf-16be"):
                    expanded.add(word.encode(encoding).lower())
    return expanded


def check_signatures(data, category):
    # Exact SHA-256 digests of the three concatenated static tables in the pinned
    # renderer. The prefix also occurs inside CSS mask-image, SVG mask-size and
    # the Slovak locale sk-SK. Any changed byte requires a fresh review.
    known_tables = {
        "8bd24a8cda7308b232fe264d7da0988decccfc139bcf4e2fe6e52cd2f840603c",
        "bc3fccb84f3c0095cea49751a8b9c2cbc1b81dda565d8e90906124924740074d",
        "601724a460808810f2809eb0d06d417ad6ed0a507c9e9e9689668381ff6c1dcd",
    }
    for match in SIGNATURES.finditer(data):
        require(category == EXE and hashlib.sha256(match[0]).hexdigest() in known_tables,
                f"{category} contains a credential signature")
    # Preserve string boundaries. Removing every NUL from the whole PE joins
    # unrelated literals and does not model a wide string.
    # Inno Setup's stock SetupLdr.e32 includes the /PASSWORD option in
    # its built-in help. Match one entire reviewed help literal, only in setup.
    loader_help = "27369c2c57012fd726c93a4e01407e16aad587e14cf270514464eab2edfd6175"
    is_setup = re.fullmatch(r"ReLauncher_\d+\.\d+\.\d+_x64-setup\.exe", category)
    seen_help = False
    for wide in re.finditer(rb"(?:[\x20-\x7e]\x00){8,}|(?:\x00[\x20-\x7e]){8,}", data):
        literal = wide[0].replace(b"\0", b"")
        if SIGNATURES.search(literal):
            require(is_setup and not seen_help and hashlib.sha256(literal).hexdigest() == loader_help,
                    "Wide credential signature")
            seen_help = True


def inspect(data, category, terms):
    lower = data.lower()
    require(not any(term in lower for term in terms), f"{category} contains a private marker")
    check_signatures(data, category)
    if category == EXE:
        require(data.startswith(b"MZ"), "Missing PE header")
        require(not any(needle in lower for needle in (b".pdb", b".debug_info", b"rsds\x00\x00")),
                "Executable contains a debug reference")
        require("ReLauncher".encode("utf-16le") in data, "Product resource missing")


def verify(exe, terms):
    require(exe.name == EXE and exe.is_file() and not exe.is_symlink(), "Unexpected artifact")
    data = exe.read_bytes()
    inspect(data, EXE, terms)
    return hashlib.sha256(data).hexdigest()


def source_audit(terms, snapshot):
    status = git("status", "--porcelain", "--untracked-files=all")
    require(not status, "Commit the reviewed changes before building")
    require(not re.search(rb"https?://[^/\s]+@", git("remote", "-v")), "Credentialed remote")
    run("git", "fsck", "--full")
    run("gitleaks", "version")
    run("gitleaks", "git", ".", "--log-opts=--all", "--redact", "--no-banner")
    inspect(git("log", "--all", "-p", "--format=fuller"), "History", terms)
    for record in git("rev-list", "--objects", "--all").splitlines():
        obj, _, name = record.partition(b" ")
        require(not SUSPECT.search(name.decode("utf-8")), "Review flagged historical filename")
        if git("cat-file", "-t", obj).strip() == b"blob":
            inspect(git("cat-file", "blob", obj), "Git blob", terms)
    # Materialize the exact clean worktree, excluding ignored local caches, artifacts and terms.
    for rel in git("ls-files", "-z").decode("utf-8").split("\0"):
        if not rel:
            continue
        src = ROOT / rel
        require(src.resolve().is_relative_to(ROOT) and not src.is_symlink(), "Unexpected source link")
        inspect(src.read_bytes(), rel, terms)
        dest = snapshot / rel
        dest.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(src, dest)
    run("gitleaks", "dir", snapshot, "--redact", "--no-banner")


def remap():
    env = os.environ.copy()
    flags = env.get("CARGO_ENCODED_RUSTFLAGS", "").split("\x1f")
    if not any(flags):
        flags = env.get("RUSTFLAGS", "").split()
    for n, path in enumerate(environment()):
        for value in (str(path), path.as_posix()):
            flags.extend(("--remap-path-prefix", f"{value}=/build/{n}"))
    env["CARGO_ENCODED_RUSTFLAGS"] = "\x1f".join(flags)
    env.pop("RUSTFLAGS", None)
    return env


def installer(folder, version, name, terms, digest):
    compiler = os.getenv("ISCC") or shutil.which("ISCC.exe") or (
        Path(os.environ["ProgramFiles(x86)"]) / "Inno Setup 6" / "ISCC.exe")
    require(Path(compiler).is_file(), "Install Inno Setup 6 or set ISCC to its compiler")
    run(compiler, "/Q", f"/DAppVersion={version}", f"/DPayload={folder}",
        f"/O{folder}", f"/F{Path(name).stem}", ROOT / "installer" / "ReLauncher.iss")
    setup = folder / name
    data = setup.read_bytes()
    require(data.startswith(b"MZ") and not setup.is_symlink(), "Invalid installer")
    inspect(data, name, terms)
    checksum = hashlib.sha256(data).hexdigest()
    # Install only the payload into an empty directory. The script disables
    # shortcuts, uninstall registration and app startup in this mode.
    with tempfile.TemporaryDirectory(dir=QA, prefix="payload-") as directory:
        extracted = Path(directory)
        run(setup, "/VERYSILENT", "/NORESTART", "/NOICONS", "/SUPPRESSMSGBOXES",
            "/AUDIT=1", f"/DIR={extracted}", timeout=90)
        require({p.name for p in extracted.iterdir()} == {EXE, "NOTICE.txt"},
                "Unexpected installer contents")
        require(verify(extracted / EXE, terms) == digest, "Installer binary mismatch")
        require((extracted / "NOTICE.txt").read_bytes() == (folder / "NOTICE.txt").read_bytes(),
                "Installer notices mismatch")
        smoke(extracted / EXE)
    return checksum


def build(launch):
    os.chdir(ROOT)
    terms = markers()
    sha = git("rev-parse", "HEAD").decode().strip()
    print("Building", sha, flush=True)
    QA.mkdir(exist_ok=True)
    target = ROOT / "target"
    require(target.resolve() == target and QA.resolve() == QA, "Unexpected build directory")
    with tempfile.TemporaryDirectory(dir=QA, prefix="source-") as folder:
        source = Path(folder)
        source_audit(terms, source)
        os.chdir(source)
        try:
            version = tomllib.loads(Path("Cargo.toml").read_text())["package"]["version"]
            require(re.fullmatch(r"\d+\.\d+\.\d+", version), "Unexpected version format")
            checks(target)
            run("cargo", "build", "--locked", "--release", env=remap())
        finally:
            os.chdir(ROOT)
    release = target / "release"
    require(release.resolve() == release, "Unexpected release directory")
    for item in release.rglob("*"):
        if item.suffix.lower() in (".pdb", ".ilk", ".debug", ".map") and item.is_file():
            require(item.resolve().is_relative_to(release), "Unexpected symbol path")
            item.unlink()
    binary = release / EXE
    digest = verify(binary, terms)
    require(not git("status", "--porcelain") and git("rev-parse", "HEAD").decode().strip() == sha,
            "Source changed during build")
    parent = ROOT / "releases"
    require(parent.resolve() == parent, "Unexpected staging directory")
    parent.mkdir(exist_ok=True)
    stage = parent / f"{version}-clean"
    require(stage.resolve() == stage, "Unexpected staging path")
    name = f"ReLauncher_{version}_x64-setup.exe"
    allowed = {EXE, name, "SHA256SUMS.txt", "NOTICE.txt", "version.json"}
    if stage.exists():
        require(all(p.name in allowed and p.is_file() and not p.is_symlink() for p in stage.iterdir()),
                "Unrecognized files in staging folder")
    with tempfile.TemporaryDirectory(dir=parent, prefix="verify-") as tmp:
        out = Path(tmp) / EXE
        shutil.copyfile(binary, out)
        require(verify(out, terms) == digest, "Copy mismatch")
        smoke(out)
        shutil.copyfile(ROOT / "NOTICE.txt", out.with_name("NOTICE.txt"))
        setup_hash = installer(out.parent, version, name, terms, digest)
        manifest = {"version": version, "installerPath": f"/downloads/{name}"}
        out.with_name("version.json").write_text(json.dumps(manifest, indent=2) + "\n", encoding="ascii")
        out.with_name("SHA256SUMS.txt").write_text(
            f"{digest}  {EXE}\n{setup_hash}  {name}\n", encoding="ascii")
        require({p.name for p in out.parent.iterdir()} == allowed, "Unexpected build output")
        for file in allowed - {EXE, name}:
            inspect((out.parent / file).read_bytes(), file, terms)
        run("gitleaks", "dir", tmp, "--redact", "--no-banner")
        stage.mkdir(exist_ok=True)
        require(not git("status", "--porcelain") and git("rev-parse", "HEAD").decode().strip() == sha,
                "Source changed during packaging")
        for file in allowed:
            (Path(tmp) / file).replace(stage / file)
    require({p.name for p in stage.iterdir()} == allowed, "Unexpected file in staging")
    require(verify(stage / EXE, terms) == digest, "Staging hash mismatch")
    require(hashlib.sha256((stage / name).read_bytes()).hexdigest() == setup_hash, "Setup hash mismatch")
    print("Verified", name, "SHA-256", setup_hash)
    print("Verified", stage / EXE, "\nSHA-256", digest)
    if launch:
        os.startfile(stage / EXE)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--run", action="store_true", help="Launch the verified local binary")
    build(parser.parse_args().run)
