"""Hook targets for the runtime tracer: Unity icall wrappers by name -> their icall slot RVAs.

Game code often calls an icall's native pointer straight from its slot (the wrapper inlined), so
the agent hooks the native function the slot points to once Unity fills it, not the wrapper.
`args` is the native signature: id/i/sub int, f float, v4/m4 pointer to 4/16 floats, p pointer,
self native object pointer, span UTF-16 ManagedSpanWrapper.
"""
import pefile
import capstone

import gh_env

CORE = 'UnityEngine.CoreModule.dll/UnityEngine/'
SPECS = [
    # (type, wrapper method name, kind, native args)
    ('Shader', 'PropertyToID_Injected', 'name', ['span']),
    ('Shader', 'SetGlobalFloatImpl', 'global', ['id', 'f']),
    ('Shader', 'SetGlobalIntImpl', 'global', ['id', 'i']),
    ('Shader', 'SetGlobalVectorImpl_Injected', 'global', ['id', 'v4']),
    ('Shader', 'SetGlobalMatrixImpl_Injected', 'global', ['id', 'm4']),
    ('Shader', 'SetGlobalTextureImpl_Injected', 'global', ['id', 'p']),
    ('Shader', 'EnableKeyword_Injected', 'keyword_on', ['span']),
    ('Shader', 'DisableKeyword_Injected', 'keyword_off', ['span']),
    ('Rendering/CommandBuffer', 'SetGlobalFloat_Injected', 'cmd_global', ['self', 'id', 'f']),
    ('Rendering/CommandBuffer', 'SetGlobalInt_Injected', 'cmd_global', ['self', 'id', 'i']),
    ('Rendering/CommandBuffer', 'SetGlobalInteger_Injected', 'cmd_global', ['self', 'id', 'i']),
    ('Rendering/CommandBuffer', 'SetGlobalVector_Injected', 'cmd_global', ['self', 'id', 'v4']),
    ('Rendering/CommandBuffer', 'SetGlobalColor_Injected', 'cmd_global', ['self', 'id', 'v4']),
    ('Rendering/CommandBuffer', 'SetGlobalMatrix_Injected', 'cmd_global', ['self', 'id', 'm4']),
    ('Rendering/CommandBuffer', 'SetComputeFloatParam_Injected', 'compute', ['self', 'p', 'id', 'f']),
    ('Rendering/CommandBuffer', 'SetComputeIntParam_Injected', 'compute', ['self', 'p', 'id', 'i']),
    ('Rendering/CommandBuffer', 'SetComputeVectorParam_Injected', 'compute', ['self', 'p', 'id', 'v4']),
    ('Rendering/CommandBuffer', 'SetComputeMatrixParam_Injected', 'compute', ['self', 'p', 'id', 'm4']),
    ('ComputeShader', 'SetFloat_Injected', 'compute', ['self', 'id', 'f']),
    ('ComputeShader', 'SetInt_Injected', 'compute', ['self', 'id', 'i']),
    ('ComputeShader', 'SetVector_Injected', 'compute', ['self', 'id', 'v4']),
    ('Material', 'SetFloatImpl_Injected', 'material', ['self', 'id', 'f']),
    ('Material', 'SetIntImpl_Injected', 'material', ['self', 'id', 'i']),
    ('Material', 'SetColorImpl_Injected', 'material', ['self', 'id', 'v4']),
    ('Material', 'SetMatrixImpl_Injected', 'material', ['self', 'id', 'm4']),
    ('Material', 'SetTextureImpl_Injected', 'material', ['self', 'id', 'p']),
    ('Light', 'set_color_Injected', 'light_color', ['self', 'v4']),
    ('Light', 'set_intensity_Injected', 'light_intensity', ['self', 'f']),
    ('RenderSettings', 'set_ambientLight_Injected', 'render_ambient', ['v4']),
    ('RenderSettings', 'set_ambientSkyColor_Injected', 'render_ambient_sky', ['v4']),
    ('RenderSettings', 'set_fogColor_Injected', 'render_fog_color', ['v4']),
]


def wrapper_vas(build):
    want = {(CORE + t, m) for t, m, _, _ in SPECS}
    out = {}
    for line in open(gh_env.build_dir(build) / 'inspector/methodDefinitions.tsv', encoding='utf-8'):
        p = line.rstrip('\n').split('\t')
        if len(p) > 2 and p[0].startswith('0x'):
            name = p[2].split('(')[0].split(' ')[-1]
            if (p[1], name) in want:
                out.setdefault((p[1], name), int(p[0], 16))
    return out


def icall_slot(pe, va):
    """The slot a wrapper loads first and later stores the resolved pointer back to."""
    base = pe.OPTIONAL_HEADER.ImageBase
    md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_64)
    loads, stores = [], set()
    for i in md.disasm(pe.get_data(va - base, 0x80), va):
        if i.mnemonic == 'mov' and 'qword ptr [rip' in i.op_str:
            disp = int(i.op_str.split('rip ')[1].split(']')[0].replace(' ', ''), 16)
            target = i.address + i.size + disp
            (stores.add(target) if i.op_str.startswith('qword ptr') else loads.append(target))
        if i.mnemonic in ('jmp', 'ret', 'int3') and stores:
            break
    return next((t for t in loads if t in stores), None)


def resolve(build):
    pe = pefile.PE(str(gh_env.build_dir(build) / 'GameAssembly.dll'), fast_load=True)
    base = pe.OPTIONAL_HEADER.ImageBase
    vas = wrapper_vas(build)
    targets, missing = [], []
    for t, m, kind, args in SPECS:
        va = vas.get((CORE + t, m))
        slot = icall_slot(pe, va) if va else None
        if slot is None:
            missing.append(f'{t}.{m}')
            continue
        targets.append({'name': f'{t.split("/")[-1]}.{m}', 'kind': kind, 'args': args,
                        'slot_rva': slot - base})
    return targets, missing
