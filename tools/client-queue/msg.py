"""Lane M: client-bound RPCs without a typed decoder, most seen in the captures first.

From the last gate run's msg.log (`task client:gate -- --only msg`); names never seen follow in name order.
"""
import importlib.util

from common import GATE, ROOT, row, todo

LIMIT = 60


def gate_msg():
    spec = importlib.util.spec_from_file_location("gate_msg", ROOT / "tools/client-gate/msg.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def main():
    log = GATE / "msg.log"
    if not log.exists():
        todo("M", "untyped client-bound RPCs", "no out/client/gate/msg.log: tools/client-gate.sh --only msg")
        return
    names = gate_msg().open_names(log.read_text(encoding="utf-8", errors="replace"))
    if not names:
        todo("M", "untyped client-bound RPCs", "msg.log has no `msg open:` lines (captures absent, or all typed)")
        return
    for name, seen, layouts, writer in names[:LIMIT]:
        row("M", f"type RPC {name}", f"seen {seen} in captures; layout {layouts}; sent by {writer}",
            "crates/rsf-client/README.md, Decoders: adding a decoder")
    if len(names) > LIMIT:
        row("M", f"{len(names) - LIMIT} more untyped RPCs", "docs/client/MESSAGES.md, RPCs table: Decoded = layout", "-")


if __name__ == "__main__":
    main()
