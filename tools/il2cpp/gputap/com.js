// COM/D3D11 helpers for agent.js (the host concatenates com.js + agent.js into one script).
'use strict';

const fnCache = new Map();

// Whole pages: Frida maps them raw, so they arrive zeroed (heap allocations do not).
function pages(n) {
    const ps = Process.pageSize;
    return Memory.alloc(Math.ceil(n / ps) * ps);
}

function vfn(obj, index) {
    return obj.readPointer().add(index * Process.pointerSize).readPointer();
}

// Calls vtable slot `index` of `obj`; NativeFunctions cached per address and signature.
function vcall(obj, index, ret, argTypes, ...args) {
    const at = vfn(obj, index);
    const key = `${at}|${ret}|${argTypes.join(',')}`;
    let f = fnCache.get(key);
    if (f === undefined) fnCache.set(key, f = new NativeFunction(at, ret, ['pointer', ...argTypes]));
    return f(obj, ...args);
}

function release(obj) {
    if (!obj.isNull()) vcall(obj, 2, 'uint32', []);
}

function guid(s) {
    const h = s.replace(/-/g, '');
    const g = Memory.alloc(16);
    g.writeU32(parseInt(h.slice(0, 8), 16));
    g.add(4).writeU16(parseInt(h.slice(8, 12), 16));
    g.add(6).writeU16(parseInt(h.slice(12, 16), 16));
    for (let i = 0; i < 8; i++) g.add(8 + i).writeU8(parseInt(h.slice(16 + 2 * i, 18 + 2 * i), 16));
    return g;
}

const IID = {
    device: guid('db6f6ddb-ac77-4e88-8253-819df9bbf140'),
    context1: guid('bb2c6faa-b5fb-4082-8e6b-388b8cfa90e1'),
    swapchain1: guid('790a45f7-0d42-4876-983a-0a55cfe6f4aa'),
    debugName: guid('429b8c22-9188-4b0c-8742-acb0bf85c200'),
};

// QueryInterface; NULL when unsupported. The caller releases.
function qi(obj, iid) {
    const out = Memory.alloc(8);
    out.writePointer(NULL);
    return vcall(obj, 0, 'int32', ['pointer', 'pointer'], iid, out) === 0 ? out.readPointer() : NULL;
}

function hex(p, n) {
    return Array.from(new Uint8Array(p.readByteArray(n)), b => b.toString(16).padStart(2, '0')).join('');
}

function debugName(res) {
    const size = Memory.alloc(4);
    size.writeU32(255);
    const buf = Memory.alloc(256);
    if (vcall(res, 4, 'int32', ['pointer', 'pointer', 'pointer'], IID.debugName, size, buf) !== 0) return null;
    const n = size.readU32();
    return n > 0 ? buf.readUtf8String(n).replace(/\0+$/, '') : null;
}

const SRV_DIM = ['', 'Buffer', '1D', '1DArray', '2D', '2DArray', '2DMS', '2DMSArray', '3D', 'Cube', 'CubeArray', 'BufferEx'];
const RTV_DIM = ['', 'Buffer', '1D', '1DArray', '2D', '2DArray', '2DMS', '2DMSArray', '3D'];
const DSV_DIM = ['', '1D', '1DArray', '2D', '2DArray', '2DMS', '2DMSArray'];

// A view (SRV/RTV/DSV: GetResource = slot 7, GetDesc = slot 8) as the schema's texture
// encoding plus view details; `format` is the DXGI_FORMAT number (the host names it).
function describeView(view, dims) {
    const desc = Memory.alloc(64);
    vcall(view, 8, 'void', ['pointer'], desc);
    const out = { view_format: desc.readU32(), dim: dims[desc.add(4).readU32()] || null };
    const pr = Memory.alloc(8);
    vcall(view, 7, 'void', ['pointer'], pr);
    const res = pr.readPointer();
    if (res.isNull()) return out;
    try {
        const t = Memory.alloc(4);
        vcall(res, 7, 'void', ['pointer'], t);
        const kind = t.readU32();
        const d = Memory.alloc(64);
        vcall(res, 10, 'void', ['pointer'], d);
        const u = i => d.add(4 * i).readU32();
        if (kind === 1) Object.assign(out, { width: u(0), height: 1, format: out.view_format, stride: u(5) });
        else if (kind === 2) Object.assign(out, { width: u(0), height: 1, mips: u(1), slices: u(2), format: u(3) });
        else if (kind === 3) Object.assign(out, { width: u(0), height: u(1), mips: u(2), slices: u(3), format: u(4), samples: u(5) });
        else if (kind === 4) Object.assign(out, { width: u(0), height: u(1), depth: u(2), mips: u(3), format: u(4) });
        out.name = debugName(res);
        out.resource = res.toString();
    } finally {
        release(res);
    }
    return out;
}

// ID3D11{Blend,DepthStencil,Rasterizer}State::GetDesc (slot 7) as hex bytes; the host hashes.
function describeState(obj, size) {
    const d = Memory.alloc(size);
    vcall(obj, 7, 'void', ['pointer'], d);
    return hex(d, size);
}

// A constant buffer whose contents were never written since attach, copied through a staging
// buffer (D3D11_USAGE_STAGING = 3, CPU_ACCESS_READ = 0x20000) on the immediate context.
function readBack(ctx, buf) {
    const bd = Memory.alloc(24);
    vcall(buf, 10, 'void', ['pointer'], bd);
    const size = bd.readU32();
    const pdev = Memory.alloc(8);
    vcall(ctx, 3, 'void', ['pointer'], pdev);
    const dev = pdev.readPointer();
    const sd = Memory.alloc(24);
    sd.writeU32(size); sd.add(4).writeU32(3); sd.add(8).writeU32(0);
    sd.add(12).writeU32(0x20000); sd.add(16).writeU32(0); sd.add(20).writeU32(0);
    const ps = Memory.alloc(8);
    let hexBytes = null;
    if (vcall(dev, 3, 'int32', ['pointer', 'pointer', 'pointer'], sd, NULL, ps) === 0) {
        const stg = ps.readPointer();
        vcall(ctx, 47, 'void', ['pointer', 'pointer'], stg, buf);
        const m = Memory.alloc(16);
        if (vcall(ctx, 14, 'int32', ['pointer', 'uint32', 'uint32', 'uint32', 'pointer'], stg, 0, 1, 0, m) === 0) {
            hexBytes = hex(m.readPointer(), size);
            vcall(ctx, 15, 'void', ['pointer', 'uint32'], stg, 0);
        }
        release(stg);
    }
    release(dev);
    return { size, bytes: hexBytes };
}
