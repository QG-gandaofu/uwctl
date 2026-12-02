# EC protocol and register map

This document records what `uwctl` relies on to talk to the Embedded
Controller (EC), where each fact comes from, and whether it has been checked on
the machine `uwctl` was built for. Measured values live in `VALIDATION.md`.

Status column used below:

| Status | Meaning |
|---|---|
| verified | read on this machine (MECHREVO Z3 Air, GM5TGEO) and consistent with an independent source |
| observed | read on this machine, no independent confirmation yet |
| reference | stated by the sources, not checked here |
| disputed | sources disagree |

## 1. Access path on Windows: ACPI-WMI

The built-in driver `wmiacpi.sys` exposes the EC through WMI. No vendor
driver or file is needed.

| Item | Value |
|---|---|
| Namespace | `root\WMI` |
| Class | `AcpiTest_MULong`, GUID `{ABBC0F6F-8EA1-11D1-00A0-C90629100000}` |
| Method | `GetSetULong(uint64 Data) -> uint32 Return` (WMI method id 4) |
| Instances on this machine | 10, `ACPI\PNP0C14\1_0` … `1_9`; all return the same values (verified) |
| Rights | administrator; anything else gets `WBEM_E_ACCESS_DENIED` `0x80041003` (verified) |
| Latency | about 128 ms per call (verified); the wait is inside the firmware |

`Data`, from the least significant byte:

| bits | field | read | write |
|---|---|---|---|
| 0..16 | EC address | address | address |
| 16..32 | data | `0x0000` | value |
| 32..48 | operation | `0x0100` | `0x0000` |
| 48..64 | reserved | `0` | `0` |

So a read sends `Data = (1 << 40) | addr` and takes the low 8 bits of
`Return`; a write sends `Data = (value << 16) | addr`. `Return == 0xFEFEFEFE`
means the firmware could not reach the EC.

Not reachable through WMI: the firmware methods `SMRW` (limit table) and
`PWUP`. They need the OEM driver `UWACPIDriver.sys` (`\\.\ACPIDriver`), which
`uwctl` does not use.

Sources: Linux `Documentation/wmi/devices/uniwill-laptop.rst`;
open-uniwill-cc `uwccd/win/wmiec.py` and `docs/EC/WMI-vs-Driver.md`.

## 2. Access path on Linux

`kernel/uwec.c` (GPL-2.0-or-later, a kernel module) shows one register at a
time as `/dev/uwec` with three ioctls (`kernel/uwec_ioctl.h`);
`crates/uwec-linux` speaks them and `uwctl` uses it on Linux. The module
reaches a register by one of two firmware ways and binds to neither device,
so it can be loaded next to the mainline `uniwill-laptop` driver:

- **The ACPI methods of device `INOU0000`**, used when they exist: `ECRR`
  takes the address and returns the byte, `ECRW` takes the address and the
  value. The mainline driver makes the same calls and keeps 6 ms after each
  (`UNIWILL_EC_DELAY_US`, the pause the OEM software keeps); the module
  does the same. This machine's DSDT carries the device and both methods
  (read from Windows on 2026-12-02, `VALIDATION.md` section 14).
- **The WMI method**, the fallback and the only one Windows has:
  `wmi_evaluate_method("ABBC0F6F-8EA1-11D1-00A0-C90629100000", 0, 4, ...)
  with the same 64-bit `Data` as in section 1, about 125 ms an access.

The node belongs to root. The module is only a pipe — it refuses addresses
above `0xFFF` and values above `0xFF` and nothing else — so the allow-list
that decides what may be written is the same `uwec::control` one as on
Windows. Nothing of this has talked to the EC yet: the first run is on the
owner's Arch installation (README, "Linux").

Sources: Linux `drivers/platform/x86/uniwill/uniwill-acpi.c` (a regmap over
`ECRR`/`ECRW`), tuxedo-drivers `src/uniwill_wmi.c`,
open-uniwill-cc `kernel/uwcc.c`; the kernel document above.

## 3. Register map

Addresses are 16-bit EC RAM offsets. The map is shared by the OEM service
(`GCUService`), open-uniwill-cc, MechControl-RE and tuxedo-drivers; no
per-generation variation has been reported.

### Identification

| Address | Name | Meaning | Status |
|---|---|---|---|
| `0x740` | PROJECT_ID | Uniwill project number; newer boards store it × 2 | verified: `0x10` = GK7NXXR |
| `0x74C` | BIOS_PROJECT_ID | project number written by the BIOS | observed: `0x36` |
| `0x456` | SYSTEM_ID | system ID (bit 7 on some boards) | observed: `0xC8` (same as MechControl-RE's GM5TG0O record) |
| `0x454` / `0x47D` | EC version | firmware version / sub-version | observed: `0x46`.`0x00` |
| `0x7D3` / `0x7D2` / `0x73C` | module / GPU module / keyboard IDs | | observed: `0x90` / `0x00` / `0x01` |
| `0x78E` | EC_CAPS | bit 4 RGB light bar, bit 6 RamFan 1.5, bit 7 LED vendor | verified: `0x6C` (RamFan 1.5 set) |
| `0x742` | EC_CAPS | bit 5 = Type-C charging priority | observed: `0x02` |
| `0x49F` | ADAPTER_CAPS | bit 1 = Turbo mode supported; bits 3..6 adapter power code | observed: `0x00` (bit 1 clear, see open questions) |
| `0x741` | AP_EXIST | bit 0 = EC activation, "a control application is present". **While it is clear the EC drops every power limit written to it**; Fan Boost, the fan table, `0x7C5` and `0x7C6` are kept without it. Bit 7 is set by the EC and follows `0x7C5` bit 7; bit 1 is the EC's own | verified: `0x83` while the OEM service runs, `0x02` after a boot without it; `uwctl` sets bit 0 and nothing else (`uwctl activate`, `VALIDATION.md` section 9). The mainline Linux driver calls this bit `ENABLE_MANUAL_CTRL`, sets it when it probes and clears it at shutdown |

Project numbers seen in the sources: `0x01` GI, `0x02` GJ, `0x03` GK,
`0x04` GICN, `0x05` GJCN, `0x06` GK5CN_X, `0x07` GK7CN_S,
`0x08` GK7CPCS_GK5CQ7Z, `0x09` PF, `0x0A` GK5CP_4X_5X_6X, `0x0B` IDP,
`0x0C` IDY_6Y, `0x0D` IDY_7Y, `0x0E` PF4MU_PF4MN_PF5MU, `0x0F` CML_Gaming,
`0x10` GK7NXXR, `0x11` GM5MU1Y, `0x12` PH4TRX1, `0x13` PH4TUX1,
`0x14` PH4TQx1, `0x15` PH6TRX1, `0x16` PH6TQxx, `0x17` PHxAxxx,
`0x18` PHxPxxx. MechControl-RE tested `0x10` on a Tongfang GM5TG0O.

### Modes and power

| Address | Name | Meaning | Status |
|---|---|---|---|
| `0x751` | FAN_MODE | `0x00` Gaming, `0xA0` Office (bits 7+5), `0x10` Turbo (bit 4); bit 6 = Fan Boost | verified: Gaming `0x00`, Office `0xA0` (OEM console switched by hand); Fan Boost bit 6 set and cleared by the OEM fan key |
| `0x768` bit 2 | Fan Boost active | | verified: `0x04` while the OEM fan key holds the fans at full speed |
| `0x7C5` | FAN_CTRL | bit 7 separate CPU/GPU curves, bit 4 **skip safety protection** | verified: `0x80` in Gaming, `0x00` in Office (bit 4 never set) |
| `0x7C6` | FAN_CTRL | bit 2 = fan table from RAM is active | verified: `0x04` in Gaming, `0x07` in Office |
| `0x783` / `0x784` / `0x785` | PL1 / PL2 / PL4 | applied CPU power limits, W (writable only while `0x741` bit 0 is set) | observed `80/80/165`, equal to the OEM profile in use; `0/0/0` after a boot without the OEM console |
| `0x786` | TCC_OFFSET | bit 7 enable, bits 0..6 = °C below TjMax (writable) | observed `0x00` |
| `0x463` | CPU temperature limit | `105 - (value & 0x7F)` °C | verified: `0x05` -> 100 °C, matches the OEM profile's `TccOffset: 5` |
| `0x730..0x733` | PL defaults, Gaming | PL1, PL2, PL4, DState | observed `45/45/110/1` |
| `0x734..0x737` | PL defaults, Office | | observed `35/35/110/1`, equal to the OEM Office profile |
| `0x7A7..0x7AA` | PL defaults, Turbo | | observed `35/60/110/1`, equal to the OEM third profile group |
| `0x7D8..0x7DA` | TCC defaults | Gaming / Office / Turbo | observed `05 05 05` |
| `0x726` | BALANCED_PROTECT | bit 3 power-on-with-AC, bits 4..5 protection, bit 6 thermal protection, bit 7 Custom mode | observed `0x00` |
| `0x727` | | bit 6 `CUME` (Custom mode enable on some boards), bit 7 `PL4D` | observed `0x00` |
| `0x743..0x746` | GPU feature control, cTGP, Dynamic Boost TPP, DB max TGP | writable | observed all `0x00` |
| `0x782` | DEFAULT_MODE | bit 4 = default Gaming | observed `0x9F` |

### Fans

| Address | Name | Meaning | Status |
|---|---|---|---|
| `0x464` / `0x465` | CPU fan speed | big-endian RPM | verified: plausible, changes with load |
| `0x46C` / `0x46D` | GPU fan speed | big-endian RPM (`0x46B` is a constant, not part of it) | verified: `0x46B = 0x50` constant; `0x46C/0x46D` plausible |
| `0x75B` / `0x75C` | CPU / GPU duty | percent × 2, read-only | observed |
| `0x759` / `0x75A` | fixed duty fan 1 / fan 2 | bit 7 on, bits 0..6 = %; **while set, the EC skips its curve, Fan Boost and all temperature protection for that fan** | reference. `uwctl` never writes these |
| `0x751` bit 6 | Fan Boost | both fans at maximum | reference |
| `0x768` bit 2 | Fan Boost active | | reference |
| `0x7C5` | FAN_CTRL | bit 7 separate CPU/GPU curves, bit 4 **skip safety protection** | observed `0x80` |
| `0x7C6` | FAN_CTRL | bit 2 = fan table from RAM is active | observed `0x04` |
| `0x787` | FAN_SWITCH_SPEED | bit 7 enable; units disputed (rpm/100 or 100 ms) | disputed. `uwctl` leaves it alone |
| `0x7A5` | FAN_SAFETY | bit 3 = fan safety protection triggered | observed `0x00` |
| `0x1804` / `0x1809` | old-style duty set-points | used by tuxedo-drivers on ECs without RamFan 1.5 | observed `0x4B` / `0x3C`; not used here |

### Fan curve tables (RamFan 1.5)

16 levels for the CPU and 16 for the GPU, three arrays each:

| Array | CPU | GPU | Contents |
|---|---|---|---|
| UpT | `0xF00..0xF0F` | `0xF30..0xF3F` | `[i]` = temperature at which level `i+1` starts, `0xFF` = none |
| DownT | `0xF10..0xF1F` | `0xF40..0xF4F` | `[i+1]` = temperature at which level `i` ends |
| Duty | `0xF20..0xF2F` | `0xF50..0xF5F` | `[i]` = duty of level `i` × 2, `0xFF` = none |

Verified on this machine: the tables in EC RAM are byte for byte the OEM
service's gaming curve (`M1T1`) and office curve (`M2T1`); both are stored in
`crates/uwec/src/tables.rs`. `0x7C6` bit 2 decides whether the EC uses the
table in RAM or its built-in curve: the bit went `0x04 -> 0x00` by itself
when the OEM service stopped. `uwctl mode` clears the bit, writes the table
and sets the bit again (`VALIDATION.md`, section 8). `0xF5D..0xF5F` double
as a handshake in some situations; `uwctl` only writes the duty bytes there,
as the OEM service does.

### Sensors and battery

| Address | Name | Meaning | Status |
|---|---|---|---|
| `0x43E` | CPU temperature | °C | observed: plausible |
| `0x44F` | "GPU temperature" in the sources | **not the dGPU temperature on this board**: constant 32 while `nvidia-smi` went from 52 to 67 °C (verified negative). `uwctl` reports the GPU temperature from NVML instead |
| `0x44C` | unidentified | rises with GPU activity (44…144) but far too noisy to be a temperature; not used |
| `0x490` bit 0 | AC present | mains adapter connected | verified |
| `0x402..0x403` | design capacity | mAh, low byte first | verified: 4100 mAh × 11.4 V = 46.74 Wh, the battery's rating |
| `0x404..0x405` | last full charge | mAh | verified: 2600 mAh × 11.4 V = 29640 mWh, equal to Windows' `BatteryFullChargedCapacity` |
| `0x436..0x437` | remaining capacity | mAh | observed: 2600 (battery full) |
| `0x438..0x439` | voltage | mV | observed: 12221 |
| `0x4A2..0x4A3` | battery temperature | 0.1 K | observed: 0x0BA4 = 24.9 °C |
| `0x4AB` | battery charge | % | verified: 100 |
| `0x7B9` / `0x7D0` | charge limits | upper (0 = 100 %) / lower; writable | observed `0x00` / `0x00`; not used by `uwctl` |
| `0x7A6` bits 4..5 | battery protection mode | writable | observed `0x00`; not used by `uwctl` |

### Not touched by uwctl

Keyboard and light-bar lighting (HID, not the EC), `0x78C`, `0x769..0x76B`,
`0x767`, Fn lock `0x74E`, `0x780`/`0x781` (power-limit bypass), `0x706..0x709`
(liquid-overclocking state), `0x7C7`/`0x7CC`, everything above `0x1800`.

## 4. Open questions

1. Resolved on this machine (`VALIDATION.md`, section 9). Of the start-up
   writes MechControl-RE performs (`0x708`, `0x709`, `0x741`, `0x748`,
   `0x726`, `0x727`, `0x7C5`, `0x7C6`, `0x7C7`, `0x706`) this board needs
   exactly one for the features `uwctl` implements: `0x741` bit 0. Earlier
   tests had passed without it only because the OEM service had set it
   earlier in the same boot. What the other writes are for (`0x727` bit 6
   gates MechControl-RE's power-limit bypass, for one) is of no concern to
   `uwctl`.
2. Units of `0x787`, whether the factory-table codes at `0xF5F` are
   `1/2/3` or `5/6/7`, and what `0x44C` measures.
3. The event code `0x43` that accompanies every Fan Boost event (`0xA7`), and
   why "boost off" emits `0xA7` rather than the documented `0xAA`.
4. What the OEM console's battery protection setting (`0x7A6` bits 4..5 =
   `0x20`) does on this board.

Resolved on this machine: there is no Turbo mode. The OEM console lost it
with the board replacement (confirmed by the user), `0x49F` bit 1 is clear,
and `0x7A7..0x7AA` holds the battery-saver defaults, not Turbo ones.

## 4a. The OEM service's own register names

`GCUService.exe` carries its register table as constants (`Define.ECSpec`,
read with ILSpy; the method bodies are encrypted, the constants are not).
They agree with the map above and add a few names:

| Register | OEM name | Note |
|---|---|---|
| `0x751` | `ADDR_MAFAN_CONTROL_BYTE` | `0x10` `Turbo_Mode`, `0x40` `FanBoost_Mode`, `0x80` `User_Fan_Mode`, `0xA0` `User_Fan_HiMode` (what the console writes for Office), `0x81..0x85` user fan levels |
| `0x767` | `ADDR_TRIGGER_BYTE` | bit 2 `FanBoost_Trigger`, bit 3 `SilentMode_Trigger` |
| `0x768` | `ADDR_STAUTS_BYTE` | bit 2 `FanBoost` |
| `0x765` / `0x766` | `ADDR_SUPPORT_BYTE1` / `BYTE2` | `0x765` bit 7 FanBoost, `0x766` bit 2 RGB keyboard, bit 1 USB charger |
| `0x748` | `ADDR_LIGHTBAR_CONTROL_BYTE` | `0x01` `ApExit`, `0x02` `PowerSaveMode`, `0x40` `Switch_Breath_MordenStandby` |
| `0x7A7..0x7AA` | `ADDR_BATTERYSAVER_PL*_DEFAULT` | battery saver, **not** Turbo |
| `0x74C` | `ADDR_OEMSERVICE_PROJECT_ID_BYTE` | `0x36` here |
| `0x46C` / `0x46B` | second fan RPM, BYTE1 / BYTE2 | the OEM pairs `0x46C` with `0x46B`; measurements agree with the other sources that `0x46D` is the varying low byte |
| `0x49F` | `ADDR_BIOS_INFO_3_BYTE` | |
| `0x79E..0x7A0` | `MYFANI_MIN_SPEED` / `_MIN_TEMP` / `_EXTRA_SPEED` | not used |

The table names no CPU or GPU temperature register.

## 5. Sources and what may be taken from them

| Source | Licence | Use |
|---|---|---|
| Linux: `Documentation/wmi/devices/uniwill-laptop.rst`, `drivers/platform/x86/uniwill/uniwill-acpi.c` | GPL-2.0+ | protocol facts (the `uniwill-laptop` driver's way to the EC is the model for the `uwec` module's calls; no code copied) |
| open-uniwill-cc: `uwccd/regs.py`, `uwccd/win/wmiec.py`, `uwccd/fan.py`, `docs/EC/*.md` | MIT | protocol facts, register descriptions, the project-number table |
| tuxedo-drivers: `src/uniwill_wmi.c`, `src/uniwill_keyboard.h`, `src/tuxedo_io/*` | GPL-2.0+ | behaviour reference only |
| MechControl-RE: `src/*.cpp`, `Profiles/MECHREVO/GK7NXXR.json` | none | behaviour reference only; nothing copied |

Copies of the files consulted are in `docs/refs/` for offline reading.

## 6. Safety rules for uwctl

- The default build is read-only. Writes exist only with the cargo feature
  `uwctl/writes`, and only in `uwec::control`.
- Writes go only to addresses on the explicit allow-list (`WRITABLE`, seven
  registers) and to the fan-curve table `0xF00..0xF5F`, each with a mask for
  the bits `uwctl` may change. The whole plan is checked against the list
  before the first write, each register is read, rewritten only if the
  masked bits differ, and read back; the first register that does not keep
  its value stops the plan.
- `Controller::new` refuses every board outside the measured GM5TG family.
- The `boost`, `activate` and `mode` commands print their plan and do
  nothing without `--yes`, and they refuse to write while the OEM console's
  service or worker is running (unless given `--coexist`). `activate`
  changes bit 0 of `0x741` only; `mode` does the same first when that bit
  is clear.
- Never write `0x759`/`0x75A`, `0x780`, `0x781`, or bit 4 of `0x7C5`.
- On Linux the same rules apply unchanged: `kernel/uwec.c` passes any
  address up to `0xFFF` through and checks nothing else, so the one place
  that decides what may be written stays `uwec::control`, and `/dev/uwec`
  stays root-only (misc device, mode 0600).
- EC registers reset when power is removed, so a full shutdown undoes most
  of what a run could have changed.
- First write test: `VALIDATION.md`, section 7.
