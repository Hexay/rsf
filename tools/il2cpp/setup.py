"""setup.py <build> [stage ...] : build the client Ghidra project (no whole-program analysis).

Stages, in order (default: every stage not yet done, recorded in <project>/stages.json):
  inspect  Il2CppInspector -> ghidra-in/{metadata.json, cpp/appdata/il2cpp-types.h}
  import   GameAssembly.dll into out/il2cpp/<build>/ghidra/client.gpr, unanalysed
  extents  .pdata function ranges -> ghidra-in/extents.tsv (decomp disassembles one range on demand)
  labels   method, TypeInfo, MethodInfo and string-literal labels from inspector/*.tsv
  types    parse il2cpp-types.h into the program's data types (field names in decompiles)
"""
import json
import os
import struct
import subprocess
import sys
import time

import gh_env

STAGES = ['inspect', 'import', 'extents', 'labels', 'types']


def inspect(build):
    out = gh_env.inputs(build)
    out.mkdir(parents=True, exist_ok=True)
    b = gh_env.build_dir(build)
    env = dict(os.environ, DOTNET_ROOT=str(gh_env.DOTNET10))
    subprocess.run([str(gh_env.INSPECTOR), '-i', str(b / 'GameAssembly.dll'),
                    '-m', str(b / 'global-metadata.dat'), '--select-outputs',
                    '-h', str(out / 'cpp'), '-o', str(out / 'metadata.json')], check=True, env=env)


def extents(build):
    import pefile
    pe = pefile.PE(str(gh_env.build_dir(build) / 'GameAssembly.dll'), fast_load=True)
    base = pe.OPTIONAL_HEADER.ImageBase
    d = pe.OPTIONAL_HEADER.DATA_DIRECTORY[pefile.DIRECTORY_ENTRY['IMAGE_DIRECTORY_ENTRY_EXCEPTION']]
    data = pe.get_data(d.VirtualAddress, d.Size)
    rows = sorted({(b, e) for b, e, _ in struct.iter_unpack('<III', data) if b})
    with open(gh_env.inputs(build) / 'extents.tsv', 'w') as f:
        f.writelines(f'{base + b:#x}\t{base + e:#x}\n' for b, e in rows)
    print(f'extents: {len(rows)}')


def labels(pg, prog, build):
    from ghidra.program.model.symbol import SourceType, SymbolUtilities
    from decomp_core import label_rows
    st, space = prog.getSymbolTable(), prog.getAddressFactory().getDefaultAddressSpace()
    n = 0
    with pg.transaction(prog, 'il2cpp labels'):
        for va, name in label_rows(build):
            st.createLabel(space.getAddress(va), SymbolUtilities.replaceInvalidChars(name, True),
                           SourceType.IMPORTED)
            n += 1
    print(f'labels: {n}')


def types(pg, prog, build):
    from ghidra.app.util.cparser.C import CParserUtils
    from ghidra.program.model.data import DataTypeManager
    from jpype import JArray, JString
    h = gh_env.inputs(build) / 'cpp/appdata/il2cpp-types.h'
    with pg.transaction(prog, 'il2cpp types'):
        res = CParserUtils.parseHeaderFiles(JArray(DataTypeManager)([]), JArray(JString)([str(h)]),
                                            JArray(JString)([]), JArray(JString)(['-D_GHIDRA_']),
                                            prog.getDataTypeManager(), pg.task_monitor())
    print(f'types: successful={res.successful()}')
    if not res.successful():
        print(str(res.getFormattedParseMessage(None))[-4000:])
        raise SystemExit(1)


def open_project(build, create):
    from ghidra.base.project import GhidraProject
    d = gh_env.project_dir(build)
    if create and not (d / f'{gh_env.PROJECT_NAME}.gpr').exists():
        d.mkdir(parents=True, exist_ok=True)
        return GhidraProject.createProject(str(d), gh_env.PROJECT_NAME, False)
    return GhidraProject.openProject(str(d), gh_env.PROJECT_NAME, True)


def main():
    build, want = sys.argv[1], sys.argv[2:]
    state_file = gh_env.project_dir(build) / 'stages.json'
    done = json.loads(state_file.read_text()) if state_file.exists() else []
    todo = want or [s for s in STAGES if s not in done]

    def mark(stage, t):
        nonlocal done
        done = sorted(set(done) | {stage}, key=STAGES.index)
        state_file.parent.mkdir(parents=True, exist_ok=True)
        state_file.write_text(json.dumps(done))
        print(f'stage {stage}: {time.time() - t:.0f}s', flush=True)

    for stage, fn in (('inspect', inspect), ('extents', extents)):
        if stage in todo:
            t = time.time()
            fn(build)
            mark(stage, t)
    todo = [s for s in todo if s in ('import', 'labels', 'types')]
    if not todo:
        return
    pg = gh_env.start()
    gp = open_project(build, create='import' in todo)
    try:
        if 'import' in todo:
            from java.io import File
            t = time.time()
            prog = gp.importProgram(File(str(gh_env.build_dir(build) / 'GameAssembly.dll')))
            gp.saveAs(prog, '/', 'GameAssembly.dll', True)
            mark('import', t)
        else:
            prog = gp.openProgram('/', 'GameAssembly.dll', False)
        for stage, fn in (('labels', labels), ('types', types)):
            if stage in todo:
                t = time.time()
                fn(pg, prog, build)
                gp.save(prog)
                mark(stage, t)
    finally:
        gp.close()


if __name__ == '__main__':
    main()
