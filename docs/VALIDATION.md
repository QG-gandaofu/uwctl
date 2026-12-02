# Validation on the target machine

Everything below was measured, read-only, on the machine `uwctl` was built
for. Nothing on this page comes from writing to the EC.

| | |
|---|---|
| Date | 2026-11-30 |
| Laptop | MECHREVO Z3 Air Series, board `GM5TGEO`, i7-11800H, RTX 3050 Laptop 4 GB |
| Firmware | BIOS `N.1.04MRO06` (2021-07-19), EC `0x46`.`0x00` (70.0) |
| Windows | Windows 11 Pro 26H2, build 26300.9974 |
| Tool | `uwctl` 0.1.0, read-only build; transport `root\WMI\AcpiTest_MULong.GetSetULong` |
| OEM software at the time | 机械革命电竞控制台 4.17.47.13 with its service running |
| Raw data | `docs/validation/*.txt` (every file starts with a line giving time and command) |

## Verdict

**Continue.** The EC is the documented Uniwill one, reached through the
documented path, and every register `uwctl` depends on for modes, power
limits, fan curves and fans either matches an independent source or has been
observed directly in a controlled experiment. The first writes (section 7)
behaved exactly as predicted and were fully reversible. One documented fact
does not hold on this board (`0x44F` is not the GPU temperature) and is
worked around. Section 9 closes the largest gap: in a boot in which the OEM
console never ran the EC drops power limits until `0x741` bit 0 is set, and
with that bit `uwctl mode` works exactly as with the OEM console (fan tables
byte for byte, everything still in place 210 s later). The remaining open
items are listed in section 10; none of them has shown the approach to be
wrong.

## 1. The access path works

| Check | Result |
|---|---|
| Class present | yes, 10 instances `ACPI\PNP0C14\1_0` … `1_9`; all return the same value for `0x740` |
| Encoding | reads return plausible, mutually consistent values with `Data = (1 << 40) \| addr` |
| Rights | without elevation every call fails with `0x80041003` (access denied), as documented |
| Speed | 128 ms per read (13 reads in 1661 ms) |
| Address range | `0x1800..0x180F` reads fine, so the 16-bit address field is honoured |

Two of my own bugs were found and fixed on the way: passing a map instead of
a struct as the method parameter (the `wmi` crate only serializes structs),
and a comparison helper that compared a file with itself.

## 2. Identity

| Register | Value | Meaning | Independent confirmation |
|---|---|---|---|
| `0x740` | `0x10` | project **GK7NXXR** | MechControl-RE tested `0x10` on a Tongfang GM5TG0O, the sibling board |
| `0x456` | `0xC8` | system ID | same value as MechControl-RE's GM5TG0O record |
| `0x78E` | `0x6C` | RamFan 1.5 present, light bar bit set | same value as MechControl-RE's GM5TG0O record |
| `0x49F` | `0x00` | Turbo-mode bit **clear** | see section 4 |
| `0x74C` | `0x36` | BIOS project ID | none |
| `0x7D3` / `0x7D2` / `0x73C` | `0x90` / `0x00` / `0x01` | module / GPU module / keyboard IDs | none |
| `0x741` | `0x83` | control application present (OEM service running) | consistent with the service state |

## 3. Sensors and battery

| Quantity | EC | Independent source | Result |
|---|---|---|---|
| Battery charge | `0x4AB` = 100 % | Windows: 100 % | match |
| Last full charge | `0x404/5` = 2600 mAh | Windows `BatteryFullChargedCapacity` = 29640 mWh; 2600 mAh × 11.4 V = 29640 mWh | match |
| Design capacity | `0x402/3` = 4100 mAh | 4100 mAh × 11.4 V = 46.74 Wh, the battery's rating | match |
| AC present | `0x490` bit 0 set | Windows: power online | match |
| Battery temperature | `0x4A2/3` = 0x0BA4 = 24.9 °C | none | plausible |
| CPU temperature limit | `0x463` = 5 → 100 °C | OEM profile file: `TccOffset: 5` | match |
| CPU temperature | `0x43E` = 59…69 °C idle, 94 °C under a combined CPU/GPU load | ACPI thermal zone reads a constant 80.1 °C (not usable) | plausible, tracks load |
| CPU fan speed | `0x464/5` = 2126…5843 rpm | none | plausible, tracks the duty read-back and the OEM fan key |
| GPU fan speed | `0x46C/D` = 2124…5811 rpm | none | plausible |
| GPU temperature | `0x44F` = 32 °C in every sample | `nvidia-smi`: 51…67 °C | **no match** |

Battery health comes out of this too: 2600 / 4100 mAh, about 63 % of design.

### The GPU temperature: no usable EC register

`0x44F`, which both MechControl-RE and the register notes name as the GPU
temperature, is constant at 32 on this board. To settle the remaining
candidate, `nvidia-smi` and seven EC registers were sampled every three
seconds while a local Ollama run loaded the GPU and while it cooled down
(`gputemp.log`, about two minutes):

| | `nvidia-smi` | `0x44F` | `0x44C` | `0x449` |
|---|---|---|---|---|
| idle | 52 °C, 7 W | 32 | 44, 46, 56 | 22, 24, 33 |
| GPU at 39–46 % utilisation, 27–53 W | 59…67 °C | 32 | **94…144**, jumping by 20 between samples | 43…74 |
| cooling down | 62 → 57 °C | 32 | 74 → 39, 52, 59, 55 | 19…34 |

`0x44F` is ruled out. `0x44C` rises with GPU activity but swings between 118
and 144 while the GPU sits at 59…67 °C, so it is not a temperature reading
`uwctl` could report; what it measures is unknown. **Decision:** `uwctl` takes
the GPU temperature from the NVIDIA driver (NVML, the interface behind
`nvidia-smi`), which exists on Windows and Linux alike, and does not report an
EC value for it.

## 4. What each OEM mode writes

The OEM console was switched by hand while `uwctl` recorded the control block
(`0x700..0x7FF`) and the fan tables (`0xF00..0xF7F`); stamp
`20261130-153007`.

| Register | Gaming | Office |
|---|---|---|
| `0x751` FAN_MODE | `0x00` | `0xA0` |
| `0x783` / `0x784` / `0x785` PL1 / PL2 / PL4 | 80 / 80 / 165 W | 35 / 35 / 110 W |
| `0x7C5` | `0x80` | `0x00` |
| `0x7C6` | `0x04` | `0x07` |
| CPU fan curve | OEM table `M1T1`: on 53/57/61/65/69/73/77/81/85 °C, duty 30/30/35/45/48/50/55/70/85 % | OEM table `M2T1`: on 53/57/59/61/63/65/67/69 °C, duty 30/30/35/45/48/50/55 % |
| GPU fan curve | OEM table `M1T1` | OEM table `M2T1` |

- The power limits equal the OEM service's own profile files
  (`Mode1_Profile1`: 80/80/165; `Mode2_Profile*`: 35/35/110) and the EC's
  factory defaults for Office (`0x734..0x737` = 35/35/110).
- Switching back to Gaming reproduced the first snapshot on every
  mode-related register, so the change is clean and reversible.
- Registers that also differ between two snapshots of the *same* mode
  (`0x70A`, `0x70F`, `0x71A`, `0x75B`, `0x75C`) are time-varying, not
  mode-related.
- **Turbo:** `0x49F` bit 1 is clear and the Turbo step of the experiment
  changed nothing (the third snapshot equals the Office one). The values at
  `0x7A7..0x7AA` are the battery-saver defaults, not Turbo ones. Confirmed
  by the user: the OEM console has had no Turbo option since the board was
  replaced. `uwctl` therefore offers Gaming and Office only.

## 5. The OEM fan key

The laptop has an OEM key next to the power button that runs both fans at
full speed. It was pressed twice while `uwctl` recorded the control block,
the fan tables and the EC's WMI events; stamp `20261130-154336`.

| | before | key pressed | key pressed again |
|---|---|---|---|
| `0x751` FAN_MODE | `0x00` | **`0x40`** (bit 6) | `0x00` |
| `0x768` | `0x00` | **`0x04`** (bit 2) | `0x00` |
| `0x75B` / `0x75C` duty read-back | `0x59` / `0x3C` | `0xC8` / `0xC8` (100 %) | `0x3C` / `0x3C` |
| CPU fan | 3093 rpm | 5843 rpm | 2126 rpm |
| GPU fan | 2132 rpm | 5811 rpm | 2124 rpm |
| CPU temperature | 69 °C | 52…57 °C | 54 °C |

- Nothing else changed: fan tables, power limits, `0x7C5`, `0x7C6` and the
  fixed-duty registers `0x759` / `0x75A` (which stay at 0) are identical in
  all three snapshots. The key is a plain Fan Boost toggle.
- WMI events `AcpiTest_EventULong`: each key press emitted `0xA7` followed by
  `0x43`, for switching on as well as off. `0xA7` is the documented Fan Boost
  event; the documented "off" code `0xAA` was never seen, and `0x43` is not in
  any source.

So `uwctl boost on|off` has to set or clear bit 6 of `0x751` and nothing
else, and can confirm the result through bit 2 of `0x768`.

## 7. First writes (phase 1)

Stamp `20261130-162956`, elevated, `uwctl` built with `--features uwctl/writes`.
The user approved the writes beforehand. Every step was logged; the files are
`fw-20261130-162956-*`.

| Step | Result |
|---|---|
| Dry runs without `--yes` | plans printed, nothing written |
| `boost on --yes` while the OEM console was running | refused, exit code 1, `0x751` unchanged |
| OEM console stopped (service `GCUBridge` stopped, `GCUService.exe` ended) | see below |
| `uwctl boost on --yes` | `0x751` `0x00 -> 0x40`, read back OK; `0x768` bit 2 set; duty 100 %, CPU fan 3769 → 5827 rpm, GPU fan 5796 rpm |
| `uwctl boost off --yes` | `0x751` `0x40 -> 0x00`, read back OK; bit clear; duty 30 % |
| `uwctl mode office --yes` | `0x783/0x784/0x785` `0x50/0x50/0xA5 -> 0x23/0x23/0x6E`, `0x7C5` `0x80 -> 0x00`, `0x7C6` `0x00 -> 0x07`, `0x751` `0x00 -> 0xA0`; all read back OK; the snapshot differs from the previous one in exactly these six registers (plus the time-varying ones) |
| `uwctl mode gaming --yes` | the same six registers back to `0x50/0x50/0xA5`, `0x80`, `0x04`, `0x00`; all read back OK |
| OEM console restarted | service and worker running again |
| Initial vs final snapshot | identical on every mode-related register |

Fan-curve tables were not touched and did not change.

So with the OEM console out of the way the EC accepted every write at once:
no activation handshake was needed, the effects equal those of the OEM fan
key and the OEM mode switch, and everything is reversible.

Two things the EC did on its own when the OEM service stopped:

- `0x7C6` went `0x04 -> 0x00`: the fan table in RAM was deactivated, the EC
  fell back to its built-in curve. `uwctl mode gaming` sets bit 2 again.
- `0x7A6` went `0x20 -> 0x00`: bits 4..5 are the battery protection mode,
  which the OEM service sets while it runs (and set again after the restart).
  `uwctl` does not write it yet; see the open items.

A transcript-only artefact: `°` is printed twice when PowerShell captures
`uwctl`'s UTF-8 output; the files `uwctl` writes itself are correct.

## 8. Fan-curve table write (verified)

`uwctl mode` also loads the OEM's fan-curve table for the mode, the way the
OEM console does. The two tables are the bytes read from the EC in the OEM
console's Gaming and Office modes (section 4), stored verbatim in
`crates/uwec/src/tables.rs` and regenerated with
`scripts/tables_from_snapshot.py`.

Sequence of a mode switch, each step a read-modify-write that is read back
(step 0 added with section 9):

0. `0x741` bit 0 set when it is clear (the EC's activation);
1. power limits, from PL4 `0x785` down to PL1 `0x783`, then `0x7C5` bit 7;
2. `0x7C6` bit 2 cleared, which unhooks the table in RAM (the EC runs on its
   built-in curve from here on);
3. the 96 table bytes `0xF00..0xF5F`, only those that differ;
4. `0x7C6` set to the mode's value (bit 2 set again: table hooked back);
5. the mode byte `0x751`.

If any table byte does not read back, the plan stops there and the table
stays unhooked. This is the sequence both MIT-licensed and GPL sources
describe for the OEM service; steps 2 and 4 match what the EC did by itself
when the OEM service stopped in section 7 (`0x7C6` `0x04 -> 0x00`).

Measured on 2026-12-01, stamp `20261201-085947`, files `tw-20261201-085947-*`,
with the OEM console stopped:

| Step | Result |
|---|---|
| dry run | plan printed, nothing written |
| `uwctl mode office --yes` | limits, `0x7C5`, `0x7C6` `0x04 -> 0x00`, 44 table bytes, `0x7C6` `0x00 -> 0x07`, `0x751` `0x00 -> 0xA0`; every write read back OK; 52 table bytes were already equal; 33 s |
| table in the EC afterwards | **0 of 96 bytes differ** from the OEM console's office table |
| `uwctl mode gaming --yes` | the same in reverse (`0x7C6` `0x07 -> 0x03`, then `-> 0x04`); every write read back OK; 33 s |
| table in the EC afterwards | **0 of 96 bytes differ** from the OEM console's gaming table |
| OEM console restarted | running; every mode-related register equal to the one in the snapshot taken before the test |

Right after the OEM console's restart `0x7C6` read `0x00` for a moment and
was `0x04` again a second later: the console re-hooks the table when it
applies its profile.

Over WMI a switch takes about half a minute, since all 96 table bytes are
read and 44 of them are written and read back.

## 9. The EC after a reboot without the OEM console (verified)

The question behind every earlier section: all of them were measured in a
boot in which the OEM service had run, so `0x741` bit 0 was already set. To
see what the EC does on its own, `GCUBridge` was set to Manual and stopped at
09:13:40 on 2026-12-01 and the machine was restarted. (The first "restart"
did not happen: an application blocked it, the laptop went into Modern
Standby instead and the user took the dark screen for a reboot.
`after-reboot.ps1` and `activation.ps1` therefore refuse to run unless
`LastBootUpTime` is later than the moment the service was stopped.) The real
boot was at 09:31:19. In it the OEM service never started: the service
control manager logged nothing about `GCUBridge`, `GCUService.exe` never ran,
and the console's tray (`SystrayComponent.exe`, started 09:32:17) did not
pull the service up during the 24 minutes the two tests below took.

**The EC as it woke up** (`ar-20261201-093631-0-boot-*`):

| Register | OEM service running (earlier snapshots) | Fresh boot without it |
|---|---|---|
| `0x741` | `0x83` | `0x02`, activation bit clear |
| `0x783`/`0x784`/`0x785` | 80/80/165 | 0/0/0 |
| `0x7C5` | `0x80` | `0x00` |
| `0x7C6` | `0x04` | `0x00` |
| fan table `0xF00..0xF5F` | the OEM gaming table | all zero |
| `0x751` | `0x00` | `0x00` |

The fans ran on the EC's built-in curve the whole time (30–50 % duty at
55–75 °C). The CPU load was 0–2 % during those temperatures (performance
counters), so they are the machine's usual idle band, the same as in the
logs taken with the OEM console: nothing runs away without the console. Of
the 256 control registers `0x700..0x7FF`, nothing else differed from the
snapshot taken while the OEM service ran, except `0x769..0x76B` (keyboard
logo colour, `1/1/1` under the console) and the registers that vary with
time (`0x70A`, `0x70F`, `0x71x`, `0x75B`, `0x75C`).

**Writes with the activation bit clear** (`after-reboot.log`, stamp
`20261201-093631`):

| Step | Result |
|---|---|
| `uwctl boost on --yes`, `off` | `0x751` `0x00 -> 0x40 -> 0x00`, read back, fans 5765 rpm: **kept** |
| `uwctl mode office --yes` | stopped at PL2 as designed: wrote `0x23`, read back `0x00` |
| `uwctl mode gaming --yes` | every write read back OK, 96 table bytes written; 6 s later PL1/PL2/PL4 were `0` again and the check reported it. `0x7C5 = 0x80`, `0x7C6 = 0x04` and the table **stayed** (0 of 96 bytes differ from the OEM table 4 minutes later) |

So without `0x741` bit 0 the EC returns the power limits to 0 within
seconds, once already at read-back; everything else `uwctl` writes is kept.

**With the bit set** (`activation.log`, stamp `20261201-094636`, files
`act-20261201-094636-*`):

| Step | Result |
|---|---|
| `uwctl activate --yes` | `0x741` `0x82 -> 0x83`, read back OK. 15 s later no other control register had changed (apart from the time-varying `0x70A`); fans and temperatures unchanged |
| `uwctl mode office --yes` | PL4, PL2, PL1 written in that order, all read back; check passed; 33 s |
| table in the EC afterwards | **0 of 96 bytes differ** from the OEM console's office table |
| `uwctl mode gaming --yes` | the same in reverse; check passed; 33 s |
| table in the EC afterwards | **0 of 96 bytes differ** from the OEM console's gaming table |
| +30 s, +90 s, +210 s | every check: PL1/PL2/PL4 `0x50/0x50/0xA5`, `0x741 = 0x83`, `0x7C5 = 0x80`, `0x7C6 = 0x04`, mode `0x00`; OEM service still not started |

`0x741` bit 7 is the EC's own and follows `0x7C5` bit 7 (`0x02 -> 0x82` when
`0x7C5` went to `0x80` in the first test); `uwctl` never touches it.

Consequences in `uwctl`: `mode` sets bit 0 first when it is clear
(`activate` does it alone), and the power limits are written from PL4 down
to PL1. A boot without the OEM console needs one `uwctl mode <mode> --yes`
per logon to put power limits and fan table in place; the EC brings none of
its own.

## 10. Open items

1. Resolved on 2026-12-01: the logon task `uwctl-mode` starts the tray
   panel (`uwctl-tray`, section 11) with administrator rights; the panel
   applies the mode when it starts. Which mode is the task's `--mode`
   argument (gaming).
2. **Does the activation bit survive Modern Standby?** Not measured. If it
   is lost, `mode` sets it again and `boost` never needed it.
3. **Battery protection mode** (`0x7A6` bits 4..5): the OEM console sets
   `0x20`; whether `uwctl` should do the same is a feature decision.
4. **GPU temperature and power from NVML**: done since (2026-12-01):
   `uwctl gpu` reads temperature, power and load through the NVIDIA
   driver's management library, without elevation; readings agreed with
   `nvidia-smi` taken at the same time (49 °C / 7.2 W / 0 % against
   49 °C / 7.15 W / 0 %).
5. What `0x44C` measures (section 3). Not needed for `uwctl`.

Resolved: Turbo mode does not exist on this machine. The user confirmed
that the OEM console lost the Turbo option when the board was replaced,
`0x49F` bit 1 is clear, and the values the sources call "Turbo defaults"
(`0x7A7..0x7AA`) are the battery-saver defaults in the OEM service's own
register names. Resolved as well: the fan-curve table write (section 8) and
the EC's behaviour without the OEM console (section 9).

## 11. The tray panel (verified)

`uwctl-tray` (`crates/uwctl-tray`) is a GPUI window (`gpui` 0.2.2) with a
`tray-icon` 0.27 icon. The logon task `uwctl-mode` starts it with
administrator rights 30 s after logon; it applies `--mode` (gaming) when it
starts. The mode switches it makes go through the same
`Controller::switch_mode` the command-line tool uses. Verified on
2026-12-01:

| Test | Result |
|---|---|
| started without elevation | panel renders; the EC's refusal in one line ("the EC only answers administrators") |
| elevated, `--show --demo --quit-after` (`logs/tray-elevated.log`) | gaming at start, then office, then gaming: all three "applied"; the read-out after each shows the mode and limits; exit waits for the EC thread |
| installed by `scripts\launch-install.ps1` | task action `dist\uwctl-tray.exe --mode gaming --log logs\tray.log`, no time limit; started through the task; the icon is set to always show |
| real input, `scripts\launch-tray-click-test.ps1` (`logs/tray-click-test.log`, elevated, SendInput) | all five steps: tray click opens the panel above the icon with the keyboard focus; Office applied (read-out office, 35/35/110 W); Gaming applied (read-out gaming, 80/80/165 W); another window activated: panel hidden; tray click: shown, then Esc: hidden |

The click test found one defect in the panel and two in the test itself:

- A click right after a finished write was compared with the read-out
  taken *before* the write, so "Gaming" one second after "office mode
  applied" was taken for "already gaming" and no request was sent. Since
  then the panel treats the mode and Fan Boost as unknown from the moment a
  write finishes until the next read-out arrives (`Panel::stale`), and such
  a click is sent.
- The test's mouse clicks first landed in the wrong place: PowerShell is
  not dpi-aware and its coordinates are scaled, while UI Automation reports
  physical pixels. The script now makes its thread per-monitor dpi-aware
  and moves the cursor with absolute `SendInput` coordinates.
- The test's Escape key was sent with scan code 0 and arrived as CapsLock
  (the user swaps Esc and CapsLock with PowerToys Keyboard Manager; the
  test was rerun with the swap off). Nothing was wrong with the panel's Esc
  handling: a `WM_KEYDOWN` posted to the window closed it before any
  change. With it the panel now also takes the Win32 keyboard focus when it
  opens (`SetActiveWindow`, `SetFocus`), and it gets no input-method
  context (`ImmAssociateContext(hwnd, null)`), so that an IME cannot take
  Esc for cancelling a composition.

## 12. The panel in 0.2.0: feedback, themes, announcements, installer

Checked without elevation against a fake EC (`uwctl-tray --fake --show
--demo`, which makes the same events the EC thread makes; screenshots in
`logs\`, not in the repository) and with the installer on the machine.

| What | How it was seen |
|---|---|
| a click is answered at once | one screenshot half a second into the switch: the target button outlined in the accent colour, the old one dim, a progress line; four seconds later the target filled and "office mode applied" |
| the panel shows the new mode as soon as the EC confirmed it | `Panel::assume`: a finished, checked write sets the mode and limits from what it asked for, not from the read-out taken before it; after a failed write nothing is claimed until the next read-out |
| dark and light themes | one screenshot each; the accent line on top and the buttons take blue (Office), orange (Gaming), red (Fan boost) in both |
| a lock-key announcement | Caps Lock switched: a pill at the bottom centre with "Caps Lock On" in red, gone 1.6 s later (the log shows the window shown and hidden) |
| the installer | `scripts\launch-setup-cycle.ps1`: install, then uninstall started from the install directory (the path Apps & features takes), then install again; files, logon task, the Apps & features entry, the running panel, the icon set to always show, the temporary copy removing itself |

Two things that were wrong on the way and are worth remembering:

- An announcement window laid out with "fill the window" showed nothing
  but its background: before a window has been shown once, the size it
  reports is not to be trusted, and centred content ended up outside it.
  Its root is sized explicitly now.
- `Start-Process -Wait` in a test script waits for the children of the
  process too, and the installer's child is the panel, which is meant to
  keep running: wait for the process alone.
- Windows records a tray program under Program Files in
  `NotifyIconSettings` with the folder's GUID in place of the path
  (`{6D809377-6AF0-444B-8957-A3773F02200E}\uwctl\uwctl-tray.exe`), so the
  installer finds its entry by the last two path components, not by the
  full path (checked by resetting `IsPromoted` to 0 before a run).

A bug check the day of the install, `0x19C WIN32K_POWER_WATCHDOG_TIMEOUT`,
was read from the dump with the debugger that ships with WinDbg
(`scripts\analyze-dumps.sh`): the bucket is
`0x19C_DRVSETMONITORPOWERSTATE_HANG_dxgkrnl!DxgkPowerOnOffMonitor`, the
stack goes from the power callout through `dxgkrnl` into `nvlddmkm.sys`,
the NVIDIA display driver, which did not answer a monitor power request.
No uwctl module or thread is in it, and no uwctl process was running at
the time (the panel had been stopped six minutes before the machine went
to standby, an hour before the bug check). The same machine has display
watchdog live dumps from 2026-10-22 and 2026-11-03, long before uwctl
existed.

## 13. How fast the EC can be, and what the fan curves do

**One register access costs 125–130 ms and accesses do not overlap.**
`crates/uwctl/examples/wmi_parallel.rs` read the 96-byte fan table with 1,
2, 4 and 8 WMI connections at once: 12.5 s and 12.5 s sequential, 12.1 s
with 2, 4 and 8 connections (`logs\wmi-parallel.txt`). The time is the
firmware's; only the number of accesses can be cut.

A mode switch as first written made about 160 accesses (about 30 s): the
six profile registers read for the plan, the 96 table bytes each read
before anything was written, the 44 differing bytes written and read back,
the re-check. Since 0.2.1 the controller remembers the table it last read
or wrote in full and checked: a later switch reads four sentinel bytes
(`0xF03`, `0xF08`, `0xF28`, `0xF5D`: the two tables differ there, and so
does a table the EC was reset to), writes only the bytes that differ —
each still read back — and leaves the table alone when it already is the
mode's. The command-line tool, a one-shot process, keeps the full read.

Counted on the plan (Office ↔ Gaming, the 44 differing bytes):

| Switch | Accesses | At 128 ms |
|---|---|---|
| 0.2.0, every switch | 212 (316 after a boot) | 27 s (40 s) |
| 0.2.1, first in a process, the table has to change | 212 | 27 s |
| 0.2.1, first in a process, the table already is the mode's | 110 | 14 s |
| 0.2.1, a later switch in the tray | 120 | 15 s |

The 120: 1 for the activation bit, 4 sentinels, 7 registers read, written
and read back (21), 88 for the 44 table bytes, 6 for the check after the
600 ms settle.

**Timed on the machine** (`scripts\launch-install-and-time.ps1`,
2026-12-01 16:06; `logs\tray-timing.log` has every line to the second):

| What | 0.2.0 | 0.2.1 |
|---|---|---|
| At start, the mode applied already (gaming → gaming) | 17 s | 18 s |
| At start, from the other mode (office → gaming) | 31 s | 31 s |
| At start, after a boot without the OEM console (empty table) | 43 s | not timed (the same 316 accesses) |
| A later switch in the tray | 30 s | **17–18 s** |

Measured from "starting" or from the end of the read-out that follows
the previous write to "write finished"; the demo instance's first switch
was queued behind its start-up apply (requested at 16:06:53, begun at
16:07:22, applied at 16:07:39; the next one 16:07:42 → 16:07:59). The
per-access time on the machine comes out at 135–140 ms here, a little
above the 128 ms of the sequential read. What remains is the 88 accesses
of the table: writing its bytes without reading each back would take a
switch to about 10 s, at the price of the check that caught the EC
dropping values before; not done.

**The OEM fan tables** (`crates/uwec/src/tables.rs`), as curves:

| CPU temperature | below 53 °C | 53 | 57 | 61 | 65 | 69 | 73 | 77 | 81 | 85 °C and above |
|---|---|---|---|---|---|---|---|---|---|---|
| Gaming duty | 0 % | 30 | 30 | 35 | 45 | 48 | 50 | 55 | 70 | 85 % |
| Office duty | 0 % | 30 | 30 | 35 | 45 | 48 | 50 | 55 | 55 | 55 % |

Office reaches its levels at 53, 57, 59, 61, 63, 65, 67 and 69 °C. The
GPU table follows the same shape (Gaming: 0 % below 53 °C, 30 % at 53,
45 % at 58, 55 % at 65, 70 % at 68, 85 % at 70 °C; Office 15 points lower
and capped at 55 %). Each level is left 4–5 °C below where it was entered,
so the fans do not hunt. The top of the Gaming curve is 85 %; only Fan
Boost reaches 100 %.

**What that cools** (`scripts\launch-fan-load-test.ps1`, every thread of
the i7-11800H at 100 % for 150 s, a reading every 5 s; the table gives the
steady state, the last minute):

| Mode | CPU | CPU fan | GPU (idle) |
|---|---|---|---|
| Gaming, 80 W, the curve | **95 °C** from the 8th second on | 5170 rpm, 85 % (reached at 13 s) | 57 → 66 °C |
| Gaming, 80 W, Fan Boost | **95 °C** | 5830 rpm, 100 % | 54 → 57 °C |
| Office, 35 W, the curve | **75–77 °C** | 3670 rpm, 55 % | 56 → 59 °C |

With the fans at 100 % the CPU is at 95 °C exactly as with 85 %: at 80 W
the temperature is the processor's own throttle point (it holds it by
reducing its frequency), not something the curve decides. A curve that
went to 100 % would add noise and no cooling at full load; it could only
lower temperatures at loads between the two, where the processor is not
at its throttle point. After the load the CPU was at 81 °C after 12 s,
71 °C after 24 s and 68 °C after 48 s (Gaming) or 63–65 °C after 36–60 s
(Office). The transcripts are in `logs\fan-load-test.log`.

## 14. The Linux path (found from Windows; not yet run against the EC)

**The firmware has the fast path.** PnP lists `ACPI\INOU0000\0`, and the
DSDT read from `HKLM\HARDWARE\ACPI` (345,645 bytes;
`GetSystemFirmwareTable` does not list the DSDT on this build) holds the
device and its methods: `INOU0000` at 0x50187, `ECRR` at 0x50459, `ECRW`
three times (2026-12-02). The mainline driver,
`drivers/platform/x86/uniwill/uniwill-acpi.c`, read the same day, reads
with `acpi_evaluate_integer(handle, "ECRR", [reg])` — more than `U8_MAX`
is an error — writes with `acpi_evaluate_object(handle, "ECRW", [reg,
value])`, and keeps 6 ms after each access (`UNIWILL_EC_DELAY_US`).

**The activation bit has a second witness.** The mainline driver names
`0x741` bit 0 `ENABLE_MANUAL_CTRL`: `uniwill_ec_init` sets it when the
driver probes, and it is cleared at shutdown and on remove. The bit found
by experiment in section 9 is the one the kernel driver sets too.

**The mainline driver does not know this model.** `uniwill_dmi_table` has
no MECHREVO and no GM5TGEO entry (there is a `force` module parameter), so
on this machine it neither loads nor interferes. It offers hwmon, LEDs,
battery charge limits and hotkeys, no performance modes and no fan tables,
and writes none of `0x751`, `0x783..0x785`, `0x7C5`, `0x7C6`.

**What was built for it:** `kernel/` — the module, the ioctl header, a
Makefile, `dkms.conf`, `install.sh` — and `crates/uwec-linux`; on Linux the
command line uses that transport (`PROTOCOL.md` section 2).

**What was checked here (2026-12-02):**

- The ioctl numbers and the register struct, printed by a C program that
  includes `kernel/uwec_ioctl.h` (gcc in WSL): `0x80045500`, `0xC0085501`,
  `0x40085502`; size 8; offsets 0 and 4 — the values `uwec-linux` asserts
  in its own tests.
- The test programs cross-built from Windows for
  `x86_64-unknown-linux-musl` (rust-lld, `-C link-self-contained=yes`) and
  run in WSL (kernel 6.18.33): `uwec` 59, `uwctl` 11 + 3, `uwec-linux` 8 —
  all passed, among them the ioctl calls against `/dev/null` and the
  "module not loaded" message.
- The Linux `uwctl` built the same way: `--help` has no `instances`
  command and carries the Linux build note; `id` and `raw read` end in
  "no /dev/uwec: the uwec module is not loaded" with the hint that follows.
- `cargo check --target x86_64-unknown-linux-gnu` for the whole workspace,
  all targets, with and without the write features: clean.

**Not checked here:** the module has never been compiled — this machine
has no kernel headers (the WSL distros' `/lib/modules/<release>/build` is
a dangling link) — and nothing has talked to the EC from Linux. The first
compile is `kernel/install.sh` on Arch; the first run is the sequence in
the README. At 6 ms an access a mode switch should take about 1.5 s (212
accesses) instead of 27 s.
