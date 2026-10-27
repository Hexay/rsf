// C# object field dump via IL2CPP reflection: primitives, Unity structs, enums as ints, nested
// managed objects to MAX_DEPTH, Unity objects as references, arrays over MAX_ARRAY as a length.
'use strict';

const MAX_DEPTH = 2;
const MAX_ARRAY = 64;
// Thread-static (and some special-static) fields report offset -1 as size_t: not in the object.
const NO_OFFSET = 0x7fffffff;
let maxDepth = MAX_DEPTH;
const FIELD_STATIC = 0x10, FIELD_LITERAL = 0x40;
const T = { BOOL: 0x02, CHAR: 0x03, I1: 0x04, U1: 0x05, I2: 0x06, U2: 0x07, I4: 0x08, U4: 0x09,
    I8: 0x0a, U8: 0x0b, R4: 0x0c, R8: 0x0d, STRING: 0x0e, VALUETYPE: 0x11, CLASS: 0x12,
    GENERICINST: 0x15, OBJECT: 0x1c, SZARRAY: 0x1d };
const FLOAT_STRUCTS = { Vector2: 2, Vector3: 3, Vector4: 4, Color: 4, Quaternion: 4, Matrix4x4: 16, Rect: 4 };
const fieldCache = new Map();

function fieldsOf(k) {
    const key = k.toString();
    if (fieldCache.has(key)) return fieldCache.get(key);
    const out = [];
    const chain = [];
    for (let c = k; !c.isNull() && classNs(c) !== 'UnityEngine' && !(classNs(c) === 'System' && className(c) === 'Object');
        c = api.class_get_parent(c)) chain.unshift(c);
    const iter = Memory.alloc(8);
    for (const c of chain) {
        iter.writePointer(NULL);
        let f;
        while (!(f = api.class_get_fields(c, iter)).isNull()) {
            if (api.field_get_flags(f) & (FIELD_STATIC | FIELD_LITERAL)) continue;
            const off = api.field_get_offset(f);
            if (off.compare(NO_OFFSET) > 0) continue;
            out.push([cstr(api.field_get_name(f)), api.field_get_type(f), off.toNumber()]);
        }
    }
    fieldCache.set(key, out);
    return out;
}

let unityClasses = null;
function unity() {
    if (unityClasses === null) {
        unityClasses = { object: findClass('UnityEngine', 'Object'),
            scriptable: findClass('UnityEngine', 'ScriptableObject'), texture: findClass('UnityEngine', 'Texture') };
    }
    return unityClasses;
}
function isSub(k, base) {
    return !base.isNull() && (k.equals(base) || api.class_is_subclass_of(k, base, 0) !== 0);
}

function unityRef(p, k, depth) {
    const { scriptable: scriptableClass, texture: textureClass } = unity();
    const native = nativeOf(p);
    if (native.isNull()) return { $ref: className(k), destroyed: true };
    if (isSub(k, textureClass)) return texInfo(native);
    if (isSub(k, scriptableClass) && depth < maxDepth) return dumpFields(p, k, 0x0, depth + 1);
    return { $ref: className(k), name: objName(native) };
}

// addr holds the value; a struct's field offsets count the boxed header (0x10), hence `base`.
function readValue(addr, type, depth) {
    const t = api.type_get_type(type);
    switch (t) {
    case T.BOOL: return addr.readU8() !== 0;
    case T.CHAR: case T.U2: return addr.readU16();
    case T.I1: return addr.readS8();
    case T.U1: return addr.readU8();
    case T.I2: return addr.readS16();
    case T.I4: return addr.readS32();
    case T.U4: return addr.readU32();
    case T.I8: return addr.readS64().toNumber();
    case T.U8: return addr.readU64().toNumber();
    case T.R4: return addr.readFloat();
    case T.R8: return addr.readDouble();
    case T.STRING: return managedString(addr.readPointer());
    case T.VALUETYPE: case T.GENERICINST: case T.CLASS: case T.OBJECT: break;
    case T.SZARRAY: return readArray(addr.readPointer(), depth);
    default: return undefined;
    }
    const k = api.class_from_type(type);
    if (api.class_is_valuetype(k)) return readStruct(addr, k, depth);
    const p = addr.readPointer();
    if (p.isNull()) return null;
    const rk = api.object_get_class(p);
    if (isSub(rk, unity().object)) return unityRef(p, rk, depth);
    if (classNs(rk) === 'UnityEngine') return { $class: className(rk) };
    return depth < maxDepth ? dumpFields(p, rk, 0x0, depth + 1) : { $class: className(rk) };
}

function readStruct(addr, k, depth) {
    if (api.class_is_enum(k)) return readValue(addr, api.class_get_type(api.class_enum_basetype(k)), depth);
    const nm = className(k);
    if (nm in FLOAT_STRUCTS && classNs(k) === 'UnityEngine') return floats(addr, FLOAT_STRUCTS[nm]);
    if (nm === 'Color32') return [0, 1, 2, 3].map(i => addr.add(i).readU8());
    if (nm === 'LayerMask') return addr.readS32();
    if (nm === 'IntPtr' || nm === 'UIntPtr') return undefined;
    return depth < maxDepth ? dumpFields(addr, k, 0x10, depth + 1) : { $struct: nm };
}

function readArray(a, depth) {
    if (a.isNull()) return null;
    const n = arrayLength(a);
    if (n > MAX_ARRAY) return { $len: n };
    const ak = api.object_get_class(a);
    const ek = api.class_get_element_class(ak);
    const size = api.class_array_element_size(ak);
    const et = api.class_get_type(ek);
    const out = [];
    for (let i = 0; i < n; i++) out.push(readValue(a.add(0x20 + i * size), et, depth));
    return out;
}

function dumpFields(p, k, base, depth) {
    const out = {};
    for (const [nm, type, off] of fieldsOf(k)) {
        try {
            const v = readValue(p.add(off - base), type, depth);
            if (v !== undefined) out[nm] = v;
        } catch (e) {
            out[nm] = { $error: String(e) };
        }
    }
    return out;
}

// One config row (state_config.py OBJECTS) -> {"Type": fields, "Type#1": ...}.
function dumpManagedType(row) {
    const arr = findObjects(row.ns, row.type, row.find === 'scene');
    if (arr === null) return { [row.type]: { $missing: 'class' } };
    const out = {};
    const n = Math.min(arrayLength(arr), row.max || 4);
    maxDepth = row.depth || MAX_DEPTH;
    try {
        for (let i = 0; i < n; i++) {
            const obj = arrayRef(arr, i);
            out[i === 0 ? row.type : `${row.type}#${i}`] = Object.assign(
                { $name: objName(nativeOf(obj)) }, dumpFields(obj, api.object_get_class(obj), 0x0, 0));
        }
    } finally {
        maxDepth = MAX_DEPTH;
    }
    if (n === 0) out[row.type] = { $missing: 'instance' };
    return out;
}
