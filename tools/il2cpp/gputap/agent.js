// Frida agent for tools/il2cpp/gputap/gputap.py (loaded after com.js): D3D11 function hooks
// found through a throwaway device + swap chain, shader bytecode by creation, and one armed
// frame of draws handed to the host at the next Present. See README.md.
'use strict';

let cm = null;
let cfg = null;
let st = null;                     // hot.c's writable state (see Vars there)
const VARS = ['armed', 'ctx', 'arena', 'arena_cap', 'arena_used', 'log', 'log_cap', 'log_used',
    'frame', 'seq', 'log_full', 'overflow', 'keep_n', 'keep_dropped'];
const v = name => st.vars.add(8 * VARS.indexOf(name));
const num = name => v(name).readU64().toNumber();
const t0 = Date.now();
const hooked = new Map();          // function address -> role
const shaders = new Map();         // shader object -> bytecode key
const sentKeys = new Set();
let ctx = NULL;
let armRequest = null;
let armed = null;
let presentDepth = 0;
let deferredLists = 0;
let frames = 0;

const DRAWS = [['Draw', 13], ['DrawIndexed', 12], ['DrawInstanced', 21], ['DrawIndexedInstanced', 20],
    ['DrawInstancedIndirect', 40], ['DrawIndexedInstancedIndirect', 39], ['DrawAuto', 38],
    ['Dispatch', 41], ['DispatchIndirect', 42]];
// Device Create*Shader slot -> [stage, index of the out pointer argument].
const CREATES = { 12: ['vs', 4], 13: ['gs', 4], 14: ['gs', 9], 15: ['ps', 4], 16: ['hs', 4], 17: ['ds', 4], 18: ['cs', 4] };

function attach(at, role, callbacks, data) {
    const prior = hooked.get(at.toString());
    if (prior !== undefined) {
        if (prior !== role) send({ type: 'alias', role, of: prior });
        return;
    }
    hooked.set(at.toString(), role);
    Interceptor.attach(at, callbacks, data);
}

function onShaderCreated(stage, outIndex) {
    return {
        onEnter(args) {
            this.code = args[1];
            this.len = args[2].toUInt32();
            this.out = args[outIndex];
        },
        onLeave(ret) {
            if (ret.toInt32() !== 0 || this.out.isNull() || this.code.isNull()) return;
            // DXBC container checksum (bytes 4..20) + length: unique without hashing every byte.
            const key = `${hex(this.code.add(4), 16)}-${this.len}`;
            shaders.set(this.out.readPointer().toString(), key);
            if (!sentKeys.has(key)) {
                sentKeys.add(key);
                send({ type: 'shader', key, stage }, this.code.readByteArray(this.len));
            }
        },
    };
}

// Hooks every role at the addresses this device/context's vtables hold (idempotent).
function adopt(dev, context) {
    attach(vfn(dev, 3), 'CreateBuffer', { onEnter: cm.create_enter, onLeave: cm.create_leave });
    for (const [slot, [stage, out]] of Object.entries(CREATES)) {
        attach(vfn(dev, Number(slot)), `Create${slot}`, onShaderCreated(stage, out));
    }
    DRAWS.forEach(([name, slot], kind) => attach(vfn(context, slot), name, { onEnter: cm.draw_enter }, ptr(kind)));
    attach(vfn(context, 14), 'Map', { onEnter: cm.map_enter, onLeave: cm.map_leave });
    attach(vfn(context, 15), 'Unmap', { onEnter: cm.unmap_enter });
    attach(vfn(context, 48), 'UpdateSubresource', { onEnter: cm.update_enter });
    attach(vfn(context, 58), 'ExecuteCommandList', { onEnter() { if (armed) deferredLists++; } });
    const c1 = qi(context, IID.context1);
    if (!c1.isNull()) {
        attach(vfn(c1, 116), 'UpdateSubresource1', { onEnter: cm.update_enter });
        release(c1);
    }
}

function hookPresent(swap) {
    const cb = {
        onEnter(args) {
            presentDepth++;
            // DXGI_PRESENT_TEST presents nothing; nested Present/Present1 is one frame.
            if (presentDepth === 1 && !(args[2].toUInt32() & 1)) onPresent(args[0]);
        },
        onLeave() { presentDepth--; },
    };
    attach(vfn(swap, 8), 'Present', cb);
    const s1 = qi(swap, IID.swapchain1);
    if (!s1.isNull()) {
        attach(vfn(s1, 22), 'Present1', cb);
        release(s1);
    }
}

// A hidden STATIC window and a throwaway device + swap chain: their vtables locate the
// functions every device of the process shares.
function dummy() {
    const user32 = Module.load('user32.dll');
    const d3d11 = Module.load('d3d11.dll');
    Module.load('dxgi.dll');
    const createWindow = new NativeFunction(user32.getExportByName('CreateWindowExW'), 'pointer',
        ['uint32', 'pointer', 'pointer', 'uint32', 'int', 'int', 'int', 'int', 'pointer', 'pointer', 'pointer', 'pointer']);
    const destroyWindow = new NativeFunction(user32.getExportByName('DestroyWindow'), 'int', ['pointer']);
    const create = new NativeFunction(d3d11.getExportByName('D3D11CreateDeviceAndSwapChain'), 'int32',
        ['pointer', 'int', 'pointer', 'uint32', 'pointer', 'uint32', 'uint32', 'pointer', 'pointer', 'pointer', 'pointer', 'pointer']);
    const hwnd = createWindow(0, Memory.allocUtf16String('STATIC'), Memory.allocUtf16String('gputap'),
        0x00CF0000, 0, 0, 64, 64, NULL, NULL, NULL, NULL);
    if (hwnd.isNull()) throw new Error('CreateWindowExW failed');
    const desc = Memory.alloc(72);
    desc.writeU32(64); desc.add(4).writeU32(64); desc.add(16).writeU32(28);  // R8G8B8A8_UNORM
    desc.add(28).writeU32(1);                                                 // SampleDesc.Count
    desc.add(36).writeU32(0x20); desc.add(40).writeU32(1);                    // render target, 1 buffer
    desc.add(48).writePointer(hwnd); desc.add(56).writeU32(1);                // windowed
    const [ps, pd, pc] = [Memory.alloc(8), Memory.alloc(8), Memory.alloc(8)];
    let hr = -1;
    for (const driver of [1, 5]) {  // hardware, else WARP
        hr = create(NULL, driver, NULL, 0, NULL, 0, 7, desc, ps, pd, NULL, pc);
        if (hr === 0) break;
    }
    if (hr !== 0) {
        destroyWindow(hwnd);
        throw new Error(`D3D11CreateDeviceAndSwapChain: ${hr}`);
    }
    const [swap, dev, context] = [ps.readPointer(), pd.readPointer(), pc.readPointer()];
    adopt(dev, context);
    hookPresent(swap);
    [swap, context, dev].forEach(release);
    destroyWindow(hwnd);
    return d3d11;
}

// Devices the client creates after an early attach: hook their vtables before shaders exist.
function hookDeviceCreation(d3d11) {
    for (const [name, devAt, ctxAt] of [['D3D11CreateDevice', 7, 9], ['D3D11CreateDeviceAndSwapChain', 9, 11]]) {
        Interceptor.attach(d3d11.getExportByName(name), {
            onEnter(args) { this.dev = args[devAt]; this.ctx = args[ctxAt]; },
            onLeave(ret) {
                if (ret.toInt32() !== 0 || this.dev.isNull() || this.ctx.isNull()) return;
                const [d, c] = [this.dev.readPointer(), this.ctx.readPointer()];
                if (!d.isNull() && !c.isNull()) adopt(d, c);
                send({ type: 'device', via: name, early: true });
            },
        });
    }
}

// Attached during client startup, LoadLibrary/CreateWindow fail ("system error"): hook device
// creation when d3d11.dll loads, and retry the dummy (Present's address) until it succeeds.
function watchD3D11() {
    const loaded = Process.findModuleByName('d3d11.dll');
    if (loaded !== null) hookDeviceCreation(loaded);
    else {
        const obs = Process.attachModuleObserver({ onAdded(m) {
            if (m.name.toLowerCase() === 'd3d11.dll') hookDeviceCreation(m);
        } });
        send({ type: 'd3d11', waiting: true, observer: obs !== null });
    }
    const retry = setInterval(() => {
        try {
            dummy();
            clearInterval(retry);
            send({ type: 'dummy', ok: true });
        } catch (e) {
            send({ type: 'dummy', ok: false, error: e.message });
        }
    }, 1000);
}

// The swap chain's device and its immediate context: the only context gputap records.
function resolveContext(swap) {
    const pd = Memory.alloc(8);
    if (vcall(swap, 7, 'int32', ['pointer', 'pointer'], IID.device, pd) !== 0) return;
    const dev = pd.readPointer();
    const pc = Memory.alloc(8);
    vcall(dev, 40, 'void', ['pointer'], pc);
    const c = pc.readPointer();
    adopt(dev, c);
    if (!c.equals(ctx)) send({ type: 'context', at: c.toString() });
    ctx = c;
    v('ctx').writePointer(c);
    release(c);
    release(dev);
}

function onPresent(swap) {
    frames++;
    if (ctx.isNull()) resolveContext(swap);
    if (armed !== null) finishFrame();
    else if (armRequest !== null) startFrame(swap);
}

function startFrame(swap) {
    resolveContext(swap);
    if (st.log === undefined) {
        st.log = pages(cfg.logMb * 1024 * 1024);
        v('log').writePointer(st.log);
        v('log_cap').writeU64(cfg.logMb * 1024 * 1024);
    }
    new NativeFunction(cm.gt_begin, 'void', [])();
    deferredLists = 0;
    armed = { scene: armRequest, start: Date.now() };
    armRequest = null;
    v('armed').writeU64(1);
}

const STATE_SIZE = { 4: 264, 5: 52, 6: 40 };

function finishFrame() {
    v('armed').writeU64(0);
    const n = num('keep_n');
    const objects = {};
    for (let i = 0; i < n; i++) {
        const o = st.keep.add(8 * i).readPointer();
        const kind = st.keepKind.add(4 * i).readU32();
        try {
            if (kind === 1) objects[o] = { kind: 'srv', ...describeView(o, SRV_DIM) };
            else if (kind === 2) objects[o] = { kind: 'rtv', ...describeView(o, RTV_DIM) };
            else if (kind === 3) objects[o] = { kind: 'dsv', ...describeView(o, DSV_DIM) };
            else if (kind === 7) objects[o] = { kind: 'cbuffer', ...readBack(ctx, o) };
            else objects[o] = { kind: ['', '', '', '', 'blend', 'depth', 'raster'][kind], desc: describeState(o, STATE_SIZE[kind]) };
        } catch (e) {
            objects[o] = { kind: 'error', error: e.message };
        }
        release(o);
    }
    const used = num('log_used');
    const stats = { draws: num('seq'), log_bytes: used, log_full: num('log_full'),
        shadow_overflow: num('overflow'), keep_dropped: num('keep_dropped'),
        arena_bytes: num('arena_used'), deferred_lists: deferredLists,
        frame_ms: Date.now() - armed.start, shaders_known: shaders.size };
    const known = {};
    for (const [p, k] of shaders) known[p] = k;
    send({ type: 'frame', scene: armed.scene, t_ms: armed.start - t0, stats, objects, shaders: known },
        st.log.readByteArray(used));
    armed = null;
}

rpc.exports = {
    init(c) {
        cfg = c;
        const eac = Process.enumerateModules().map(m => m.name).filter(n => /anticheat/i.test(n));
        if (eac.length > 0) return { refused: eac };
        // Sizes match SH_CAP, SEEN_CAP, PENDING and the structs in hot.c.
        st = { vars: pages(8 * VARS.length), shadow: pages(65536 * 40), seen: pages(32768 * 8),
            pend: pages(64 * 24), keep: pages(32768 * 8), keepKind: pages(32768 * 4),
            arena: pages(c.arenaMb * 1024 * 1024) };
        cm = new CModule(c.hot, { gt: st.vars, gt_shadow: st.shadow, gt_seen: st.seen,
            gt_pend: st.pend, gt_keep: st.keep, gt_keep_kind: st.keepKind });
        v('arena').writePointer(st.arena);
        v('arena_cap').writeU64(c.arenaMb * 1024 * 1024);
        watchD3D11();
        return { refused: null, hooks: Object.fromEntries([...hooked].map(([a, r]) => [r, a])) };
    },
    arm(scene) {
        if (armRequest !== null || armed !== null) return false;
        armRequest = scene;
        return true;
    },
    status() {
        return { frames, armed: armed !== null, pending: armRequest, shaders: shaders.size,
            context: ctx.toString(), hooks: hooked.size };
    },
};
