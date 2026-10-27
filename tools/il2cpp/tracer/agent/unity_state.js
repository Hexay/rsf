// State reads through Unity's own getters (main thread only): materials, shader globals, global
// keywords, compute parameters (setter trace only: ComputeShader has no getters), lights,
// RenderSettings, camera/quality/screen. Schema: docs/client/STATE-DUMP.md.
'use strict';

const PROP_TYPES = ['vector', 'vector', 'float', 'float', 'texture', 'int']; // ShaderPropertyType
const LIGHT_TYPES = ['Spot', 'Directional', 'Point', 'Rectangle', 'Disc', 'Pyramid', 'Box', 'Tube'];
const SETTER_TYPES = [[/Float/, 'float'], [/Int/, 'int'], [/Vector|Color/, 'vector'], [/Matrix/, 'matrix'],
    [/Texture/, 'texture']];
const shaderCache = new Map();
const keywordNames = new Map();

const setterType = fn => (SETTER_TYPES.find(([re]) => re.test(fn)) || [null, null])[1];
const call = (nm, ...a) => has(nm) ? G[nm](...a) : undefined;
const vec = (nm, n, ...a) => has(nm) ? outFloats(p => G[nm](...a, p), n) : undefined;
const bool = v => v === undefined ? undefined : v !== 0;

function shaderInfo(shader) {
    const key = shader.toString();
    let s = shaderCache.get(key);
    if (s !== undefined) return s;
    s = { name: objName(shader), props: [] };
    const n = call('Shader.GetPropertyCount_Injected', shader) || 0;
    for (let i = 0; i < n; i++) {
        const id = G['Shader.GetPropertyNameId_Injected'](shader, i);
        const nm = outString(sp => G['Shader.GetPropertyName_Injected'](shader, i, sp));
        names[id] = nm;
        s.props.push([id, PROP_TYPES[G['Shader.GetPropertyType_Injected'](shader, i)] || 'float', nm]);
    }
    shaderCache.set(key, s);
    return s;
}

function readProp(type, get) {
    if (type === 'float') return get('Float');
    if (type === 'int') return get('Int');
    if (type === 'texture') return texInfo(nativeOfHandle(get('Texture')));
    return null;
}

function materialState(mat, setters) {
    const shader = nativeOfHandle(G['Material.get_shader_Injected'](mat));
    const name = objName(mat);
    const m = { name, shader: null, keywords: managedStrings(G['Material.GetShaderKeywords_Injected'](mat)),
        queue: G['Material.get_renderQueue_Injected'](mat), instance: / \(Instance\)$/.test(name || ''), props: {} };
    if (!shader.isNull()) {
        const s = shaderInfo(shader);
        m.shader = s.name;
        for (const [id, type, nm] of s.props) {
            const value = type === 'vector' ? vec('Material.GetColorImpl_Injected', 4, mat, id)
                : readProp(type, k => G[`Material.Get${k}Impl_Injected`](mat, id));
            m.props[nm] = { type, value };
        }
    }
    // Properties only the setter trace knows (matrices, undeclared names): latest traced value.
    for (const e of setters.get(mat.toString()) || []) {
        const nm = names[e.id] || `#${e.id}`;
        const type = setterType(e.fn);
        if (m.props[nm] !== undefined) continue;
        m.props[nm] = { type, value: type === 'matrix' && has('Material.GetMatrixImpl_Injected')
            ? vec('Material.GetMatrixImpl_Injected', 16, mat, e.id) : e.value, by: e.fn };
    }
    return m;
}

function globalState(nid, type, by) {
    let value;
    if (type === 'float') value = call('Shader.GetGlobalFloatImpl', nid);
    else if (type === 'int') value = call('Shader.GetGlobalIntImpl', nid);
    else if (type === 'vector') value = vec('Shader.GetGlobalVectorImpl_Injected', 4, nid);
    else if (type === 'matrix') value = vec('Shader.GetGlobalMatrixImpl_Injected', 16, nid);
    else if (type === 'texture' && has('Shader.GetGlobalTextureImpl_Injected')) {
        value = texInfo(nativeOfHandle(G['Shader.GetGlobalTextureImpl_Injected'](nid)));
    }
    return value === undefined ? undefined : { type, value, by: by || null };
}

function keywordRange(from, to, out) {
    const kw = Memory.alloc(4);
    for (let i = from; i < to; i++) {
        kw.writeU32(i);
        if (!G['Shader.IsKeywordEnabledFast_Injected'](kw)) continue;
        if (!keywordNames.has(i)) keywordNames.set(i, outString(sp => G['GlobalKeyword.GetGlobalKeywordName_Injected'](i, sp)));
        out.push(keywordNames.get(i));
    }
}

function lightState(light) {
    const tr = nativeOfHandle(G['Component.get_transform_Injected'](light));
    return { name: objName(light), type: LIGHT_TYPES[call('Light.get_type_Injected', light)],
        color: vec('Light.get_color_Injected', 4, light), intensity: call('Light.get_intensity_Injected', light),
        rotation: tr.isNull() ? undefined : vec('Transform.get_rotation_Injected', 4, tr),
        position: tr.isNull() ? undefined : vec('Transform.get_position_Injected', 3, tr),
        shadows: call('Light.get_shadows_Injected', light), shadowStrength: call('Light.get_shadowStrength_Injected', light),
        bounceIntensity: call('Light.get_bounceIntensity_Injected', light), range: call('Light.get_range_Injected', light),
        cullingMask: call('Light.get_cullingMask_Injected', light) };
}

const RS = 'RenderSettings.';
function renderSettingsState() {
    const out = { fog: bool(call(RS + 'get_fog')), fogMode: call(RS + 'get_fogMode'),
        fogDensity: call(RS + 'get_fogDensity'), fogStartDistance: call(RS + 'get_fogStartDistance'),
        fogEndDistance: call(RS + 'get_fogEndDistance'), fogColor: vec(RS + 'get_fogColor_Injected', 4),
        ambientMode: call(RS + 'get_ambientMode'), ambientIntensity: call(RS + 'get_ambientIntensity'),
        ambientLight: vec(RS + 'get_ambientLight_Injected', 4),
        ambientSkyColor: vec(RS + 'get_ambientSkyColor_Injected', 4),
        ambientEquatorColor: vec(RS + 'get_ambientEquatorColor_Injected', 4),
        ambientGroundColor: vec(RS + 'get_ambientGroundColor_Injected', 4),
        ambientProbe: vec(RS + 'get_ambientProbe_Injected', 27),
        subtractiveShadowColor: vec(RS + 'get_subtractiveShadowColor_Injected', 4),
        reflectionIntensity: call(RS + 'get_reflectionIntensity'), reflectionBounces: call(RS + 'get_reflectionBounces'),
        defaultReflectionMode: call(RS + 'get_defaultReflectionMode'),
        defaultReflectionResolution: call(RS + 'get_defaultReflectionResolution'),
        haloStrength: call(RS + 'get_haloStrength'), flareStrength: call(RS + 'get_flareStrength') };
    if (has(RS + 'get_skybox_Injected')) out.skybox = objName(nativeOfHandle(G[RS + 'get_skybox_Injected']()));
    if (has(RS + 'get_sun_Injected')) out.sun = objName(nativeOfHandle(G[RS + 'get_sun_Injected']()));
    return out;
}

// Static-getter objects: {"Type": {field: wrapper name | [wrapper, kind, n]}}; kind vec / bool / strings.
const UNITY_OBJECTS = {
    QualitySettings: { level: 'GetQualityLevel', names: ['get_names', 'strings'], pixelLightCount: 'get_pixelLightCount',
        shadows: 'get_shadows', shadowProjection: 'get_shadowProjection', shadowCascades: 'get_shadowCascades',
        shadowDistance: 'get_shadowDistance', shadowResolution: 'get_shadowResolution', shadowmaskMode: 'get_shadowmaskMode',
        shadowNearPlaneOffset: 'get_shadowNearPlaneOffset', shadowCascade2Split: 'get_shadowCascade2Split',
        shadowCascade4Split: ['get_shadowCascade4Split_Injected', 'vec', 3], lodBias: 'get_lodBias',
        maximumLODLevel: 'get_maximumLODLevel', anisotropicFiltering: 'get_anisotropicFiltering',
        globalTextureMipmapLimit: 'get_globalTextureMipmapLimit', antiAliasing: 'get_antiAliasing',
        softParticles: ['get_softParticles', 'bool'], realtimeReflectionProbes: ['get_realtimeReflectionProbes', 'bool'],
        billboardsFaceCameraPosition: ['get_billboardsFaceCameraPosition', 'bool'], vSyncCount: 'get_vSyncCount' },
    Screen: { width: 'get_width', height: 'get_height', dpi: 'get_dpi', fullScreenMode: 'get_fullScreenMode',
        currentResolution: ['get_currentResolution_Injected', 'ints', 2] },
};

function staticObject(type, fields, self) {
    const out = {};
    for (const [field, spec] of Object.entries(fields)) {
        const [nm, kind, n] = typeof spec === 'string' ? [spec] : spec;
        const g = `${type}.${nm}`;
        if (!has(g)) continue;
        const a = self === undefined ? [] : [self];
        if (kind === 'vec') out[field] = vec(g, n, ...a);
        else if (kind === 'ints') out[field] = (G[g](...a, outBuf), [...Array(n).keys()].map(i => outBuf.add(4 * i).readS32()));
        else if (kind === 'bool') out[field] = G[g](...a) !== 0;
        else if (kind === 'strings') out[field] = managedStrings(G[g](...a));
        else out[field] = G[g](...a);
    }
    return out;
}

const CAMERA = { fieldOfView: 'get_fieldOfView_Injected', nearClipPlane: 'get_nearClipPlane_Injected',
    farClipPlane: 'get_farClipPlane_Injected', aspect: 'get_aspect_Injected', allowHDR: ['get_allowHDR_Injected', 'bool'],
    allowMSAA: ['get_allowMSAA_Injected', 'bool'], depthTextureMode: 'get_depthTextureMode_Injected',
    cullingMask: 'get_cullingMask_Injected', pixelWidth: 'get_pixelWidth_Injected', pixelHeight: 'get_pixelHeight_Injected' };

function cameraState() {
    const cam = has('Camera.get_main_Injected') ? nativeOfHandle(G['Camera.get_main_Injected']()) : NULL;
    if (cam.isNull()) return { $missing: 'instance' };
    const out = Object.assign({ $name: objName(cam) }, staticObject('Camera', CAMERA, cam));
    const tr = nativeOfHandle(G['Component.get_transform_Injected'](cam));
    if (!tr.isNull()) {
        out.position = vec('Transform.get_position_Injected', 3, tr);
        out.rotation = vec('Transform.get_rotation_Injected', 4, tr);
    }
    return out;
}
