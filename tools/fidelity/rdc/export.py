"""Exports a RenderDoc capture for the fidelity harness (docs/client/FIDELITY.md § RenderDoc).

    fidelity rdc export <capture.rdc> [--out DIR] [--draws EID,top:N,instanced:N,consts:N] [--targets main|main+smaller|all]
(which runs `qrenderdoc --python tools/fidelity/rdc/export.py` with the variables below).

Environment: RDC_FILE (capture), RDC_OUT (default: the capture's path without .rdc),
RDC_DRAWS (union of event ids, top:N, instanced:N, consts-instanced:N, consts-blit:N, consts:N,
allconsts[:N]; see pick_draws), RDC_TARGETS (`main` = only targets of the frame's main size,
default; `main+smaller` = also targets no larger than it in either axis: bloom/SSAO pyramids,
not shadow maps; `all`), RDC_TOOLS (this directory, default tools/fidelity/rdc).

Writes under RDC_OUT: actions.json (every action with its marker path), passes.json and
passes/<nnn>-<label>/<slot>.exr (each target at the end of each pass), draws/<eid>/,
consts/<eid>/ (rdc_consts.py), export.log.
A pass is a run of consecutive draws/clears with the same marker path and the same output
targets: marker regions alone don't separate passes (Bevy's are per render pass, Rust's nest).
Output stays under out/: it holds the captured game's shaders and textures.
"""

import os
import sys
from collections import Counter

sys.dont_write_bytecode = True  # no __pycache__ in the repo
sys.path.insert(0, os.environ.get("RDC_TOOLS", "tools/fidelity/rdc"))

import renderdoc as rd  # noqa: E402
import rdcutil as u  # noqa: E402
import rdc_draw  # noqa: E402
import rdc_consts  # noqa: E402

CAP = os.environ.get("RDC_FILE", "")
OUT = os.environ.get("RDC_OUT") or os.path.splitext(CAP)[0]
DRAWS_SPEC = os.environ.get("RDC_DRAWS", "")
TARGETS = os.environ.get("RDC_TARGETS", "main")

LEAF = rd.ActionFlags.Drawcall | rd.ActionFlags.Clear | rd.ActionFlags.Dispatch
# Fullscreen triangle (DrawProcedural 3) or quad (Amplify's 6-index mesh).
BLIT_MAX_INDICES = 6


def walk(ctrl, actions, path, rows, leaves):
    sf = ctrl.GetStructuredFile()
    for a in actions:
        label = a.GetName(sf)
        rows.append({"eid": a.eventId, "name": label, "path": path,
                     "flags": int(a.flags), "draw": bool(a.flags & rd.ActionFlags.Drawcall),
                     "outputs": [u.rid(o) for o in a.outputs if u.rid(o)], "depth": u.rid(a.depthOut),
                     "indices": a.numIndices, "instances": a.numInstances})
        if a.children:
            # Multi-draws (ExecuteIndirect) nest their draws but are not marker regions.
            multi = a.flags & (rd.ActionFlags.MultiAction | rd.ActionFlags.Drawcall)
            walk(ctrl, a.children, path if multi else path + [label], rows, leaves)
        elif a.flags & LEAF or a.flags & rd.ActionFlags.Present:
            leaves.append((a, path))


def group(leaves):
    """Consecutive leaves with the same marker path and targets."""
    passes = []
    for a, path in leaves:
        if a.flags & rd.ActionFlags.Present:
            continue
        key = (tuple(path), tuple(u.rid(o) for o in a.outputs), u.rid(a.depthOut))
        if a.flags & rd.ActionFlags.Dispatch:
            key = (tuple(path), "dispatch", 0)
        if passes and passes[-1]["key"] == key:
            p = passes[-1]
            p["last"] = a.eventId
            p["draws"] += int(bool(a.flags & rd.ActionFlags.Drawcall))
        else:
            passes.append({"key": key, "path": path, "first": a.eventId, "last": a.eventId,
                           "outputs": [o for o in a.outputs if u.rid(o)], "depth": a.depthOut,
                           "draws": int(bool(a.flags & rd.ActionFlags.Drawcall))})
    return passes


def main_size(passes, tex):
    """The most drawn-to colour target size: the frame's own resolution."""
    sizes = Counter()
    for p in passes:
        for o in p["outputs"]:
            i = tex.info(o)
            if i:
                sizes[(i["width"], i["height"])] += max(p["draws"], 1)
    return sizes.most_common(1)[0][0] if sizes else None


def label_of(path):
    return "/".join(path[-2:]) if path else "(no marker)"


def bound_views(ctrl):
    """Resource id -> ResourceFormat of the views bound as outputs at the current event (the
    typed view of a TYPELESS target: SRGB G-buffer, FLOAT HDR)."""
    state = ctrl.GetPipelineState()
    views = {}
    try:
        for t in list(state.GetOutputTargets()) + [state.GetDepthTarget()]:
            if u.rid(t.resource):
                views[u.rid(t.resource)] = t.format
    except Exception as e:  # older bindings: keep the UNORM save, the reader corrects it
        u.log("no view formats:", e)
    return views


def keep_target(info, size):
    """RDC_TARGETS: whether a target of this size is saved."""
    if TARGETS == "all" or size is None:
        return True
    wh = (info["width"], info["height"])
    if TARGETS == "main+smaller":
        return wh[0] <= size[0] and wh[1] <= size[1]
    return wh == size


def save_passes(ctrl, passes, tex, size):
    out = []
    for n, p in enumerate(passes):
        targets = [("rt%d" % i, o) for i, o in enumerate(p["outputs"])]
        if u.rid(p["depth"]):
            targets.append(("depth", p["depth"]))
        label = label_of(p["path"])
        entry = {"index": n, "label": label, "path": p["path"], "first_eid": p["first"],
                 "last_eid": p["last"], "draws": p["draws"], "targets": []}
        folder = "%03d-%s" % (n, u.safe(label, 40))
        ctrl.SetFrameEvent(p["last"], True)
        views = bound_views(ctrl)
        for slot, r in targets:
            info = tex.info(r)
            if info is None:
                continue
            keep = keep_target(info, size)
            view = views.get(u.rid(r))
            cast = None
            if view is not None and info["format"].endswith("_TYPELESS"):
                info["view_format"] = view.Name()
                cast = view.compType
            if keep:
                rel = "passes/%s/%s.exr" % (folder, slot)
                if tex.save_exr(r, os.path.join(OUT, rel), cast):
                    info["file"] = rel
            info["slot"] = slot
            entry["targets"].append(info)
        out.append(entry)
    return out


def save_present(ctrl, leaves, tex, saved):
    """The presented back buffer: a Present action's copy source, else the last pass that drew
    into a swap-chain buffer (D3D12 captures carry no copy source on Present)."""
    for a, _ in reversed(leaves):
        if a.flags & rd.ActionFlags.Present and u.rid(a.copySource):
            ctrl.SetFrameEvent(a.eventId, True)
            info = tex.info(a.copySource) or {}
            if tex.save_exr(a.copySource, os.path.join(OUT, "present.exr")):
                info["file"] = "present.exr"
            return info
    for p in reversed(saved):
        for t in p["targets"]:
            if p["draws"] and t.get("swap") and t.get("file"):
                return dict(t, pass_label=p["label"])
    return None


def spec_items():
    for item in DRAWS_SPEC.split(","):
        kind, _, n = item.strip().partition(":")
        if kind:
            yield kind, n


def pick_draws(leaves, tex, size):
    """RDC_DRAWS, a comma-separated union of: event ids; `top:N` = the N draws with the most
    vertices, `instanced:N` = the N with the most instances (foliage/grass), both among draws into
    a main-size colour target; `consts-instanced:N` = the N most instanced as constants-only dumps
    (a full dump is ~0.3 GB: textures with mips and targets); `consts-blit:N` = the frame's LAST N
    fullscreen draws (one instance, at most BLIT_MAX_INDICES), any target size, as constants-only
    dumps: the post stack, SSAO and bloom levels, each draw (consts:N keeps one per program);
    `consts:N` (rdc_consts, in main). Returns (full-dump eids, constants-only eids)."""
    def main_target(a):
        return any((tex.info(o) or {}).get("width") == (size or [0])[0] for o in a.outputs if u.rid(o))
    every = [a for a, _ in leaves if a.flags & rd.ActionFlags.Drawcall]
    draws = [a for a in every if main_target(a)]
    picked, light = [], []
    for kind, n in spec_items():
        if kind == "consts-blit":
            blits = [a for a in every if a.numIndices <= BLIT_MAX_INDICES and a.numInstances <= 1]
            light += [a.eventId for a in blits[-int(n):]]
            continue
        if kind == "consts-instanced":
            ranked = sorted((a for a in draws if a.numInstances > 1), key=lambda a: a.numInstances,
                            reverse=True)
            light += [a.eventId for a in ranked[:int(n)]]
            continue
        if kind == "top":
            ranked = sorted(draws, key=lambda a: a.numIndices * max(a.numInstances, 1), reverse=True)
        elif kind == "instanced":
            ranked = sorted((a for a in draws if a.numInstances > 1), key=lambda a: a.numInstances,
                            reverse=True)
        elif kind == "consts":
            continue
        else:
            picked.append(int(kind))
            continue
        picked += [a.eventId for a in ranked[:int(n)]]
    return list(dict.fromkeys(picked)), list(dict.fromkeys(light))


def consts_limit():
    return max([int(n) for kind, n in spec_items() if kind == "consts"] or [0])


def allconsts_limit():
    """`allconsts` (every drawcall) or `allconsts:N` (first N); None when not requested. 0 = all."""
    for kind, n in spec_items():
        if kind == "allconsts":
            return int(n) if n else 0
    return None


def main():
    if not CAP:
        raise SystemExit("RDC_FILE not set")
    cap, ctrl = u.open_replay(CAP)
    api = u.name(ctrl.GetAPIProperties().pipelineType)
    rows, leaves = [], []
    walk(ctrl, ctrl.GetRootActions(), [], rows, leaves)
    u.write_json(os.path.join(OUT, "actions.json"), rows)
    tex = u.Textures(ctrl)
    passes = group(leaves)
    size = main_size(passes, tex)
    saved = save_passes(ctrl, passes, tex, size)
    present = save_present(ctrl, leaves, tex, saved)
    u.write_json(os.path.join(OUT, "passes.json"), {
        "capture": os.path.abspath(CAP), "api": api,
        "main_size": list(size) if size else None, "present": present, "passes": saved})
    by_eid = {a.eventId: (a, path) for a, path in leaves}
    draws, light = pick_draws(leaves, tex, size)
    for eid in draws + light:
        if eid not in by_eid:
            u.log("draw", eid, "is not a leaf action; skipped")
            continue
        a, path = by_eid[eid]
        if eid in draws:
            rdc_draw.dump(ctrl, tex, a, path, os.path.join(OUT, "draws", str(eid)))
        else:
            ctrl.SetFrameEvent(eid, True)
            rdc_consts.dump_one(ctrl, tex, ctrl.GetPipelineState(), a, path, api,
                                os.path.join(OUT, "consts", str(eid)))
    allc = allconsts_limit()
    if allc is not None:
        rdc_consts.dump_every(ctrl, tex, leaves, OUT, allc)
    elif consts_limit():
        rdc_consts.dump_all(ctrl, tex, leaves, OUT, consts_limit())
    u.log("exported", len(rows), "actions,", len(saved), "passes,", len(draws), "draws, api", api,
          "main size", size, "->", OUT)
    ctrl.Shutdown()
    cap.Shutdown()
    return 0


u.run_main(main, os.path.join(OUT, "export.log"))
