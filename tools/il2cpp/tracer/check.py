"""check.py [--build B] [--unity-player PATH] : offline check of everything the tracer resolves
before attaching: setter and getter icall slots + names, the icall resolver every wrapper calls
(must be il2cpp_resolve_icall's jmp target), the IL2CPP exports the agent binds, the C# types in
state_config.py, and (with --unity-player) that wrapper-less getters are registered by name."""
import argparse
import re
import sys
from pathlib import Path

sys.path[:0] = [str(Path(__file__).resolve().parent), str(Path(__file__).resolve().parents[1])]
import capstone  # noqa: E402
import pefile  # noqa: E402

import gh_env  # noqa: E402
import getters  # noqa: E402
import state_config  # noqa: E402
import targets  # noqa: E402

API_FILE = Path(__file__).parent / 'agent/il2cpp.js'


def exports(pe):
    pe.parse_data_directories(directories=[pefile.DIRECTORY_ENTRY['IMAGE_DIRECTORY_ENTRY_EXPORT']])
    base = pe.OPTIONAL_HEADER.ImageBase
    return {s.name.decode(): base + s.address for s in pe.DIRECTORY_ENTRY_EXPORT.symbols if s.name}


def jmp_target(pe, va):
    md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_64)
    i = next(md.disasm(pe.get_data(va - pe.OPTIONAL_HEADER.ImageBase, 16), va))
    return int(i.op_str, 16) if i.mnemonic == 'jmp' else va


def managed_types(build):
    seen = set()
    for line in open(gh_env.build_dir(build) / 'inspector/methodDefinitions.tsv', encoding='utf-8'):
        p = line.split('\t', 2)
        if len(p) > 1 and '/' in p[1]:
            seen.add(p[1].split('/', 1)[1])
    return seen


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--build', default='26140533')
    ap.add_argument('--unity-player', default='', help="the client install's UnityPlayer.dll")
    a = ap.parse_args()
    ok = True
    tlist, missing = targets.resolve(a.build)
    print(f'setters: {len(tlist)} slotted, missing {missing or "none"}, '
          f'without icall name {[t["name"] for t in tlist if not t["icall"]] or "none"}')
    ok &= not missing and all(t['icall'] for t in tlist)
    gspec, unslotted, resolvers = getters.resolve(a.build)
    _, _, setter_resolvers = targets.resolve_specs(a.build, targets.SPECS)
    print(f'getters: {len(gspec) - len(unslotted)} slotted, {len(unslotted)} wrapper-less: {unslotted}')

    pe = pefile.PE(str(gh_env.build_dir(a.build) / 'GameAssembly.dll'), fast_load=True)
    ex = exports(pe)
    want = re.findall(r'^\s+(il2cpp_\w+):', API_FILE.read_text(encoding='utf-8'), re.M)
    absent = [w for w in want if w not in ex]
    print(f'IL2CPP exports: {len(want) - len(absent)}/{len(want)} present, missing {absent or "none"}')
    ok &= not absent
    real = jmp_target(pe, ex['il2cpp_resolve_icall'])
    all_res = {r for r in resolvers | setter_resolvers if r}
    print(f'icall resolver: wrappers call {[hex(r) for r in sorted(all_res)]}, '
          f'il2cpp_resolve_icall -> {real:#x}')
    ok &= all_res == {real}

    known = managed_types(a.build)
    absent = [r['type'] for r in state_config.rows()
              if '/'.join([*r['ns'].split('.'), r['type']] if r['ns'] else [r['type']]) not in known]
    print(f'state_config types: {len(state_config.OBJECTS) - len(absent)}/{len(state_config.OBJECTS)} found, '
          f'missing {absent or "none"}')
    ok &= not absent

    if a.unity_player:
        blob = Path(a.unity_player).read_bytes()
        names = [gspec[u]['icall'] for u in unslotted]
        gone = [n for n in names if n.encode() + b'\0' not in blob]
        print(f'wrapper-less getters registered in UnityPlayer.dll: {len(names) - len(gone)}/{len(names)}, '
              f'missing {gone or "none"}')
        ok &= not gone
    print('check: OK' if ok else 'check: FAILED')
    sys.exit(0 if ok else 1)


if __name__ == '__main__':
    main()
