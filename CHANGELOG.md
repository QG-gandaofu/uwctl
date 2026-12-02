# Changelog

All notable changes to uwctl.

## Unreleased

### Added
- Linux: `kernel/` holds `uwec`, a small kernel module (GPL-2.0-or-later)
  that reaches the EC through the firmware's ACPI methods (`ECRR` / `ECRW`
  of `INOU0000`, about 6 ms an access instead of the WMI method's 125 ms,
  which remains as the fallback) and shows it as `/dev/uwec`;
  `crates/uwec-linux` is the transport over it, and on Linux `uwctl` uses
  that transport with the same commands as on Windows (`instances` stays
  Windows-only). Not yet run on hardware: the module has not been compiled
  and the first run on Arch is pending.
- The mainline `uniwill-laptop` driver's use of the activation bit
  (`0x741` bit 0, there `ENABLE_MANUAL_CTRL`) is recorded in
  `docs/VALIDATION.md` §14 and `docs/PROTOCOL.md`.

## 0.2.1 — 2026-12-02

### Fixed
- Lock-key announcements acted like a key-press detector when Caps Lock is
  remapped (PowerToys Keyboard Manager and the like): the remapped key
  toggles its lock once on press and once on release, so every press showed
  On and then Off. A change is now announced only after it has held for
  350 ms.

### Changed
- Faster mode switches in the tray. The controller remembers the fan table
  it last checked, looks at four sentinel bytes before trusting it, and
  then writes only the 44 bytes that differ from the mode's table — each
  still read back. A later switch takes 17–18 s instead of 30 s; the first
  one after start is as before (18 s when the mode is already applied, 31 s
  from the other mode). `uwctl mode`, a one-shot process, is unchanged.
- Lighter polling: the 11 sensor reads every 3 s; power limits and the
  activation bit are re-read only after a write.

### Measured on the target machine
- Switch timings as above (`docs/VALIDATION.md` §13), the build installed
  from.
- Three fan load runs (every thread at 100 % for 150 s) and the EC access
  time with 1, 2, 4 and 8 connections at once (`docs/VALIDATION.md` §13).

## 0.2.0 — 2026-12-01

First packaged release: the tray panel, the installer, and the EC
findings that make the console replaceable on a machine that never ran the
OEM one.

### Added
- `uwctl-tray`: a tray panel (GPUI) with CPU/GPU temperatures and fan
  speeds, Office / Gaming / Fan boost buttons, a right-click menu, and a
  colour that follows the state (blue = Office, orange = Gaming, red = Fan
  boost). Left click opens it next to the icon; Esc or a click elsewhere
  closes it; Quit waits for a write under way.
- The panel applies the gaming mode when it starts: after a boot in which
  the OEM console never ran the EC has no power limits and no fan table.
- Themes: dark, light, or following the Windows app theme; remembered in
  `settings.ini`.
- Announcements when Caps Lock, Num Lock, Scroll Lock or Insert change.
- "Start with Windows" in the tray menu (a logon task with administrator
  rights, the same one the installer registers).
- `uwctl activate`: sets the EC's activation bit (`0x741` bit 0). Without
  it the EC drops every power limit written to it.
- `uwctl-setup.exe`: an installer with both programs inside — installs to
  Program Files, registers the logon task, adds an entry to Apps &
  features; `--uninstall`, `--silent`, `--dir`.
- A fake EC (`uwctl-tray --fake`) for trying the panel without hardware
  or elevation.

### Fixed
- A click right after a finished mode switch was compared with the
  read-out taken before the switch, so "Gaming" one second after "office
  mode applied" was ignored.
- Power limits are now written from PL4 down to PL1, so no intermediate
  state has PL2 above PL4.
- Closing the panel during a write no longer leaves the switch half done:
  the EC thread finishes it before the process exits.

### Verified on the target machine
- Office → Gaming → Office through the tray panel, with real mouse and
  keyboard input; the fan tables byte for byte equal to the OEM's.
- Install, uninstall (from Apps & features' path) and install again.
