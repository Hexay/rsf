"""Exports a RenderDoc capture for the fidelity harness (docs/client/FIDELITY.md § RenderDoc):
the action list with marker passes (actions.json), every colour/depth target at the end of each
marker pass (passes/<eid>-<name>-<slot>.png, .exr for float targets), and for chosen draws the
bound shaders' disassembly and constant-buffer contents (draws/<eid>/). UNTESTED here: RenderDoc
was not installed when this was written; calls follow RenderDoc 1.3x's documented Python API.

    qrenderdoc --python tools/fidelity/rdc/export.py
Environment: RDC_FILE (capture), RDC_OUT (default: the capture's name beside it),
             RDC_DRAWS (comma-separated event ids to dump in full; empty = none).
Output stays under out/ (it holds Facepunch's shaders and textures: never commit it).
"""

import json
import os

import renderdoc as rd

CAP = os.environ["RDC_FILE"]
OUT = os.environ.get("RDC_OUT", os.path.splitext(CAP)[0])
DRAWS = [int(x) for x in os.environ.get("RDC_DRAWS", "").split(",") if x.strip()]


def open_replay(path):
    cap = rd.OpenCaptureFile()
    if cap.OpenFile(path, "", None) != rd.ResultCode.Succeeded:
        raise SystemExit("cannot open " + path)
    result, ctrl = cap.OpenCapture(rd.ReplayOptions(), None)
    if result != rd.ResultCode.Succeeded:
        raise SystemExit("cannot replay " + path)
    return cap, ctrl


def flatten(actions, depth, path, out):
    for a in actions:
        name = a.GetName(ctrl.GetStructuredFile())
        out.append({"eid": a.eventId, "depth": depth, "name": name, "pass": path,
                    "draw": bool(a.flags & rd.ActionFlags.Drawcall), "children": len(a.children)})
        flatten(a.children, depth + 1, path + [name] if a.children else path, out)


def safe(name):
    return "".join(c if c.isalnum() or c in "-_" else "_" for c in name)[:60]


def save_targets(eid, label):
    ctrl.SetFrameEvent(eid, True)
    state = ctrl.GetPipelineState()
    targets = [(i, d) for i, d in enumerate(state.GetOutputTargets()) if d.resource != rd.ResourceId.Null()]
    depth = state.GetDepthTarget()
    if depth.resource != rd.ResourceId.Null():
        targets.append(("depth", depth))
    for slot, d in targets:
        save = rd.TextureSave()
        save.resourceId = d.resource
        tex = next(t for t in ctrl.GetTextures() if t.resourceId == d.resource)
        floaty = tex.format.compType == rd.CompType.Float
        save.destType = rd.FileType.EXR if floaty else rd.FileType.PNG
        ext = "exr" if floaty else "png"
        ctrl.SaveTexture(save, os.path.join(OUT, "passes", "%d-%s-%s.%s" % (eid, safe(label), slot, ext)))


def dump_draw(eid):
    ctrl.SetFrameEvent(eid, True)
    state = ctrl.GetPipelineState()
    pipe = state.GetGraphicsPipelineObject()
    target = ctrl.GetDisassemblyTargets(True)[0]
    d = os.path.join(OUT, "draws", str(eid))
    os.makedirs(d, exist_ok=True)
    for stage, short in [(rd.ShaderStage.Vertex, "vs"), (rd.ShaderStage.Pixel, "ps")]:
        refl = state.GetShaderReflection(stage)
        if refl is None:
            continue
        with open(os.path.join(d, short + ".asm"), "w", encoding="utf-8") as f:
            f.write(ctrl.DisassembleShader(pipe, refl, target))
        cbuffers = {}
        for i, block in enumerate(refl.constantBlocks):
            bind = state.GetConstantBlock(stage, i, 0)
            desc = bind.descriptor
            values = ctrl.GetCBufferVariableContents(pipe, refl.resourceId, stage, state.GetShaderEntryPoint(stage),
                                                     i, desc.resource, desc.byteOffset, desc.byteSize)
            cbuffers[block.name] = {v.name: [v.value.f32v[j] for j in range(v.rows * v.columns)] for v in values}
        with open(os.path.join(d, short + "-cbuffers.json"), "w", encoding="utf-8") as f:
            json.dump(cbuffers, f, indent=1)


cap, ctrl = open_replay(CAP)
os.makedirs(os.path.join(OUT, "passes"), exist_ok=True)
rows = []
flatten(ctrl.GetRootActions(), 0, [], rows)
with open(os.path.join(OUT, "actions.json"), "w", encoding="utf-8") as f:
    json.dump(rows, f, indent=1)
# The last action of each top-level marker region: its targets hold that pass's result.
ends = {}
for r in rows:
    if r["pass"]:
        ends[r["pass"][0]] = r["eid"]
for label, eid in ends.items():
    save_targets(eid, label)
for eid in DRAWS:
    dump_draw(eid)
ctrl.Shutdown()
cap.Shutdown()
print("exported", len(rows), "actions,", len(ends), "passes,", len(DRAWS), "draws ->", OUT)
