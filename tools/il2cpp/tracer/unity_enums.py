"""Unity enum ints the agent reads -> the names state files carry (GraphicsFormat, TextureDimension)."""

TEXTURE_DIMENSION = {-1: 'Unknown', 0: 'None', 1: 'Any', 2: 'Tex2D', 3: 'Tex3D', 4: 'Cube', 5: 'Tex2DArray',
                     6: 'CubeArray'}

_CHANNELS = ['R8', 'R8G8', 'R8G8B8', 'R8G8B8A8']
_16 = ['R16', 'R16G16', 'R16G16B16', 'R16G16B16A16']
_32 = ['R32', 'R32G32', 'R32G32B32', 'R32G32B32A32']
GRAPHICS_FORMAT = {0: 'None'}
for _base, _layout, _kinds in ((1, _CHANNELS, ['SRGB', 'UNorm', 'SNorm', 'UInt', 'SInt']),
                               (21, _16, ['UNorm', 'SNorm', 'UInt', 'SInt']),
                               (37, _32, ['UInt', 'SInt']),
                               (45, _16, ['SFloat']),
                               (49, _32, ['SFloat'])):
    for _k, _kind in enumerate(_kinds):
        for _c, _ch in enumerate(_layout):
            GRAPHICS_FORMAT[_base + 4 * _k + _c] = f'{_ch}_{_kind}'
for _i, _kind in enumerate(['SRGB', 'UNorm', 'SNorm', 'UInt', 'SInt']):
    GRAPHICS_FORMAT[56 + 2 * _i] = f'B8G8R8_{_kind}'
    GRAPHICS_FORMAT[57 + 2 * _i] = f'B8G8R8A8_{_kind}'
GRAPHICS_FORMAT.update({
    66: 'R4G4B4A4_UNormPack16', 67: 'B4G4R4A4_UNormPack16', 68: 'R5G6B5_UNormPack16',
    69: 'B5G6R5_UNormPack16', 70: 'R5G5B5A1_UNormPack16', 71: 'B5G5R5A1_UNormPack16',
    72: 'A1R5G5B5_UNormPack16', 73: 'E5B9G9R9_UFloatPack32', 74: 'B10G11R11_UFloatPack32',
    75: 'A2B10G10R10_UNormPack32', 76: 'A2B10G10R10_UIntPack32', 77: 'A2B10G10R10_SIntPack32',
    78: 'A2R10G10B10_UNormPack32', 79: 'A2R10G10B10_UIntPack32', 80: 'A2R10G10B10_SIntPack32',
    90: 'D16_UNorm', 91: 'D24_UNorm', 92: 'D24_UNorm_S8_UInt', 93: 'D32_SFloat', 94: 'D32_SFloat_S8_UInt',
    95: 'S8_UInt', 96: 'RGB_DXT1_SRGB', 97: 'RGB_DXT1_UNorm', 98: 'RGBA_DXT3_SRGB', 99: 'RGBA_DXT3_UNorm',
    100: 'RGBA_DXT5_SRGB', 101: 'RGBA_DXT5_UNorm', 102: 'R_BC4_UNorm', 103: 'R_BC4_SNorm',
    104: 'RG_BC5_UNorm', 105: 'RG_BC5_SNorm', 106: 'RGB_BC6H_UFloat', 107: 'RGB_BC6H_SFloat',
    108: 'RGBA_BC7_SRGB', 109: 'RGBA_BC7_UNorm', 142: 'DepthAuto', 143: 'ShadowAuto', 144: 'VideoAuto',
    151: 'D16_UNorm_S8_UInt',
})


def texture(t):
    """Agent texture ({name, width, height, format: int, dim: int}) -> schema texture."""
    if not isinstance(t, dict) or 'width' not in t:
        return t
    if isinstance(t.get('format'), int):
        t['format'] = GRAPHICS_FORMAT.get(t['format'], f"GraphicsFormat({t['format']})")
    if isinstance(t.get('dim'), int):
        t['dim'] = TEXTURE_DIMENSION.get(t['dim'], str(t['dim']))
    return t
