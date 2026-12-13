#!/usr/bin/env python3
"""What `cargo build -p replay -p botfarm` is built from, rsf-server included: the directories of both packages and of all
their path dependencies (build, dev and optional ones too), and OTHER: cargo config, included data files, the scripts
that run the compile. Run from the checkout root.

usage: replay_inputs.py touched <base>       0 and the first input the checkout changes against <base> (uncommitted and
                                             untracked files count), or 3: none, so base's build and tests cover this one
       replay_inputs.py outside <profile dir> 1 and the tracked files the newest compile of each unit read that `touched`
                                             doesn't count (dep-info, build scripts' rerun-if-changed), or 0: none
"""
import glob, json, os, re, subprocess, sys

ROOTS = ("replay", "botfarm")
# data/surface and data/fresh: include_str! in rsf-server
OTHER = re.compile(r"Cargo\.(toml|lock)|rust-toolchain(\.toml)?|\.cargo/.*|data/(surface|fresh)/.*|tools/(rustc-wrap|rcargo|remote-build|fixgate)\.sh")


def run(*cmd):
    return subprocess.run(cmd, check=True, capture_output=True, text=True).stdout


def closure():
    # with dependencies: rsf-physx is a path package outside the workspace, which --no-deps leaves out
    meta = json.loads(run("cargo", "metadata", "-q", "--format-version", "1"))
    by_dir = {os.path.dirname(p["manifest_path"]): p for p in meta["packages"]}
    todo = [d for d, p in by_dir.items() if p["name"] in ROOTS]
    if len(todo) != len(ROOTS):
        sys.exit(f"replay_inputs: {ROOTS} not both in the workspace")
    seen = set()
    while todo:
        d = todo.pop()
        if d not in seen:
            seen.add(d)
            todo += [x["path"] for x in by_dir[d]["dependencies"] if x.get("path")]
    return {os.path.relpath(d, meta["workspace_root"]): by_dir[d] for d in seen}


def is_input(path, dirs):
    return bool(OTHER.fullmatch(path)) or any(path.startswith(d + "/") for d in dirs)


def touched(base):
    files = run("git", "diff", "--no-renames", "--name-only", base) + run("git", "ls-files", "--others", "--exclude-standard")
    dirs = closure()
    hit = next((f for f in files.splitlines() if is_input(f, dirs)), None)
    if hit is None:
        sys.exit(3)
    print(hit)


def newest(pattern):
    found = glob.glob(pattern)
    return [max(found, key=os.path.getmtime)] if found else []


def read_files(profile, dirs):
    """Every path the newest compile of each lib, bin and build script names, relative to the checkout."""
    for d, p in dirs.items():
        names = {t["name"].replace("-", "_") for t in p["targets"] if {"lib", "bin", "proc-macro"} & set(t["kind"])}
        dep_info = [f for n in names for f in newest(f"{profile}/deps/{n}-*.d")] + newest(f"{profile}/build/{p['name']}-*/build_script_build-*.d")
        for f in dep_info:
            for line in open(f):
                if not line.startswith("#"):
                    yield from line.partition(": ")[2].split()
        for f in newest(f"{profile}/build/{p['name']}-*/output"):
            for m in re.finditer(r"^cargo::?rerun-if-changed=(.+)$", open(f).read(), re.M):
                yield os.path.join(d, m[1])


def outside(profile):
    dirs = closure()
    paths = {os.path.relpath(f) for f in read_files(profile, dirs)}
    if not paths:
        sys.exit(f"replay_inputs: no dep-info under {profile}")
    # a push can change only tracked files
    extra = sorted(f for f in paths if not f.startswith("..") and not is_input(f, dirs) and run("git", "ls-files", "--", f))
    if extra:
        print("read by replay's build but not counted by tools/replay_inputs.py:", *extra)
        sys.exit(1)


if __name__ == "__main__":
    if len(sys.argv) != 3 or sys.argv[1] not in ("touched", "outside"):
        sys.exit(__doc__)
    {"touched": touched, "outside": outside}[sys.argv[1]](sys.argv[2])
