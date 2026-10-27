// Setter tracer: replaces each target icall's native function with a logging wrapper the moment
// il2cpp resolves it (so its first call is seen), or once its slot is filled when attached later;
// aggregates in-process (last value, count, callers per setter/object/property).
'use strict';

const TYPES = { id: 'int', i: 'int', sub: 'int', f: 'float', v4: 'pointer', m4: 'pointer',
    p: 'pointer', self: 'pointer', span: 'pointer' };
const MAX_CALLERS = 4;
const MAX_SERIES = 50000;

let cfg = null;
// Names to look up with the original PropertyToID on the game's main thread (from inside a
// hooked setter): ids registered before attach get their names this way.
let toResolve = [];
let propertyToId = null;
const RESOLVE_PER_CALL = 64;
const names = {};
const entries = new Map();
const series = new Map();
const hookedFns = new Map();
const targetsByIcall = new Map();
let mainPumps = 0;
const t0 = Date.now();
const gameAssembly = () => Process.findModuleByName('GameAssembly.dll');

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

function propertyId(nm) {
    const span = Memory.alloc(16);
    const s = Memory.allocUtf16String(nm);
    span.writePointer(s);
    span.add(8).writeS32(nm.length);
    const id = propertyToId(span);
    names[id] = nm;
    return id;
}

function resolveSome() {
    for (const nm of toResolve.splice(0, RESOLVE_PER_CALL)) propertyId(nm);
}

function record(t, a, r, ctx) {
    if (t.kind === 'global' && Process.getCurrentThreadId() === mainThreadId()) {
        mainPumps++;
        if (toResolve.length > 0 && propertyToId !== null) resolveSome();
        pumpState();
    }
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
    e.fn = t.name;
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
    t.done = true;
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

// il2cpp_resolve_icall is a jmp to the resolver every icall wrapper calls (targets.py checks).
function resolverFn() {
    let fn = gameAssembly().getExportByName('il2cpp_resolve_icall');
    const ins = Instruction.parse(fn);
    if (ins.mnemonic === 'jmp') fn = ptr(ins.opStr);
    return fn;
}

// The wrapper stores the resolved pointer and calls it right after this returns, so the replace
// must be committed (flush) before onLeave ends.
function hookResolver() {
    for (const t of cfg.targets) targetsByIcall.set(t.icall, t);
    Interceptor.attach(resolverFn(), {
        onEnter(args) { this.name = args[0]; },
        onLeave(ret) {
            if (ret.isNull()) return;
            try {
                const t = targetsByIcall.get(this.name.readCString());
                if (t !== undefined && !t.done) {
                    hook(t, ret);
                    Interceptor.flush();
                }
            } catch (e) {
                send({ type: 'resolver_error', error: String(e) });
            }
        },
    });
}

function installPending() {
    const ga = gameAssembly();
    if (ga === null) return;
    for (const t of cfg.targets) {
        if (t.done) continue;
        const fn = ga.base.add(t.slot_rva).readPointer();
        if (!fn.isNull()) hook(t, fn);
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
        pending: cfg.targets.filter(t => !t.done).map(t => t.name), main_thread_pumps: mainPumps,
        dumps_pending: dumpQueue.length + (job === null ? 0 : 1) };
}
