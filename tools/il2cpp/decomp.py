"""decomp.py <op> <arg> [--limit N] [--build B] [--out FILE] : query the analysed client project.

  serve                  hold the project open on 127.0.0.1:IL2CPP_PORT (background it); other
                         invocations go through it, so parallel callers share one JVM
  find   <query>         list methods: 'Type::MethodPrefix', a substring, or a 0x VA
  decomp <query>         Ghidra C for each match (--limit caps how many)
  refs   <0xVA>          every code site referencing a VA (raw .text scan: calls, metadata/static/
                         icall slots) with the owning method
  sym    <regex>         labels by regex (TI_/MI_/SL_ prefixes = TypeInfo/MethodInfo/string literal)
  sig    "<0xVA> <C>"    set a function's C signature, e.g. "0x182381fd0 void f(VolumeClouds * this,
                         MethodInfo * method)" (the inspector drops `this` on many methods)

Every op except serve needs the server (`task il2cpp:serve`); clients run under any python.
"""
import argparse
import json
import os
import socket
import sys

DEFAULT_BUILD = '26140533'
PORT = int(os.environ.get('IL2CPP_PORT', '28990'))


def ask(req):
    with socket.create_connection(('127.0.0.1', PORT), timeout=5) as s:
        s.settimeout(None)
        s.sendall((json.dumps(req) + '\n').encode())
        chunks = []
        while data := s.recv(1 << 16):
            chunks.append(data)
    return b''.join(chunks).decode('utf-8', 'replace')


def local_session(build):
    sys.path.insert(0, os.path.dirname(__file__))
    import gh_env
    gh_env.start()
    from decomp_core import Session
    return Session(build)


def serve(build):
    import socketserver
    session = local_session(build)

    class Handler(socketserver.StreamRequestHandler):
        def handle(self):
            req = json.loads(self.rfile.readline())
            try:
                out = session.handle(req)
            except Exception as e:  # noqa: BLE001 - report to the caller, keep serving
                out = f'error: {e!r}'
            self.wfile.write(out.encode('utf-8', 'replace'))

    # One request at a time: DecompInterface is not thread-safe.
    with socketserver.TCPServer(('127.0.0.1', PORT), Handler) as srv:
        print(f'serving build {build} on 127.0.0.1:{PORT}', flush=True)
        try:
            srv.serve_forever()
        finally:
            session.close()


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('op', choices=['serve', 'find', 'decomp', 'refs', 'sym', 'sig'])
    ap.add_argument('arg', nargs='?', default='')
    ap.add_argument('--limit', type=int, default=20)
    ap.add_argument('--build', default=DEFAULT_BUILD)
    ap.add_argument('--out')
    a = ap.parse_args()
    if a.op == 'serve':
        return serve(a.build)
    req = {'op': a.op, 'arg': a.arg, 'limit': a.limit}
    try:
        out = ask(req)
    except ConnectionRefusedError:
        sys.exit(f'no il2cpp server on 127.0.0.1:{PORT}: start `task il2cpp:serve` (background)')
    if a.out:
        with open(a.out, 'w', encoding='utf-8') as f:
            f.write(out)
        print(f'{a.out}: {out.count(chr(10))} lines')
    else:
        sys.stdout.buffer.write(out.encode('utf-8', 'replace') + b'\n')


if __name__ == '__main__':
    main()
