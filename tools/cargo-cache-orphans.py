#!/usr/bin/env python3
"""Cargo build dirs under CARGO_BUILD_BUILD_DIR's root whose worktree is gone (reclaimable disk).

usage: python3 -I tools/cargo-cache-orphans.py [--root /srv/agents/cache/cargo] [--all] [--delete]
Prints `<GiB> <idle days> <live|GONE|?> <build dir> <worktree>`, biggest first, and the GONE total.
--delete removes the GONE ones (a coordinator decision: never from an agent); `?` (no dep-info to name the
worktree) is never deleted.
"""
import argparse
import os
import re
import shutil
import time

WORKTREE = re.compile(rb'(/srv/agents/work/[^/\s:]+)/')


def owner(build_dir):
    """The worktree a build dir compiles: the first absolute source path in a deps/*.d dep-info file."""
    for profile in sorted(os.listdir(build_dir)):
        deps = os.path.join(build_dir, profile, 'deps')
        if not os.path.isdir(deps):
            continue
        for name in os.listdir(deps):
            if name.endswith('.d'):
                with open(os.path.join(deps, name), 'rb') as f:
                    if m := WORKTREE.search(f.read(65536)):
                        return m.group(1).decode()
    return None


def usage(path):
    """(bytes on disk, newest mtime) under path; cargo hard-links outputs, so each inode counts once."""
    size, newest, seen = 0, 0.0, set()
    for d, _, files in os.walk(path):
        for n in files:
            try:
                st = os.lstat(os.path.join(d, n))
            except OSError:
                continue
            if (st.st_dev, st.st_ino) in seen:
                continue
            seen.add((st.st_dev, st.st_ino))
            size += st.st_blocks * 512
            newest = max(newest, st.st_mtime)
    return size, newest


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--root', default='/srv/agents/cache/cargo')
    ap.add_argument('--all', action='store_true', help='also list live and unknown dirs')
    ap.add_argument('--delete', action='store_true')
    a = ap.parse_args()
    rows = []
    for top in sorted(os.listdir(a.root)):
        tp = os.path.join(a.root, top)
        if not os.path.isdir(tp):
            continue
        # {workspace-path-hash} = <2 hex>/<14 hex>; anything else directly under the root is its own dir
        subs = [os.path.join(tp, s) for s in os.listdir(tp)] if re.fullmatch(r'[0-9a-f]{2}', top) else [tp]
        for bd in filter(os.path.isdir, subs):
            wt = owner(bd)
            state = '?' if wt is None else 'live' if os.path.isdir(wt) else 'GONE'
            size, newest = usage(bd)
            rows.append((size, newest, state, bd, wt or '-'))
    rows.sort(reverse=True)
    now = time.time()
    for size, newest, state, bd, wt in rows:
        if a.all or state == 'GONE':
            print(f'{size / 2**30:6.1f} {(now - newest) / 86400:5.1f}d {state:4s} {bd} {wt}')
    gone = [r for r in rows if r[2] == 'GONE']
    print(f'GONE: {len(gone)} dirs, {sum(r[0] for r in gone) / 2**30:.1f} GiB of {sum(r[0] for r in rows) / 2**30:.1f} GiB')
    if a.delete:
        for _, _, _, bd, _ in gone:
            shutil.rmtree(bd)
            print(f'deleted {bd}')


if __name__ == '__main__':
    main()
