"""Shared helpers for the RenderDoc scripts run under `qrenderdoc --python` (docs/client/FIDELITY.md
§ RenderDoc). qrenderdoc's embedded Python defines no `__file__` and no argv, its stdout goes
nowhere, and the UI stays open unless the script exits: so scripts take their inputs from the
environment, log to a file and leave through `run_main`.
"""

import json
import os
import traceback

import renderdoc as rd

_log = None


def log(*parts):
    line = " ".join(str(p) for p in parts)
    if _log is not None:
        _log.write(line + "\n")
        _log.flush()


def run_main(main, log_path):
    """Runs `main()`, logging to `log_path`; exits the process with its code (1 on an exception)."""
    global _log
    os.makedirs(os.path.dirname(os.path.abspath(log_path)), exist_ok=True)
    _log = open(log_path, "w", encoding="utf-8")
    code = 1
    try:
        code = main() or 0
    except BaseException:
        log(traceback.format_exc())
    finally:
        log("exit", code)
        _log.close()
        os._exit(code)


def safe(name, n=60):
    return "".join(c if c.isalnum() or c in "-_" else "_" for c in name)[:n].strip("_") or "_"


def rid(r):
    """ResourceId as an int (0 = null)."""
    digits = "".join(c for c in str(r) if c.isdigit())
    return int(digits) if digits else 0


def name(v):
    """Enum or value as JSON: enums by name."""
    n = getattr(v, "name", None)
    return n if isinstance(n, str) else v


def todict(o, depth=2):
    """Public, non-callable attributes of a RenderDoc struct as JSON-able values."""
    if isinstance(o, (bool, int, float, str)) or o is None:
        return name(o)
    if depth == 0:
        return str(o)
    if isinstance(o, (list, tuple)):
        return [todict(x, depth - 1) for x in o]
    if hasattr(o, "name") and isinstance(getattr(o, "name"), str) and hasattr(o, "value"):
        return o.name
    out = {}
    for k in dir(o):
        if k.startswith("_") or k == "this" or k == "thisown":
            continue
        try:
            v = getattr(o, k)
        except Exception:
            continue
        if callable(v):
            continue
        if isinstance(v, rd.ResourceId):
            out[k] = rid(v)
        else:
            out[k] = todict(v, depth - 1)
    return out


def finite(v):
    """JSON has no NaN/inf (Python writes them anyway; strict readers reject the file)."""
    if isinstance(v, float) and (v != v or v in (float("inf"), float("-inf"))):
        return str(v)
    if isinstance(v, dict):
        return {k: finite(x) for k, x in v.items()}
    if isinstance(v, (list, tuple)):
        return [finite(x) for x in v]
    return v


def write_json(path, value):
    os.makedirs(os.path.dirname(os.path.abspath(path)), exist_ok=True)
    with open(path, "w", encoding="utf-8") as f:
        json.dump(finite(value), f, indent=1, allow_nan=False)


def write_bytes(path, data):
    os.makedirs(os.path.dirname(os.path.abspath(path)), exist_ok=True)
    with open(path, "wb") as f:
        f.write(bytes(data))


def open_replay(path):
    cap = rd.OpenCaptureFile()
    res = cap.OpenFile(path, "", None)
    if not res.OK():
        raise SystemExit("cannot open %s: %s" % (path, res.Message()))
    res, ctrl = cap.OpenCapture(rd.ReplayOptions(), None)
    if not res.OK():
        raise SystemExit("cannot replay %s: %s" % (path, res.Message()))
    return cap, ctrl


class Textures:
    """Texture descriptions and debug names by resource id."""

    def __init__(self, ctrl):
        self.ctrl = ctrl
        self.desc = {rid(t.resourceId): t for t in ctrl.GetTextures()}
        self.names = {rid(r.resourceId): r.name for r in ctrl.GetResources()}

    def info(self, r):
        t = self.desc.get(rid(r))
        if t is None:
            return None
        return {"resource": rid(r), "name": self.names.get(rid(r), ""), "format": t.format.Name(),
                "comp_type": name(t.format.compType), "width": t.width, "height": t.height,
                "mips": t.mips, "slices": t.arraysize, "samples": t.msSamp, "cubemap": t.cubemap,
                "swap": bool(t.creationFlags & rd.TextureCategory.SwapBuffer)}

    def save_exr(self, r, path, cast=None):
        """Mip 0, slice 0 as EXR (float; RenderDoc converts every format, depth included). A
        TYPELESS texture is saved as UNORM unless `cast` (a CompType: the bound view's) is given."""
        save = rd.TextureSave()
        save.resourceId = r
        if cast is not None:
            save.typeCast = cast
        save.destType = rd.FileType.EXR
        save.mip = 0
        save.slice.sliceIndex = 0
        save.alpha = rd.AlphaMapping.Preserve
        os.makedirs(os.path.dirname(os.path.abspath(path)), exist_ok=True)
        res = self.ctrl.SaveTexture(save, path)
        if not res.OK():
            log("save failed", path, res.Message())
            return False
        return True

    def save_raw(self, r, path, mip=0, slice_=0):
        """One subresource's bytes in the texture's own format (block-compressed stays blocks)."""
        data = self.ctrl.GetTextureData(r, rd.Subresource(mip, slice_, 0))
        write_bytes(path, data)
        return len(data)
