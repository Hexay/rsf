"""One draw of a RenderDoc capture, dumped so it can be replayed outside the game
(`shader-oracle replay`, docs/client/FIDELITY.md § Captured draws): shader bytecode and
disassembly, every bound constant buffer's exact bytes, every bound texture subresource in its
own format, samplers, vertex/index buffers with the input layout, fixed-function state, and each
render target and the depth target just before and just after the draw.

draws/<eid>/draw.json indexes the files beside it; offsets/strides are bytes, slots are the
shader registers (b/t/s) and the input-assembler slots.
"""

import os

import renderdoc as rd
import rdcutil as u

STAGES = [(rd.ShaderStage.Vertex, "vs"), (rd.ShaderStage.Pixel, "ps")]
EXT = {"DXBC": "dxbc", "DXIL": "dxil", "SPIRV": "spv"}


def shader(ctrl, state, stage, short, d):
    refl = state.GetShaderReflection(stage)
    if refl is None:
        return None
    pipe = state.GetGraphicsPipelineObject()
    enc = u.name(refl.encoding)
    code = "%s.%s" % (short, EXT.get(enc, "bin"))
    u.write_bytes(os.path.join(d, code), refl.rawBytes)
    target = ctrl.GetDisassemblyTargets(True)[0]
    with open(os.path.join(d, short + ".asm"), "w", encoding="utf-8") as f:
        f.write(ctrl.DisassembleShader(pipe, refl, target))
    out = {"code": code, "encoding": enc, "entry": refl.entryPoint,
           "inputs": [u.todict(p) for p in refl.inputSignature],
           "outputs": [u.todict(p) for p in refl.outputSignature],
           "cbuffers": [], "textures": [], "samplers": []}
    for ud in state.GetConstantBlocks(stage, True):
        block = refl.constantBlocks[ud.access.index]
        desc = ud.descriptor
        entry = {"slot": block.fixedBindNumber, "space": block.fixedBindSetOrSpace,
                 "name": block.name, "size": desc.byteSize, "offset": desc.byteOffset}
        if u.rid(desc.resource):
            data = ctrl.GetBufferData(desc.resource, desc.byteOffset, desc.byteSize)
            entry["file"] = "%s-cb%d.bin" % (short, block.fixedBindNumber)
            u.write_bytes(os.path.join(d, entry["file"]), data)
            # Reflection names exist only when the bytecode carries them (Unity strips RDEF).
            try:
                vals = ctrl.GetCBufferVariableContents(pipe, refl.resourceId, stage, refl.entryPoint,
                                                       ud.access.index, desc.resource,
                                                       desc.byteOffset, desc.byteSize)
                entry["variables"] = {v.name: list(v.value.f32v[:v.rows * v.columns]) for v in vals}
            except Exception as e:
                entry["variables_error"] = str(e)
        out["cbuffers"].append(entry)
    return refl, out


def textures(state, tex, refl, stage, short, d, out):
    for ud in state.GetReadOnlyResources(stage, True):
        res = refl.readOnlyResources[ud.access.index]
        desc = ud.descriptor
        info = tex.info(desc.resource)
        if info is None:
            continue
        info.update({"slot": res.fixedBindNumber, "space": res.fixedBindSetOrSpace,
                     "binding": res.name, "view_format": desc.format.Name(),
                     "texture_type": u.name(desc.textureType), "first_mip": desc.firstMip,
                     "num_mips": desc.numMips, "first_slice": desc.firstSlice,
                     "num_slices": desc.numSlices, "files": []})
        mips = range(desc.firstMip, desc.firstMip + max(desc.numMips, 1))
        slices = range(desc.firstSlice, desc.firstSlice + max(desc.numSlices, 1))
        for s in slices:
            for m in mips:
                rel = "tex/%s-t%d-s%d-m%d.bin" % (short, res.fixedBindNumber, s, m)
                tex.save_raw(desc.resource, os.path.join(d, rel), m, s)
                info["files"].append({"slice": s, "mip": m, "file": rel})
        out["textures"].append(info)
    for ud in state.GetSamplers(stage, True):
        smp = refl.samplers[ud.access.index]
        out["samplers"].append({"slot": smp.fixedBindNumber, "state": u.todict(ud.sampler, 3)})


def geometry(ctrl, state, d, api):
    ib = state.GetIBuffer()
    out = {"topology": u.name(state.GetPrimitiveTopology()), "vertex_buffers": [], "layout": []}
    if u.rid(ib.resourceId):
        u.write_bytes(os.path.join(d, "ib.bin"), ctrl.GetBufferData(ib.resourceId, ib.byteOffset, 0))
        out["index_buffer"] = {"file": "ib.bin", "stride": ib.byteStride}
    for slot, vb in enumerate(state.GetVBuffers()):
        if not u.rid(vb.resourceId):
            continue
        rel = "vb%d.bin" % slot
        u.write_bytes(os.path.join(d, rel), ctrl.GetBufferData(vb.resourceId, vb.byteOffset, 0))
        out["vertex_buffers"].append({"slot": slot, "file": rel, "stride": vb.byteStride})
    if api == "D3D11":
        for l in ctrl.GetD3D11PipelineState().inputAssembly.layouts:
            out["layout"].append({"semantic": l.semanticName, "index": l.semanticIndex,
                                  "slot": l.inputSlot, "offset": l.byteOffset,
                                  "format": l.format.Name(), "per_instance": l.perInstance,
                                  "step_rate": l.instanceDataStepRate})
    else:
        for a in state.GetVertexInputs():
            out["layout"].append({"semantic": a.name, "index": 0, "slot": a.vertexBuffer,
                                  "offset": a.byteOffset, "format": a.format.Name(),
                                  "per_instance": a.perInstance, "step_rate": a.instanceRate})
    return out


def fixed_function(state):
    vp, sc = state.GetViewport(0), state.GetScissor(0)
    ds, rs = state.GetDepthTestState(), state.GetRasterState()
    return {
        "viewport": [vp.x, vp.y, vp.width, vp.height, vp.minDepth, vp.maxDepth],
        "scissor": [sc.x, sc.y, sc.width, sc.height, sc.enabled],
        "raster": {"fill": u.name(rs.fillMode), "cull": u.name(rs.cullMode), "front_ccw": rs.frontCCW},
        "depth": {"enable": ds.depthEnable, "write": ds.depthWrites, "func": u.name(ds.depthFunction)},
        "stencil": state.IsStencilTestEnabled(),
        "blend": [u.todict(b, 3) for b in state.GetColorBlends()],
        "blend_factor": list(state.GetBlendFactor()),
    }


def targets(ctrl, tex, state, eid, d):
    """Every bound target before (state after eid - 1) and after the draw: raw bytes + EXR."""
    bound = [("rt%d" % i, t.resource) for i, t in enumerate(state.GetOutputTargets()) if u.rid(t.resource)]
    depth = state.GetDepthTarget()
    if u.rid(depth.resource):
        bound.append(("depth", depth.resource))
    out = []
    for when, at in (("before", eid - 1), ("after", eid)):
        ctrl.SetFrameEvent(at, True)
        for slot, r in bound:
            tex.save_raw(r, os.path.join(d, "%s-%s.bin" % (slot, when)))
            tex.save_exr(r, os.path.join(d, "%s-%s.exr" % (slot, when)))
    for slot, r in bound:
        info = tex.info(r)
        info.update({"slot": slot, "before": "%s-before.bin" % slot, "after": "%s-after.bin" % slot})
        out.append(info)
    return out


def header(ctrl, action, path, api):
    return {"eid": action.eventId, "api": api, "name": action.GetName(ctrl.GetStructuredFile()),
            "path": path, "indexed": bool(action.flags & rd.ActionFlags.Indexed),
            "num_indices": action.numIndices, "num_instances": action.numInstances,
            "index_offset": action.indexOffset, "base_vertex": action.baseVertex,
            "vertex_offset": action.vertexOffset, "instance_offset": action.instanceOffset,
            "stages": {}}


def dump(ctrl, tex, action, path, d):
    eid = action.eventId
    os.makedirs(d, exist_ok=True)
    api = u.name(ctrl.GetAPIProperties().pipelineType)
    ctrl.SetFrameEvent(eid, True)
    state = ctrl.GetPipelineState()
    draw = header(ctrl, action, path, api)
    for stage, short in STAGES:
        got = shader(ctrl, state, stage, short, d)
        if got is None:
            continue
        refl, out = got
        textures(state, tex, refl, stage, short, d, out)
        draw["stages"][short] = out
    draw.update(geometry(ctrl, state, d, api))
    draw.update(fixed_function(state))
    draw["targets"] = targets(ctrl, tex, state, eid, d)
    u.write_json(os.path.join(d, "draw.json"), draw)
    u.log("draw", eid, draw["name"], "->", d)
