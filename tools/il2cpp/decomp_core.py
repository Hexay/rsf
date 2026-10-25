"""Ghidra-side queries over the client project: method lookup, on-demand decompile, xrefs.

The project is never auto-analysed: a function is disassembled within its .pdata range, created
and given the inspector's C signature the first time it is decompiled (see setup.py).
"""
import bisect
import re

import gh_env

METHOD_TABLES = ('methodDefinitions', 'constructedGenericMethods')
DATA_TABLES = {'typeInfoPointers': 'TI_', 'methodInfoPointers': 'MI_', 'stringLiterals': 'SL_'}


def _tsv(build, table):
    for line in open(gh_env.build_dir(build) / 'inspector' / f'{table}.tsv', encoding='utf-8'):
        p = line.rstrip('\n').split('\t')
        if len(p) > 2 and p[0].startswith('0x'):
            yield p


def short_method(type_path, sig):
    """'Assembly-CSharp.dll/Ns.Type', 'Void %a51e...()' -> 'Type::%a51ea44d'."""
    name = sig.split('(')[0].split(' ')[-1]
    if name.startswith('%'):
        name = name[:9]
    return f"{type_path.split('/')[-1]}::{name}"


def demangle(m):
    """Itanium nested names as the inspector emits them: _ZN8TypeInfo6System6ObjectE -> TypeInfo::System::Object."""
    out, i = [], 3 if m.startswith('_ZN') else 0
    depth = 0
    while i < len(m):
        c = m[i]
        if c.isdigit():
            j = i
            while m[j].isdigit():
                j += 1
            n = int(m[i:j])
            out.append(('::' if out and out[-1] not in ('<', ',') else '') + m[j:j + n])
            i = j + n
        elif c == 'I':
            out.append('<')
            depth += 1
            i += 1
        elif c == 'E' and depth:
            out.append('>')
            depth -= 1
            i += 1
        else:
            i += 1
    return ''.join(out)


def label_rows(build):
    for t in METHOD_TABLES:
        for p in _tsv(build, t):
            yield int(p[0], 16), short_method(p[1], p[2])
    for t, prefix in DATA_TABLES.items():
        for p in _tsv(build, t):
            text = p[4] if t == 'stringLiterals' and len(p) > 4 else demangle(p[3])
            yield int(p[0], 16), prefix + text[:120]


class MethodIndex:
    def __init__(self, build):
        self.by_va, self.sig, self.rows = {}, {}, []
        for t in METHOD_TABLES:
            for p in _tsv(build, t):
                va, name = int(p[0], 16), f"{p[1].split('/')[-1]}::{p[2]}"
                self.by_va.setdefault(va, name)
                if len(p) > 5 and p[5]:
                    self.sig.setdefault(va, p[5])
                self.rows.append((va, name))
        self.ext = [tuple(int(x, 16) for x in line.split('\t'))
                    for line in open(gh_env.inputs(build) / 'extents.tsv')]
        self.starts = [b for b, _ in self.ext]

    def extent(self, va):
        i = bisect.bisect_right(self.starts, va) - 1
        if i >= 0 and self.ext[i][0] <= va < self.ext[i][1]:
            return self.ext[i]
        return None

    def find(self, query, limit):
        if re.fullmatch(r'0x[0-9a-fA-F]+', query):
            va = int(query, 16)
            return [(va, self.by_va.get(va, '?'))]
        if '::' in query:
            t, m = query.split('::', 1)
            hits = [(va, n) for va, n in self.rows
                    if n.split('::', 1)[0] == t and n.split('::', 1)[1].split('(')[0].split(' ')[-1].startswith(m)]
        else:
            q = query.lower()
            hits = [(va, n) for va, n in self.rows if q in n.lower()]
        return list(dict(hits).items())[:limit]


class Session:
    def __init__(self, build):
        from ghidra.app.decompiler import DecompInterface, DecompileOptions
        from ghidra.base.project import GhidraProject

        self.build, self.xrefs = build, None
        self.index = MethodIndex(build)
        self.gp =GhidraProject.openProject(str(gh_env.project_dir(build)), gh_env.PROJECT_NAME, True)
        self.prog = self.gp.openProgram('/', 'GameAssembly.dll', False)
        self.dec = DecompInterface()
        opts = DecompileOptions()
        opts.grabFromProgram(self.prog)
        self.dec.setOptions(opts)
        self.dec.openProgram(self.prog)
        self.space = self.prog.getAddressFactory().getDefaultAddressSpace()
        self.fm = self.prog.getFunctionManager()

    def addr(self, va):
        return self.space.getAddress(va)

    def ensure_function(self, va, callees=True):
        """Create the function at va from its .pdata range with the inspector's signature; with
        callees, also its direct callees (their signatures shape argument recovery)."""
        from ghidra.program.model.symbol import SourceType

        fn = self.fm.getFunctionContaining(self.addr(va))
        ext = self.index.extent(va)
        if fn is None and ext is None:
            return None
        tx = self.prog.startTransaction('decomp on demand')
        try:
            if fn is None:
                fn = self._create(ext)
            if fn is not None and fn.getSignatureSource() != SourceType.IMPORTED:
                self._apply_signature(fn)
            if fn is not None and callees:
                for ins in self.prog.getListing().getInstructions(fn.getBody(), True):
                    if ins.getFlowType().isCall():
                        for target in ins.getFlows():
                            t = target.getOffset()
                            if self.fm.getFunctionAt(target) is None and self.index.extent(t):
                                callee = self._create(self.index.extent(t))
                                if callee is not None:
                                    self._apply_signature(callee)
        finally:
            self.prog.endTransaction(tx, True)
        return fn

    def _create(self, ext):
        from ghidra.app.cmd.disassemble import DisassembleCommand
        from ghidra.app.cmd.function import CreateFunctionCmd
        from ghidra.program.model.address import AddressSet
        from ghidra.program.model.symbol import SourceType
        from ghidra.util.task import TaskMonitor
        start, body = self.addr(ext[0]), AddressSet(self.addr(ext[0]), self.addr(ext[1] - 1))
        DisassembleCommand(start, body, True).applyTo(self.prog, TaskMonitor.DUMMY)
        CreateFunctionCmd(None, start, body, SourceType.ANALYSIS).applyTo(self.prog, TaskMonitor.DUMMY)
        return self.fm.getFunctionAt(start)

    def _apply_signature(self, fn, sig=None):
        """Inspector signatures without `this` are skipped: many such methods do take one in rcx
        (the inspector's static flag is unreliable on this obfuscated build); use op `sig`."""
        from ghidra.app.cmd.function import ApplyFunctionSignatureCmd, FunctionRenameOption
        from ghidra.app.services import DataTypeManagerService
        from ghidra.app.util.cparser.C import CParserUtils
        from ghidra.program.model.symbol import SourceType
        from ghidra.util.task import TaskMonitor
        from jpype import JObject
        explicit = sig is not None
        sig = sig or self.index.sig.get(fn.getEntryPoint().getOffset())
        if not sig or not (explicit or re.search(r'\* this[,)]', sig)):
            return 'no usable signature'
        try:
            fdef = CParserUtils.parseSignature(JObject(None, DataTypeManagerService), self.prog, sig)
        except Exception as e:  # noqa: BLE001 - a type the header lacks; keep the inferred signature
            return f'parse failed: {e}'
        if fdef is None:
            return 'parse failed'
        ApplyFunctionSignatureCmd(fn.getEntryPoint(), fdef, SourceType.IMPORTED, False,
                                  FunctionRenameOption.NO_CHANGE).applyTo(self.prog, TaskMonitor.DUMMY)
        return 'applied'

    def set_signature(self, va, sig):
        fn = self.ensure_function(va, callees=False)
        if fn is None:
            return f'no function at {va:#x}'
        tx = self.prog.startTransaction('sig')
        try:
            return self._apply_signature(fn, sig)
        finally:
            self.prog.endTransaction(tx, True)

    def name_of(self, fn):
        ep = fn.getEntryPoint().getOffset()
        return self.index.by_va.get(ep) or fn.getName(True)

    def decompile(self, va, timeout=120):
        from ghidra.util.task import ConsoleTaskMonitor
        fn = self.ensure_function(va)
        if fn is None:
            return f'// no function at {va:#x}\n'
        res = self.dec.decompileFunction(fn, timeout, ConsoleTaskMonitor())
        if not res.decompileCompleted():
            return f'// decompile failed at {va:#x}: {res.getErrorMessage()}\n'
        return f'// {self.name_of(fn)} @ {fn.getEntryPoint().getOffset():#x}\n' + str(res.getDecompiledFunction().getC())

    def refs_to(self, va, limit):
        """Every code site referencing va, with the owning method (xrefs.py)."""
        if self.xrefs is None:
            from xrefs import RawXrefs
            self.xrefs = RawXrefs(self.build)
        out = []
        for site, kind in self.xrefs.sites(va)[:limit]:
            ext = self.index.extent(site)
            owner = self.index.by_va.get(ext[0], f'{ext[0]:#x}') if ext else '?'
            out.append(f'{site:#x}\t{kind}\t{ext[0] if ext else 0:#x}\t{owner}')
        return out

    def symbols(self, pattern, limit):
        rx, out = re.compile(pattern, re.I), []
        for s in self.prog.getSymbolTable().getAllSymbols(True):
            if rx.search(s.getName(True)):
                out.append(f'{s.getAddress().getOffset():#x}\t{s.getName(True)[:200]}')
                if len(out) >= limit:
                    break
        return out

    def handle(self, req):
        op, arg, limit = req['op'], req.get('arg', ''), int(req.get('limit', 20))
        if op == 'find':
            return '\n'.join(f'{va:#x}\t{n}' for va, n in self.index.find(arg, limit))
        if op == 'decomp':
            return '\n'.join(self.decompile(va) for va, _ in self.index.find(arg, limit))
        if op == 'refs':
            return '\n'.join(self.refs_to(int(arg, 16), limit))
        if op == 'sym':
            return '\n'.join(self.symbols(arg, limit))
        if op == 'sig':
            va, sig = arg.split(' ', 1)
            return self.set_signature(int(va, 16), sig)
        return f'unknown op {op}'

    def close(self):
        self.dec.dispose()
        self.gp.save(self.prog)
        self.gp.close()
