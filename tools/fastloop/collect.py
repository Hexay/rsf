"""Copies what an overlay links against out of a finished cargo build (tools/fn-artifact.sh).

usage: collect.py <cargo json messages> <cargo metadata json> <checkout> <artifact dir>
Writes deps/ (every rlib and proc macro of that build, reflinked), externs.tsv (rsf-server's and its tests' direct
dependencies: extern name, file) and inputs.txt (every file of the checkout the build read).
"""
import json, os, re, subprocess, sys

msgs, meta, tree, art = sys.argv[1:]
tree = os.path.realpath(tree)
# a package also used by a build script or proc macro is built twice: the server links the optimized one
files, every, opt = {}, set(), {}
for line in open(msgs):
    if not line.startswith("{"):
        continue
    m = json.loads(line)
    if m.get("reason") == "compiler-artifact" and set(m["target"]["kind"]) & {"lib", "rlib", "proc-macro"}:
        f = [f for f in m["filenames"] if f.endswith((".rlib", ".so"))]
        o = m["profile"]["opt_level"]
        if f:
            every.add(f[0])
            if o >= opt.get(m["package_id"], ""):
                files[m["package_id"]], opt[m["package_id"]] = f[0], o

md = json.load(open(meta))
server = next(p["id"] for p in md["packages"] if p["name"] == "rsf-server")
node = next(n for n in md["resolve"]["nodes"] if n["id"] == server)
ext = {"rsf_server": server, **{d["name"]: d["pkg"] for d in node["deps"]}}
if server not in files:
    sys.exit("collect: the build has no rsf-server rlib")

os.makedirs(f"{art}/deps", exist_ok=True)
subprocess.run(["cp", "--reflink=auto", "-t", f"{art}/deps", *every], check=True)
with open(f"{art}/externs.tsv", "w") as o:
    for name, pkg in sorted(ext.items()):
        if pkg in files:
            o.write(f"{name}\t{os.path.basename(files[pkg])}\n")

# not Cargo.lock: every new tool crate edits it, and a version bump of rsf-server's own edits a Cargo.toml
inputs = {"Cargo.toml", "rust-toolchain.toml", ".cargo/config.toml"}
for f in sorted(every):
    d, b = os.path.split(f)
    dep = f"{d}/{re.sub(r'^lib', '', os.path.splitext(b)[0])}.d"
    if not os.path.exists(dep):
        continue
    for line in open(dep):
        if line.startswith("#") or not line.rstrip().endswith(":"):
            continue
        p = os.path.realpath(os.path.join(tree, line.rstrip()[:-1].replace("\\ ", " ")))
        if p.startswith(tree + "/"):
            inputs.add(p[len(tree) + 1 :])
for c in {"/".join(i.split("/")[:2]) for i in inputs if i.startswith("crates/")}:
    inputs.add(f"{c}/Cargo.toml")
open(f"{art}/inputs.txt", "w").write("".join(f"{i}\n" for i in sorted(inputs)))
print(f"collect: {len(every)} crates, {len(ext)} direct, {len(inputs)} inputs")
