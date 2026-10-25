"""Constants-only dumps for runtime-value extraction (`consts:N` in `fidelity rdc export --draws`):
the first draw of each distinct VS/PS pair, at most N, as consts/<eid>/draw.json in rdc_draw's
schema without targets or geometry: bytecode, constant-buffer bytes, bound texture descriptions,
and the texel values of tiny textures (1x1 auto exposure and the like). `shader-oracle runtime`
names and summarises them (docs/client/FIDELITY.md § RenderDoc path).
"""

import os

import renderdoc as rd
import rdcutil as u
import rdc_draw

TINY = 16  # textures with at most this many texels at the bound mip get their values recorded


def texels(ctrl, r, w, h, mip, slice_):
    sub = rd.Subresource(mip, slice_, 0)
    return [list(ctrl.PickPixel(r, x, y, sub, rd.CompType.Typeless).floatValue)
            for y in range(h) for x in range(w)]


def stage(ctrl, state, tex, st, short, d):
    refl = state.GetShaderReflection(st)
    if refl is None:
        return None
    enc = u.name(refl.encoding)
    code = "%s.%s" % (short, rdc_draw.EXT.get(enc, "bin"))
    u.write_bytes(os.path.join(d, code), refl.rawBytes)
    out = {"code": code, "encoding": enc, "cbuffers": [], "textures": [], "samplers": []}
    for ud in state.GetConstantBlocks(st, True):
        block = refl.constantBlocks[ud.access.index]
        desc = ud.descriptor
        entry = {"slot": block.fixedBindNumber, "size": desc.byteSize}
        if u.rid(desc.resource):
            entry["file"] = "%s-cb%d.bin" % (short, block.fixedBindNumber)
            data = ctrl.GetBufferData(desc.resource, desc.byteOffset, desc.byteSize)
            u.write_bytes(os.path.join(d, entry["file"]), data)
        out["cbuffers"].append(entry)
    for ud in state.GetReadOnlyResources(st, True):
        res = refl.readOnlyResources[ud.access.index]
        desc = ud.descriptor
        info = tex.info(desc.resource)
        if info is None:
            continue
        mip, sl = desc.firstMip, desc.firstSlice
        w, h = max(info["width"] >> mip, 1), max(info["height"] >> mip, 1)
        info.update({"slot": res.fixedBindNumber, "view_format": desc.format.Name(),
                     "texture_type": u.name(desc.textureType), "first_mip": mip,
                     "num_mips": desc.numMips, "first_slice": sl, "num_slices": desc.numSlices,
                     "files": []})
        if w * h <= TINY:
            info["texels"] = texels(ctrl, desc.resource, w, h, mip, sl)
        out["textures"].append(info)
    return out


def dump_one(ctrl, tex, state, action, path, api, d):
    os.makedirs(d, exist_ok=True)
    draw = rdc_draw.header(ctrl, action, path, api)
    for st, short in rdc_draw.STAGES:
        got = stage(ctrl, state, tex, st, short, d)
        if got is not None:
            draw["stages"][short] = got
    draw.update({"topology": u.name(state.GetPrimitiveTopology()), "vertex_buffers": [],
                 "layout": [], "targets": [], "consts_only": True})
    draw.update(rdc_draw.fixed_function(state))
    u.write_json(os.path.join(d, "draw.json"), draw)


def dump_all(ctrl, tex, leaves, out, limit):
    """Walks every draw in order; dumps the first of each (VS, PS) pair; index.json counts uses."""
    api = u.name(ctrl.GetAPIProperties().pipelineType)
    seen, index = {}, []
    draws = [(a, p) for a, p in leaves if a.flags & rd.ActionFlags.Drawcall]
    for n, (a, path) in enumerate(draws):
        if n % 1000 == 0:
            u.log("consts: draw", n, "of", len(draws), ";", len(index), "dumped")
        ctrl.SetFrameEvent(a.eventId, False)
        state = ctrl.GetPipelineState()
        key = tuple(u.rid(state.GetShader(st)) for st, _ in rdc_draw.STAGES)
        if key in seen:
            index[seen[key]]["uses"] += 1
            continue
        if len(index) >= limit:
            continue
        seen[key] = len(index)
        index.append({"eid": a.eventId, "path": path, "shaders": list(key), "uses": 1})
        dump_one(ctrl, tex, state, a, path, api, os.path.join(out, "consts", str(a.eventId)))
    u.write_json(os.path.join(out, "consts", "index.json"), index)
    u.log("consts:", len(index), "distinct shader pairs over", len(draws), "draws")
