"""Unity getter icalls the state dump calls (state.js), by wrapper name -> slot RVA + icall name.

The agent takes the native pointer from the slot or, if the game never called that getter, from
il2cpp_resolve_icall(icall). `args`: self native object pointer, i int, u uint, b bool, p pointer
(out struct, span, System.Type or GlobalKeyword*). `ret`: void/int/uint/float/bool/pointer. A
returned Unity object is a GCHandle (Unmarshal.UnmarshalUnityObject), not a native pointer.
"""
import targets

GETTERS = [
    # (type, wrapper method, native args, native return)
    ('ResourcesAPIInternal', 'FindObjectsOfTypeAll', ['p'], 'pointer'),
    ('Object', 'FindObjectsOfType', ['p', 'b'], 'pointer'),
    ('Object', 'GetName_Injected', ['self', 'p'], 'void'),
    ('Bindings/BindingsAllocator', 'Free', ['p'], 'void'),
    ('Material', 'get_shader_Injected', ['self'], 'pointer'),
    ('Material', 'get_renderQueue_Injected', ['self'], 'int'),
    ('Material', 'GetShaderKeywords_Injected', ['self'], 'pointer'),
    ('Material', 'GetFloatImpl_Injected', ['self', 'i'], 'float'),
    ('Material', 'GetIntImpl_Injected', ['self', 'i'], 'int'),
    ('Material', 'GetColorImpl_Injected', ['self', 'i', 'p'], 'void'),
    ('Material', 'GetMatrixImpl_Injected', ['self', 'i', 'p'], 'void'),
    ('Material', 'GetTextureImpl_Injected', ['self', 'i'], 'pointer'),
    ('Shader', 'GetPropertyCount_Injected', ['self'], 'int'),
    ('Shader', 'GetPropertyNameId_Injected', ['self', 'i'], 'int'),
    ('Shader', 'GetPropertyType_Injected', ['self', 'i'], 'int'),
    ('Shader', 'GetPropertyName_Injected', ['self', 'i', 'p'], 'void'),
    ('Shader', 'GetGlobalFloatImpl', ['i'], 'float'),
    ('Shader', 'GetGlobalIntImpl', ['i'], 'int'),
    ('Shader', 'GetGlobalVectorImpl_Injected', ['i', 'p'], 'void'),
    ('Shader', 'GetGlobalMatrixImpl_Injected', ['i', 'p'], 'void'),
    ('Shader', 'GetGlobalTextureImpl_Injected', ['i'], 'pointer'),
    ('Shader', 'IsKeywordEnabledFast_Injected', ['p'], 'bool'),
    ('Rendering/GlobalKeyword', 'GetGlobalKeywordCount', [], 'uint'),
    ('Rendering/GlobalKeyword', 'GetGlobalKeywordName_Injected', ['u', 'p'], 'void'),
    ('Texture', 'GetDataWidth_Injected', ['self'], 'int'),
    ('Texture', 'GetDataHeight_Injected', ['self'], 'int'),
    ('Texture', 'GetDimension_Injected', ['self'], 'int'),
    ('Experimental/Rendering/GraphicsFormatUtility', 'GetFormat_Injected', ['self'], 'int'),
    ('Light', 'get_type_Injected', ['self'], 'int'),
    ('Light', 'get_color_Injected', ['self', 'p'], 'void'),
    ('Light', 'get_intensity_Injected', ['self'], 'float'),
    ('Light', 'get_bounceIntensity_Injected', ['self'], 'float'),
    ('Light', 'get_range_Injected', ['self'], 'float'),
    ('Light', 'get_shadows_Injected', ['self'], 'int'),
    ('Light', 'get_shadowStrength_Injected', ['self'], 'float'),
    ('Light', 'get_cullingMask_Injected', ['self'], 'int'),
    ('Component', 'get_transform_Injected', ['self'], 'pointer'),
    ('Transform', 'get_position_Injected', ['self', 'p'], 'void'),
    ('Transform', 'get_rotation_Injected', ['self', 'p'], 'void'),
    ('RenderSettings', 'get_fog', [], 'bool'),
    ('RenderSettings', 'get_fogMode', [], 'int'),
    ('RenderSettings', 'get_fogDensity', [], 'float'),
    ('RenderSettings', 'get_fogStartDistance', [], 'float'),
    ('RenderSettings', 'get_fogEndDistance', [], 'float'),
    ('RenderSettings', 'get_fogColor_Injected', ['p'], 'void'),
    ('RenderSettings', 'get_ambientMode', [], 'int'),
    ('RenderSettings', 'get_ambientIntensity', [], 'float'),
    ('RenderSettings', 'get_ambientLight_Injected', ['p'], 'void'),
    ('RenderSettings', 'get_ambientSkyColor_Injected', ['p'], 'void'),
    ('RenderSettings', 'get_ambientEquatorColor_Injected', ['p'], 'void'),
    ('RenderSettings', 'get_ambientGroundColor_Injected', ['p'], 'void'),
    ('RenderSettings', 'get_ambientProbe_Injected', ['p'], 'void'),
    ('RenderSettings', 'get_subtractiveShadowColor_Injected', ['p'], 'void'),
    ('RenderSettings', 'get_reflectionIntensity', [], 'float'),
    ('RenderSettings', 'get_reflectionBounces', [], 'int'),
    ('RenderSettings', 'get_defaultReflectionMode', [], 'int'),
    ('RenderSettings', 'get_defaultReflectionResolution', [], 'int'),
    ('RenderSettings', 'get_haloStrength', [], 'float'),
    ('RenderSettings', 'get_flareStrength', [], 'float'),
    ('RenderSettings', 'get_skybox_Injected', [], 'pointer'),
    ('RenderSettings', 'get_sun_Injected', [], 'pointer'),
    ('Camera', 'get_main_Injected', [], 'pointer'),
    ('Camera', 'get_fieldOfView_Injected', ['self'], 'float'),
    ('Camera', 'get_nearClipPlane_Injected', ['self'], 'float'),
    ('Camera', 'get_farClipPlane_Injected', ['self'], 'float'),
    ('Camera', 'get_aspect_Injected', ['self'], 'float'),
    ('Camera', 'get_allowHDR_Injected', ['self'], 'bool'),
    ('Camera', 'get_allowMSAA_Injected', ['self'], 'bool'),
    ('Camera', 'get_depthTextureMode_Injected', ['self'], 'int'),
    ('Camera', 'get_cullingMask_Injected', ['self'], 'int'),
    ('Camera', 'get_pixelWidth_Injected', ['self'], 'int'),
    ('Camera', 'get_pixelHeight_Injected', ['self'], 'int'),
    ('QualitySettings', 'GetQualityLevel', [], 'int'),
    ('QualitySettings', 'get_names', [], 'pointer'),
    ('QualitySettings', 'get_pixelLightCount', [], 'int'),
    ('QualitySettings', 'get_shadows', [], 'int'),
    ('QualitySettings', 'get_shadowProjection', [], 'int'),
    ('QualitySettings', 'get_shadowCascades', [], 'int'),
    ('QualitySettings', 'get_shadowDistance', [], 'float'),
    ('QualitySettings', 'get_shadowResolution', [], 'int'),
    ('QualitySettings', 'get_shadowmaskMode', [], 'int'),
    ('QualitySettings', 'get_shadowNearPlaneOffset', [], 'float'),
    ('QualitySettings', 'get_shadowCascade2Split', [], 'float'),
    ('QualitySettings', 'get_shadowCascade4Split_Injected', ['p'], 'void'),
    ('QualitySettings', 'get_lodBias', [], 'float'),
    ('QualitySettings', 'get_maximumLODLevel', [], 'int'),
    ('QualitySettings', 'get_anisotropicFiltering', [], 'int'),
    ('QualitySettings', 'get_globalTextureMipmapLimit', [], 'int'),
    ('QualitySettings', 'get_antiAliasing', [], 'int'),
    ('QualitySettings', 'get_softParticles', [], 'bool'),
    ('QualitySettings', 'get_realtimeReflectionProbes', [], 'bool'),
    ('QualitySettings', 'get_billboardsFaceCameraPosition', [], 'bool'),
    ('QualitySettings', 'get_vSyncCount', [], 'int'),
    ('Screen', 'get_width', [], 'int'),
    ('Screen', 'get_height', [], 'int'),
    ('Screen', 'get_dpi', [], 'float'),
    ('Screen', 'get_fullScreenMode', [], 'int'),
    ('Screen', 'get_currentResolution_Injected', ['p'], 'void'),
]


def resolve(build):
    """-> ({wrapper name: {slot_rva, icall, args, ret}}, unslotted, resolver VAs).
    A getter IL2CPP stripped (no managed caller) has no wrapper or slot; UnityPlayer still
    registers it as `UnityEngine.Type::Method`, which il2cpp_resolve_icall finds once it drops the
    signature, so it gets slot_rva None and that name."""
    found, _, resolvers = targets.resolve_specs(build, GETTERS)
    out = {f['name']: {'slot_rva': f['slot_rva'], 'icall': f['icall'], 'args': f['rest'][0],
                       'ret': f['rest'][1]} for f in found}
    for t, m, args, ret in GETTERS:
        name = f'{t.split("/")[-1]}.{m}'
        if name not in out:
            out[name] = {'slot_rva': None, 'icall': f'UnityEngine.{t.replace("/", ".")}::{m}',
                         'args': args, 'ret': ret}
    return out, [n for n, g in out.items() if g['slot_rva'] is None], resolvers
