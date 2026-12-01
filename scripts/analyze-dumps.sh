#!/usr/bin/env bash
# Analyzes crash dumps with the console debugger that ships with WinDbg and
# keeps the full output next to them.  ./analyze-dumps.sh [dump names...]
# Without names: today's bug check and the earlier live watchdog dumps.
set -u
cd "$(dirname "$0")/../logs/bsod" || exit 1
CDB="/c/Program Files/WindowsApps/Microsoft.WinDbg_1.2611.4001.0_x64__8wekyb3d8bbwe/amd64/cdb.exe"
[ -x "$CDB" ] || CDB="$(ls -d /c/Program Files/WindowsApps/Microsoft.WinDbg_*/amd64/cdb.exe 2>/dev/null | tail -n 1)"
SYMS='srv*E:\uwctl\logs\bsod\symbols*https://msdl.microsoft.com/download/symbols'
dumps=("$@")
[ ${#dumps[@]} -gt 0 ] || dumps=(120126-12750-01.dmp WATCHDOG4401-20261103-0855.dmp WATCHDOG-20261201-1359.dmp)
for d in "${dumps[@]}"; do
  [ -f "$d" ] || { echo "missing: $d"; continue; }
  out="${d%.dmp}.analyze.txt"
  echo "=== $d -> $out ==="
  MSYS2_ARG_CONV_EXCL='*' "$CDB" -z "E:\\uwctl\\logs\\bsod\\$d" -y "$SYMS" -c ".reload; !analyze -v; q" > "$out" 2>&1
  grep -a -E '^(PROCESS_NAME|MODULE_NAME|IMAGE_NAME|FAILURE_BUCKET_ID|BUGCHECK_CODE|BUGCHECK_P[1-4]|FAULTING_THREAD|BUGCHECK_STR|STACK_COMMAND|OS_VERSION|EXCEPTION_CODE_STR|SYSTEMTHREAD|IKMODULE|EXCEPTION_STR)' "$out" | head -n 24
  echo "--- stack ---"
  sed -n '/^STACK_TEXT/,/^$/p' "$out" | head -n 45
  echo
done
