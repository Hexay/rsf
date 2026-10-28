// State dump jobs: queued by RPC, run as small tasks inside hooked main-thread setters (Unity's
// API is main-thread only), then stringified and sent off-thread. stateCfg.budget_ms per 16 ms
// window spreads a dump over frames; 0 runs it in one go (one frame's values, one hitch).
'use strict';

const WINDOW_MS = 16;
const CHUNK_CHARS = 1 << 20;
const MAT_BATCH = 4, KW_BATCH = 512, GLOBAL_BATCH = 64;
let stateCfg = null;
let gettersBound = false;
let dumpSeq = 0;
const dumpQueue = [];
let job = null;
let win = 0, spent = 0;

function requestDump(scene) {
    dumpQueue.push({ id: ++dumpSeq, scene });
    return dumpSeq;
}

function firstCaller(e) {
    return e.callers.size > 0 ? e.callers.values().next().value : e.fn;
}

// Every global name vanilla sets (this session's trace, then earlier traces) with its type.
function globalList() {
    const out = new Map();
    for (const e of entries.values()) {
        if ((e.kind !== 'global' && e.kind !== 'cmd_global') || names[e.id] === undefined) continue;
        const prior = out.get(names[e.id]);
        if (prior === undefined || (prior.kind !== 'global' && e.kind === 'global')) {
            out.set(names[e.id], { id: e.id, type: setterType(e.fn), by: firstCaller(e), kind: e.kind });
        }
    }
    const ids = {};
    for (const [id, nm] of Object.entries(names)) ids[nm] = Number(id);
    for (const [nm, type] of Object.entries(stateCfg.global_types || {})) {
        if (!out.has(nm)) out.set(nm, { id: ids[nm] !== undefined ? ids[nm] : propertyId(nm), type, by: null });
    }
    return [...out.entries()];
}

function settersBySelf(kind) {
    const out = new Map();
    for (const e of entries.values()) {
        if (e.kind !== kind || e.self === null) continue;
        if (!out.has(e.self)) out.set(e.self, []);
        out.get(e.self).push(e);
    }
    return out;
}

function nativeNames(ns, type) {
    const arr = findObjects(ns, type, false);
    const out = new Map();
    if (arr === null) return out;
    for (let i = 0; i < arrayLength(arr); i++) {
        const n = nativeOf(arrayRef(arr, i));
        if (!n.isNull()) out.set(n.toString(), objName(n));
    }
    return out;
}

function computeState() {
    const shaders = nativeNames('UnityEngine', 'ComputeShader');
    const out = {};
    for (const e of entries.values()) {
        if (e.kind !== 'compute') continue;
        const cs = shaders.get(e.self) || `#${e.self}`;
        (out[cs] = out[cs] || {})[names[e.id] || `#${e.id}`] = { type: setterType(e.fn), value: e.value, by: firstCaller(e) };
    }
    return out;
}

function materialTasks(j) {
    const arr = findObjects('UnityEngine', 'Material', false);
    if (arr === null) return;
    // Strong handle: the array (and its wrappers) must outlive the frames the batches span.
    const h = api.gchandle_new(arr, 0);
    const n = arrayLength(arr);
    const setters = settersBySelf('material');
    for (let from = 0; from < n; from += MAT_BATCH) {
        j.tasks.push([`materials@${from}`, () => {
            for (let i = from; i < Math.min(n, from + MAT_BATCH); i++) {
                const mat = nativeOf(arrayRef(arr, i));
                if (!mat.isNull()) j.out.materials.push(materialState(mat, setters));
            }
        }]);
    }
    j.tasks.push(['materials:free', () => api.gchandle_free(h)]);
}

function startJob(req) {
    if (!gettersBound) {
        bindGetters(stateCfg.getters);
        gettersBound = true;
    }
    const j = { id: req.id, scene: req.scene, t_ms: Date.now() - t0, tasks: [], i: 0, errors: [], work_ms: 0,
        windows: 0, max_task_ms: 0,
        out: { globals: {}, keywords: [], materials: [], compute: {}, lights: [], render_settings: {}, objects: {} } };
    texCache = new Map();
    // A dump spans several frames and the director moves on after hold_ms: scene-dependent state
    // first, the big and mostly static material/light sets last.
    const add = (label, f) => j.tasks.push([label, f]);
    // Batches of an expanding task run next, in order, not after every queued task.
    let at = 0;
    const sub = (label, f) => j.tasks.splice(at++, 0, [label, f]);
    add('globals', () => {
        const list = globalList();
        at = j.i;
        for (let k = 0; k < list.length; k += GLOBAL_BATCH) {
            sub(`globals@${k}`, () => {
                for (const [nm, g] of list.slice(k, k + GLOBAL_BATCH)) {
                    const v = globalState(g.id, g.type, g.by);
                    if (v !== undefined) j.out.globals[nm] = v;
                }
            });
        }
    });
    add('keywords', () => {
        const n = call('GlobalKeyword.GetGlobalKeywordCount') || 0;
        if (!has('Shader.IsKeywordEnabledFast_Injected')) return;
        at = j.i;
        for (let k = 0; k < n; k += KW_BATCH) sub(`keywords@${k}`, () => keywordRange(k, Math.min(n, k + KW_BATCH), j.out.keywords));
    });
    add('camera', () => { j.out.objects.Camera = cameraState(); });
    add('render_settings', () => { j.out.render_settings = renderSettingsState(); });
    for (const [type, fields] of Object.entries(UNITY_OBJECTS)) add(type, () => { j.out.objects[type] = staticObject(type, fields); });
    for (const row of stateCfg.objects) add(row.type, () => Object.assign(j.out.objects, dumpManagedType(row)));
    add('compute', () => { j.out.compute = computeState(); });
    add('lights', () => {
        const arr = findObjects('UnityEngine', 'Light', true);
        for (let i = 0; arr !== null && i < arrayLength(arr); i++) {
            const l = nativeOf(arrayRef(arr, i));
            if (!l.isNull()) j.out.lights.push(lightState(l));
        }
    });
    add('materials', () => materialTasks(j));
    job = j;
}

function finishJob() {
    const j = job;
    job = null;
    texCache = null;
    j.out.meta = { id: j.id, scene: j.scene, t_ms: j.t_ms, t_end_ms: Date.now() - t0, work_ms: j.work_ms,
        windows: j.windows, max_task_ms: j.max_task_ms, errors: j.errors, getters_missing: gettersMissing };
    setTimeout(() => {
        const s = JSON.stringify(j.out);
        const n = Math.max(1, Math.ceil(s.length / CHUNK_CHARS));
        for (let k = 0; k < n; k++) {
            send({ type: 'state_chunk', id: j.id, scene: j.scene, seq: k, last: k === n - 1,
                data: s.slice(k * CHUNK_CHARS, (k + 1) * CHUNK_CHARS) });
        }
    }, 0);
}

function pumpState() {
    if (job === null) {
        if (dumpQueue.length === 0 || stateCfg === null) return;
        startJob(dumpQueue.shift());
    }
    const now = Date.now();
    if (now - win >= WINDOW_MS) {
        win = now;
        spent = 0;
        job.windows++;
    }
    const budget = stateCfg.budget_ms || Infinity;
    const loopStart = Date.now();
    while (job.i < job.tasks.length && spent + (Date.now() - loopStart) < budget) {
        const [label, f] = job.tasks[job.i++];
        const start = Date.now();
        try {
            f();
        } catch (e) {
            job.errors.push(`${label}: ${e}`);
        }
        job.max_task_ms = Math.max(job.max_task_ms, Date.now() - start);
    }
    const dt = Date.now() - loopStart;
    spent += dt;
    job.work_ms += dt;
    if (job.i >= job.tasks.length) finishJob();
}
