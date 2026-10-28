// IL2CPP runtime API (GameAssembly.dll exports) and Unity getter icalls, bound on first use.
'use strict';

const API_SIGS = {
    il2cpp_resolve_icall: ['pointer', ['pointer']],
    il2cpp_domain_get: ['pointer', []],
    il2cpp_domain_get_assemblies: ['pointer', ['pointer', 'pointer']],
    il2cpp_assembly_get_image: ['pointer', ['pointer']],
    il2cpp_class_from_name: ['pointer', ['pointer', 'pointer', 'pointer']],
    il2cpp_class_get_type: ['pointer', ['pointer']],
    il2cpp_type_get_object: ['pointer', ['pointer']],
    il2cpp_type_get_type: ['int', ['pointer']],
    il2cpp_class_from_type: ['pointer', ['pointer']],
    il2cpp_class_get_name: ['pointer', ['pointer']],
    il2cpp_class_get_namespace: ['pointer', ['pointer']],
    il2cpp_class_get_parent: ['pointer', ['pointer']],
    il2cpp_class_get_fields: ['pointer', ['pointer', 'pointer']],
    il2cpp_class_is_enum: ['uint8', ['pointer']],
    il2cpp_class_is_valuetype: ['uint8', ['pointer']],
    il2cpp_class_is_subclass_of: ['uint8', ['pointer', 'pointer', 'uint8']],
    il2cpp_class_enum_basetype: ['pointer', ['pointer']],
    il2cpp_class_get_element_class: ['pointer', ['pointer']],
    il2cpp_class_array_element_size: ['int', ['pointer']],
    il2cpp_field_get_name: ['pointer', ['pointer']],
    il2cpp_field_get_type: ['pointer', ['pointer']],
    il2cpp_field_get_offset: ['size_t', ['pointer']],
    il2cpp_field_get_flags: ['int', ['pointer']],
    il2cpp_object_get_class: ['pointer', ['pointer']],
    // Unity 6 IL2CPP: Il2CppGCHandle is pointer-sized; uint32 truncates it (faults at handle+0x20).
    il2cpp_gchandle_get_target: ['pointer', ['pointer']],
    il2cpp_gchandle_new: ['pointer', ['pointer', 'uint8']],
    il2cpp_gchandle_free: ['void', ['pointer']],
};
const NF_ARGS = { self: 'pointer', i: 'int', u: 'uint32', b: 'uint8', p: 'pointer' };
const NF_RET = { void: 'void', int: 'int', uint: 'uint32', float: 'float', bool: 'uint8', pointer: 'pointer' };

const api = {};
const G = {};
let gettersMissing = [];
const classCache = new Map();
const spanOut = Memory.alloc(16);
const outBuf = Memory.alloc(256);

function bindApi() {
    const ga = gameAssembly();
    for (const [nm, [ret, args]] of Object.entries(API_SIGS)) {
        api[nm.replace('il2cpp_', '')] = new NativeFunction(ga.getExportByName(nm), ret, args);
    }
}

// Main thread only: a getter the game never called has an empty slot, and is resolved by name.
function bindGetters(spec) {
    const ga = gameAssembly();
    gettersMissing = [];
    for (const [nm, g] of Object.entries(spec)) {
        let fn = g.slot_rva === null ? NULL : ga.base.add(g.slot_rva).readPointer();
        if (fn.isNull()) fn = api.resolve_icall(Memory.allocUtf8String(g.icall));
        if (fn.isNull()) {
            gettersMissing.push(nm);
            continue;
        }
        // Exclusive: keep the JS lock across the call; dumps make ~10^5 of these per scene.
        G[nm] = new NativeFunction(fn, NF_RET[g.ret], g.args.map(a => NF_ARGS[a]), { scheduling: 'exclusive' });
    }
}

function has(nm) { return G[nm] !== undefined; }
function cstr(p) { return p.isNull() ? null : p.readCString(); }
function className(k) { return cstr(api.class_get_name(k)); }
function classNs(k) { return cstr(api.class_get_namespace(k)); }

function findClass(ns, name) {
    const key = `${ns}.${name}`;
    if (classCache.has(key)) return classCache.get(key);
    const count = Memory.alloc(8);
    const asms = api.domain_get_assemblies(api.domain_get(), count);
    const n = count.readU64().toNumber();
    const nsp = Memory.allocUtf8String(ns), np = Memory.allocUtf8String(name);
    let k = NULL;
    for (let i = 0; i < n && k.isNull(); i++) {
        k = api.class_from_name(api.assembly_get_image(asms.add(8 * i).readPointer()), nsp, np);
    }
    classCache.set(key, k);
    return k;
}

function typeObject(k) { return api.type_get_object(api.class_get_type(k)); }
function handleTarget(h) { return h.isNull() ? NULL : api.gchandle_get_target(h); }
// UnityEngine.Object.m_CachedPtr: the native object behind a managed wrapper (0 once destroyed).
function nativeOf(obj) { return obj.isNull() ? NULL : obj.add(0x10).readPointer(); }
function nativeOfHandle(h) { return nativeOf(handleTarget(h)); }

function managedString(s, max = 256) {
    if (s.isNull()) return null;
    const n = s.add(0x10).readS32();
    return s.add(0x14).readUtf16String(Math.min(n, max));
}

function arrayLength(a) { return a.add(0x18).readU64().toNumber(); }
function arrayRef(a, i) { return a.add(0x20 + 8 * i).readPointer(); }

function managedStrings(a) {
    if (a.isNull()) return [];
    const out = [];
    for (let i = 0; i < arrayLength(a); i++) out.push(managedString(arrayRef(a, i)));
    return out;
}

// Bindings return strings as UTF-16 spans in BindingsAllocator memory the caller frees.
function outString(call) {
    spanOut.writePointer(NULL);
    spanOut.add(8).writeS32(0);
    call(spanOut);
    const p = spanOut.readPointer(), n = spanOut.add(8).readS32();
    if (p.isNull()) return null;
    const s = n > 0 ? p.readUtf16String(n) : '';
    G['BindingsAllocator.Free'](p);
    return s;
}

function outFloats(call, n) {
    call(outBuf);
    return floats(outBuf, n);
}

function objName(native) {
    return native.isNull() ? null : outString(sp => G['Object.GetName_Injected'](native, sp));
}

// Managed objects of a class: scene=true for loaded, active scene objects only.
function findObjects(ns, name, scene) {
    const k = findClass(ns, name);
    if (k.isNull()) return null;
    return scene ? G['Object.FindObjectsOfType'](typeObject(k), 0)
        : G['ResourcesAPIInternal.FindObjectsOfTypeAll'](typeObject(k));
}

// Per state dump (dump.js sets it): materials share textures, and a texture's info is fixed
// within one dump.
let texCache = null;

function texInfo(native) {
    if (native.isNull()) return null;
    const key = native.toString();
    if (texCache !== null && texCache.has(key)) return texCache.get(key);
    const t = { name: objName(native) };
    if (texCache !== null) texCache.set(key, t);
    if (has('Texture.GetDataWidth_Injected')) t.width = G['Texture.GetDataWidth_Injected'](native);
    if (has('Texture.GetDataHeight_Injected')) t.height = G['Texture.GetDataHeight_Injected'](native);
    if (has('GraphicsFormatUtility.GetFormat_Injected')) t.format = G['GraphicsFormatUtility.GetFormat_Injected'](native);
    if (has('Texture.GetDimension_Injected')) t.dim = G['Texture.GetDimension_Injected'](native);
    return t;
}

// Windows: Unity's main thread is the process's first thread (earliest creation time).
let mainTid = null;
function mainThreadId() {
    if (mainTid !== null) return mainTid;
    const k32 = Process.getModuleByName('kernel32.dll');
    const open = new NativeFunction(k32.getExportByName('OpenThread'), 'pointer', ['uint32', 'int', 'uint32']);
    const times = new NativeFunction(k32.getExportByName('GetThreadTimes'), 'int',
        ['pointer', 'pointer', 'pointer', 'pointer', 'pointer']);
    const close = new NativeFunction(k32.getExportByName('CloseHandle'), 'int', ['pointer']);
    const buf = Memory.alloc(32);
    let best = null;
    for (const th of Process.enumerateThreads()) {
        const h = open(0x800, 0, th.id);
        if (h.isNull()) continue;
        if (times(h, buf, buf.add(8), buf.add(16), buf.add(24))) {
            const created = buf.readU64();
            if (best === null || created.compare(best[0]) < 0) best = [created, th.id];
        }
        close(h);
    }
    mainTid = best === null ? -1 : best[1];
    return mainTid;
}
