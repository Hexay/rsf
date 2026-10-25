"""declit.py <decomp.c>... : decrypt the Assembly-CSharp string literals a decompile passes to the
literal-decrypt helpers (`helper(_SL_<cipher>, key, 0)`); prints file:line, helper, plaintext.

Each helper variant is decompiled once through the decomp server (cache: out/il2cpp/<build>/
trace/declit/) and its LCG parsed: per char k = k*mul + add; byte = lo(char) - (k >> sh) or
lo(char) ^ (k >> sh); the bytes are UTF-8. SL_ labels cut literals at 120 chars, so longer
plaintexts come out truncated.
"""
import os
import re
import subprocess
import sys

import gh_env

BUILD = os.environ.get('IL2CPP_BUILD', '26140533')
# Obfuscated name of the static class holding the decrypt helpers; build-pinned.
HELPER_CLASS = '2a27ecf97551e500600851e442879d7d1e89d0de'
CACHE = gh_env.build_dir(BUILD) / 'trace/declit'
DECOMP = gh_env.REPO / 'tools/il2cpp/decomp.py'
CALL = re.compile(rf'_{HELPER_CLASS}___([0-9a-f]{{8}})\s*\(\s*_?SL_([^\s,]+)\s*,\s*(-?0x[0-9a-f]+|\d+)', re.S)


def helper_vas():
    out = {}
    for line in open(gh_env.build_dir(BUILD) / 'inspector/methodDefinitions.tsv', encoding='utf-8'):
        p = line.rstrip('\n').split('\t')
        if len(p) > 2 and p[0].startswith('0x') and p[1].endswith('%' + HELPER_CLASS):
            m = re.search(r'%([0-9a-f]{8})', p[2])
            if m:
                out[m.group(1)] = p[0]
    return out


def u32(s):
    s = s.strip()
    v = int(s.lstrip('-'), 0)
    return (-v if s.startswith('-') else v) & 0xffffffff


def variant(h, va):
    path = CACHE / f'{h}.c'
    if not path.exists():
        subprocess.run([sys.executable, str(DECOMP), 'decomp', va, '--out', str(path)], capture_output=True)
    c = path.read_text(encoding='utf-8')
    step = re.search(r'param_2 = param_2 \* (-?0x[0-9a-f]+|\d+) \+ (-?0x[0-9a-f]+|\d+);', c)
    sh = re.search(r'\(uint\)param_2 >> (0x[0-9a-f]+|\d+)\)', c)
    if not step or not sh:
        return None
    op = '^' if re.search(r'>> (0x[0-9a-f]+|\d+)\) \^', c) else '-'
    return u32(step.group(1)), u32(step.group(2)), int(sh.group(1), 0), op


def decrypt(s, key, v):
    mul, add, sh, op = v
    k, out = key, bytearray()
    for ch in s:
        k = (k * mul + add) & 0xffffffff
        b = (k >> sh) & 0xff
        out.append(((ord(ch) ^ b) if op == '^' else (ord(ch) - b)) & 0xff)
    return out.decode('utf-8', 'replace')


def main():
    sys.stdout.reconfigure(encoding='utf-8')
    CACHE.mkdir(parents=True, exist_ok=True)
    vas, variants = helper_vas(), {}
    for f in sys.argv[1:]:
        text = open(f, encoding='utf-8').read()
        for m in CALL.finditer(text):
            h, s, key = m.group(1), m.group(2), u32(m.group(3))
            if h not in variants:
                variants[h] = variant(h, vas[h]) if h in vas else None
            v = variants[h]
            line = text.count('\n', 0, m.start()) + 1
            print(f'{os.path.basename(f)}:{line}\t{h}\t' + (decrypt(s, key, v) if v else f'<unparsed {s}>'))


if __name__ == '__main__':
    main()
