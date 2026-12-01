"""Render `uwctl raw dump --format pairs` output as 16-column hex grids.

usage: python -I pairs2grid.py <pairs-file> [--diff <other-pairs-file>]
With --diff, only addresses whose value differs between the two files are
listed. Only the last block of a file is used (files are appended to).
"""
import sys

def load(path):
    rows = {}
    with open(path, encoding="utf-8") as f:
        for line in f:
            if line.startswith("# "):        # new block: keep only the latest
                rows = {}
                continue
            line = line.strip()
            if line.startswith("0x") and "=" in line:
                a, v = line.split("=", 1)
                try:
                    rows[int(a, 16)] = None if v == "??" else int(v, 16)
                except ValueError:
                    pass
    return rows

def grid(rows, title):
    print(title)
    for base in range(min(rows) // 16 * 16, max(rows) + 1, 16):
        cells = []
        for a in range(base, base + 16):
            v = rows.get(a)
            cells.append("   " if v is None else f" {v:02X}" if v < 0x100 else "???")
        print(f"{base:03X}: " + " ".join(cells))

def main():
    args = sys.argv[1:]
    only = None
    if "--only" in args:                       # --only 0xF00-0xF5F: restrict to an address range
        i = args.index("--only")
        first, last = args[i + 1].split("-")
        only = range(int(first, 16), int(last, 16) + 1)
        del args[i:i + 2]
    rows = load(args[0])
    if "--diff" in args[1:]:
        other = load(args[args.index("--diff") + 1])
        keys = sorted(set(rows) | set(other))
        if only is not None:
            keys = [a for a in keys if a in only]
        changed = 0
        for a in keys:
            a_, b_ = rows.get(a), other.get(a)
            if a_ != b_:
                changed += 1
                fa = "??" if a_ is None else f"{a_:02X}"
                fb = "??" if b_ is None else f"{b_:02X}"
                print(f"0x{a:03X}: {fa} -> {fb}")
        print(f"({changed} registers differ)")
        return
    grid(rows, f"# {args[0]}: {len(rows)} registers")

if __name__ == "__main__":
    main()
