# Changelog

All notable changes to uwctl.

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
