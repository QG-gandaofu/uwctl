"""Turn `uwctl raw dump --format pairs` snapshots of the fan-curve tables
(0xF00..0xF5F) into Rust constants and a human-readable decode.

usage: python -I tables_from_snapshot.py <gaming-pairs-file> <office-pairs-file>
"""
import sys

TABLE_START, TABLE_END = 0xF00, 0xF5F
CPU_UP, CPU_DOWN, CPU_DUTY = 0xF00, 0xF10, 0xF20
GPU_UP, GPU_DOWN, GPU_DUTY = 0xF30, 0xF40, 0xF50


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
    data = [rows.get(a) for a in range(TABLE_START, TABLE_END + 1)]
    missing = [i for i, v in enumerate(data) if v is None]
    if missing:
        sys.exit(f"{path}: {len(missing)} table registers were not read, e.g. 0x{TABLE_START + missing[0]:03X}")
    return data


def decode(data):
    def arr(base):
        return data[base - TABLE_START: base - TABLE_START + 16]

    rows = []
    for i in range(16):
        cu, gu = arr(CPU_UP)[i], arr(GPU_UP)[i]
        cd = arr(CPU_DOWN)[i + 1] if i < 15 else None
        gd = arr(GPU_DOWN)[i + 1] if i < 15 else None
        cduty, gduty = arr(CPU_DUTY)[i], arr(GPU_DUTY)[i]
        rows.append((cu, cd, cduty, gu, gd, gduty))
    return rows


def fmt_temp(t):
    return "--" if t in (None, 0xFF) else f"{t} °C"


def fmt_duty(d):
    return "marker 0" if d == 0 else "--" if d == 0xFF else f"{d / 2:.0f} %"


def rust_array(name, data):
    out = [f"pub const {name}: [u8; TABLE_BYTES] = ["]
    for base, label in ((CPU_UP, "CPU UpT"), (CPU_DOWN, "CPU DownT"), (CPU_DUTY, "CPU duty"),
                        (GPU_UP, "GPU UpT"), (GPU_DOWN, "GPU DownT"), (GPU_DUTY, "GPU duty")):
        chunk = data[base - TABLE_START: base - TABLE_START + 16]
        out.append(f"    // 0x{base:03X}  {label}")
        for i in range(0, 16, 8):
            out.append("    " + " ".join(f"0x{b:02X}," for b in chunk[i:i + 8]))
    out.append("];")
    return "\n".join(out)


def main():
    gaming, office = load(sys.argv[1]), load(sys.argv[2])
    print(rust_array("GAMING", gaming))
    print()
    print(rust_array("OFFICE", office))
    print()
    print(f"differing bytes: {sum(a != b for a, b in zip(gaming, office))} of {len(gaming)}")
    for label, data in (("GAMING", gaming), ("OFFICE", office)):
        print(f"\n{label}")
        print(" lvl  CPU: on    off   duty   |  GPU: on    off   duty")
        for i, (cu, cd, cduty, gu, gd, gduty) in enumerate(decode(data)):
            print(f" {i:>2}   {fmt_temp(cu):>6} {fmt_temp(cd):>6} {fmt_duty(cduty):>8}  |"
                  f"  {fmt_temp(gu):>6} {fmt_temp(gd):>6} {fmt_duty(gduty):>8}")


if __name__ == "__main__":
    main()
