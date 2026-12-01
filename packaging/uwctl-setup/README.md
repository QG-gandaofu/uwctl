uwctl-setup — installs uwctl on Windows

uwctl replaces the "机械革命电竞控制台" (MECHREVO / Uniwill control
console): it switches the performance mode (Office / Gaming), toggles Fan
Boost, and shows CPU and GPU temperatures and fan speeds. The tray panel
does it from the notification area; `uwctl.exe` is the command-line tool.

The installer needs administrator rights: the EC only answers
administrators. Windows asks for them when it starts.

What it does
  - installs uwctl-tray.exe (the tray panel) and uwctl.exe into
    C:\Program Files\uwctl
  - registers a logon task ("uwctl-mode") that starts the panel with
    administrator rights 30 s after you sign in
  - starts the panel now
  - adds an entry to Settings > Apps > Installed apps, so that it can be
    removed from there

Options
  --silent        no prompts; the exit code tells the result
  --no-autostart  install without the logon task
  --no-start      do not start the panel afterwards
  --dir PATH      install there instead of C:\Program Files\uwctl
  --uninstall     remove the logon task, the files and the entry
  --help          this text

The panel's log and settings are in C:\ProgramData\uwctl.
