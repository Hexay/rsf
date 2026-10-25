"""Whole-binary references by raw scan of the code sections (.text and il2cpp; the Ghidra project
is never globally analysed).

Finds call/jmp rel32 to a target and RIP-relative disp32 operands resolving to it (metadata
slots, statics, icall pointers). A disp32 hit assumes the displacement ends the instruction or
is followed by an imm8/imm32, so a rare false positive is possible; decompile the owner to confirm.
"""
import numpy as np
import pefile

import gh_env

CHUNK = 1 << 24
EXECUTE = 0x20000000


class RawXrefs:
    def __init__(self, build):
        pe = pefile.PE(str(gh_env.build_dir(build) / 'GameAssembly.dll'), fast_load=True)
        base = pe.OPTIONAL_HEADER.ImageBase
        self.sections = []
        for s in pe.sections:
            if s.Characteristics & EXECUTE:
                raw = s.get_data()
                # Unaligned int32 at every byte offset, without copying.
                rel = np.ndarray((len(raw) - 3,), dtype='<i4', buffer=raw, strides=(1,))
                self.sections.append((base + s.VirtualAddress, raw, rel))

    def sites(self, target):
        """[(site_va, kind)] for every reference to target."""
        out = set()
        for sva, raw, rel_all in self.sections:
            for tail, kind in ((4, 'disp'), (5, 'disp+imm8'), (8, 'disp+imm32')):
                want = target - sva - tail
                for c in range(0, len(rel_all), CHUNK):
                    rel = rel_all[c:c + CHUNK].astype(np.int64)
                    hit = np.nonzero(rel + np.arange(c, c + len(rel), dtype=np.int64) == want)[0] + c
                    for h in hit.tolist():
                        prev = raw[h - 1] if h else 0
                        if tail == 4 and prev in (0xE8, 0xE9):
                            out.add((sva + h - 1, 'call' if prev == 0xE8 else 'jmp'))
                        else:
                            out.add((sva + h, kind))
        return sorted(out)
