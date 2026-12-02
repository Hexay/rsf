# fix-gatelane handover

Split out of fix-speedgate (research/speed/gate-throughput.md lands with that branch).

- Bug: tools/locked.sh `small_head` took the oldest class-1 gate ticket of any kind. Only ab-bytes/det-twice
  waiters running a locked.sh that knows the lane may take `.gate-small.lock`. Any other small waiter (a small
  `regress run`, or a small ab-bytes on an older locked.sh) at that head kept the lane idle: out/.locks.log had
  0 `[lane2]` holds from its landing (339ba762e, 08:42) to 14:00 on 2026-12-02, while rf-livestock's small
  ab-bytes waited from 11:27.
- Fix: lane2 takers also write `out/.locks.queue/gate.lane2/<ticket name>`, and that queue's oldest live ticket
  is the lane's head. Dead tickets are dropped. Served or left requests remove both tickets.
- Proof: tools/gate-class-test.sh case "an older small that can't use it doesn't hold it" fails on the previous
  locked.sh and passes now; the rest of the gate-class suite passes. Lock tooling only, so no replay output can move.
- Effect needs agents to merge master: an old locked.sh never queues for lane2, so it can no longer block it, but
  it can't use the lane either.
