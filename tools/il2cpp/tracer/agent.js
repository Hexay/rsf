// Frida agent for tools/il2cpp/tracer/trace.py: once Unity fills an icall slot, replaces the
// native function it points to with a logging wrapper; aggregates in-process (last value, count,
// callers per setter/object/property) and hands snapshots to the host over RPC.
'use strict';

const TYPES = { id: 'int', i: 'int', sub: 'int', f: 'float', v4: 'pointer', m4: 'pointer',
    p: 'pointer', self: 'pointer', span: 'pointer' };
const MAX_CALLERS = 4;
const MAX_SERIES = 50000;

let cfg = null;
let refused = null;
// Names to look up with the original PropertyToID on the game's main thread (from inside a
// hooked setter): ids registered before attach get their names this way.
let toResolve = [];
let propertyToId = null;
const RESOLVE_PER_CALL = 64;
const names = {};
const entries = new Map();
const series = new Map();
const hookedFns = new Map();
const t0 = Date.now();

function where(addr) {
    const m = Process.findModuleByAddress(addr);
    return m ? `${m.name}+0x${addr.sub(m.base).toString(16)}` : addr.toString();
}

function readSpan(p) {
    const n = p.add(8).readS32();
    return n > 0 && n < 4096 ? p.readPointer().readUtf16String(n) : '';
}

function floats(p, n) {
    const out = [];
    for (let i = 0; i < n; i++) out.push(p.add(4 * i).readFloat());
    return out;
}

function decode(t, a, r) {
    const d = { self: null, id: null, value: null };
    t.args.forEach((k, i) => {
        const v = a[i];
        if (k === 'self') d.self = v.toString();
        else if (k === 'id') d.id = v;
        else if (k === 'f' || k === 'i') d.value = v;
        else if (k === 'v4') d.value = floats(v, 4);
        else if (k === 'm4') d.value = floats(v, 16);
        else if (k === 'span') d.id = readSpan(v);
        // CommandBuffer compute params: the shader, not the buffer, owns the value.
        else if (k === 'p' && t.kind === 'compute') d.self = v.toString();
        else if (k === 'p') d.value = v.toString();
    });
    if (t.kind === 'keyword_on' || t.kind === 'keyword_off') d.value = t.kind === 'keyword_on';
    if (t.kind === 'name') d.value = r;
    return d;
}

function resolveSome() {
    const span = Memory.alloc(16);
    for (const nm of toResolve.splice(0, RESOLVE_PER_CALL)) {
        const s = Memory.allocUtf16String(nm);
        span.writePointer(s);
        span.add(8).writeS32(nm.length);
        names[propertyToId(span)] = nm;
    }
}

function record(t, a, r, ctx) {
    if (toResolve.length > 0 && propertyToId !== null && t.kind === 'global') resolveSome();
    const d = decode(t, a, r);
    if (t.kind === 'name') {
        names[r] = d.id;
        return;
    }
    const kind = t.kind.startsWith('keyword') ? 'keyword' : t.kind;
    const key = `${kind}|${d.self || ''}|${d.id}`;
    let e = entries.get(key);
    if (e === undefined) {
        e = { kind, fn: t.name, self: d.self, id: d.id, count: 0, callers: new Set(),
            backtrace: Thread.backtrace(ctx.context, Backtracer.FUZZY).slice(0, 6).map(where) };
        entries.set(key, e);
    }
    const changed = JSON.stringify(e.value) !== JSON.stringify(d.value);
    e.value = d.value;
    e.count++;
    if (e.callers.size < MAX_CALLERS) e.callers.add(where(ctx.returnAddress));
    const nm = typeof d.id === 'number' ? names[d.id] : d.id;
    if (changed && cfg.series.includes(nm)) {
        let s = series.get(key);
        if (s === undefined) series.set(key, s = []);
        if (s.length < MAX_SERIES) s.push([Date.now() - t0, d.value]);
    }
}

function hook(t, fn) {
    const prior = hookedFns.get(fn.toString());
    if (prior !== undefined) {
        send({ type: 'alias', name: t.name, of: prior });
        return;
    }
    hookedFns.set(fn.toString(), t.name);
    const sig = t.args.map(k => TYPES[k]);
    const ret = t.kind === 'name' ? 'int' : 'void';
    const orig = new NativeFunction(fn, ret, sig);
    if (t.kind === 'name') propertyToId = orig;
    Interceptor.replace(fn, new NativeCallback(function (...a) {
        const r = orig(...a);
        try {
            record(t, a, r, this);
        } catch (e) {
            // A bad read must never take the game down; the count of misses is enough.
            t.errors = (t.errors || 0) + 1;
        }
        return ret === 'int' ? r : undefined;
    }, ret, sig));
    send({ type: 'hooked', name: t.name, at: where(fn) });
}

function installPending() {
    const ga = Process.findModuleByName('GameAssembly.dll');
    if (ga === null) return;
    for (const t of cfg.targets) {
        if (t.done) continue;
        const fn = ga.base.add(t.slot_rva).readPointer();
        if (!fn.isNull()) {
            t.done = true;
            hook(t, fn);
        }
    }
}

function snapshot() {
    const out = [];
    for (const e of entries.values()) {
        out.push({ kind: e.kind, fn: e.fn, self: e.self, id: e.id,
            name: typeof e.id === 'number' ? (names[e.id] || null) : e.id,
            value: e.value, count: e.count, callers: [...e.callers], backtrace: e.backtrace });
    }
    const s = {};
    for (const [k, v] of series) s[k] = v;
    const errors = {};
    for (const t of cfg.targets) if (t.errors) errors[t.name] = t.errors;
    return { ms: Date.now() - t0, names, entries: out, series: s, errors,
        pending: cfg.targets.filter(t => !t.done).map(t => t.name) };
}

rpc.exports = {
    init(c) {
        cfg = c;
        const eac = Process.enumerateModules().map(m => m.name).filter(n => /anticheat/i.test(n));
        if (eac.length > 0) {
            refused = eac;
            return { refused: eac };
        }
        toResolve = c.candidates || [];
        installPending();
        setInterval(installPending, 200);
        return { refused: null };
    },
    snapshot,
};
