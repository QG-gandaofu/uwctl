//! Installs uwctl on Windows: the tray panel (`uwctl-tray.exe`), the
//! command-line tool (`uwctl.exe`), a logon task that starts the panel with
//! administrator rights, and an entry in "Apps & features".
//!
//! The two executables are embedded, so this one file is the whole
//! installer. It needs administrator rights (the EC only answers
//! administrators) and asks for them when started without.
//!
//!   uwctl-setup                 install and start the panel
//!   uwctl-setup --silent        the same, without waiting for a key
//!   uwctl-setup --no-autostart  install without the logon task
//!   uwctl-setup --dir PATH      install there instead of %ProgramFiles%\uwctl
//!   uwctl-setup --uninstall     remove task, files and the entry
//!   uwctl-setup --cleanup DIR   (internal) the last step of an uninstall

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::Duration;

use windows_sys::Win32::UI::Shell::{IsUserAnAdmin, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW, ShellExecuteExW};

const TRAY: &[u8] = include_bytes!("../../../target/release/uwctl-tray.exe");
const CLI: &[u8] = include_bytes!("../../../target/release/uwctl.exe");
const VERSION: &str = env!("CARGO_PKG_VERSION");
/// The same name the tray's own "Start with Windows" switch uses.
const TASK: &str = "uwctl-mode";
const UNINSTALL_KEY: &str = r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\uwctl";
const DEFAULT_DIR: &str = r"C:\Program Files\uwctl";
/// The panel's log and settings live here; the panel is started elevated by
/// the task, so a directory shared by all users is the natural place.
const DATA_DIR: &str = r"C:\ProgramData\uwctl";

#[derive(Debug)]
struct Options {
    dir: PathBuf,
    autostart: bool,
    start: bool,
    silent: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self { dir: PathBuf::from(DEFAULT_DIR), autostart: true, start: true, silent: false }
    }
}

/// One installation step: print that it worked, or what went wrong and stop.
macro_rules! step {
    ($name:expr, $body:expr) => {
        match $body {
            Ok(()) => println!("  ok    {}", $name),
            Err(e) => {
                eprintln!("  FAIL  {}: {}", $name, e);
                return ExitCode::FAILURE;
            }
        }
    };
}

type StepResult = Result<(), String>;

fn main() -> ExitCode {
    let mut options = Options::default();
    let mut remove = false;
    let mut cleanup: Option<PathBuf> = None;
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--dir") => options.dir = args.next().map(PathBuf::from).unwrap_or_default(),
            Some("--no-autostart") => options.autostart = false,
            Some("--no-start") => options.start = false,
            Some("--silent") => options.silent = true,
            Some("--uninstall") => remove = true,
            Some("--cleanup") => cleanup = args.next().map(PathBuf::from),
            Some("--help") | Some("-h") => {
                print!("{}", include_str!("../README.md"));
                return ExitCode::SUCCESS;
            }
            other => {
                eprintln!("uwctl-setup: unknown argument {other:?}; --help lists them");
                return ExitCode::FAILURE;
            }
        }
    }
    let code = match cleanup {
        Some(dir) => remove_after_exit(&dir, options.silent),
        None if remove => uninstall(&options),
        None => {
            if !options.silent {
                println!("uwctl {VERSION}: the tray panel (uwctl-tray.exe) and the command-line tool (uwctl.exe)");
                println!("Install directory: {}", options.dir.display());
                println!("{}", if options.autostart { "The panel starts with Windows." } else { "The panel will not start with Windows." });
                if !is_admin() {
                    println!("Windows will ask for administrator rights: the EC only answers administrators.");
                }
                println!("Press Enter to install, Ctrl+C to stop.");
                wait_for_enter();
            }
            install(&options)
        }
    };
    if !options.silent {
        println!("{}", if code == ExitCode::SUCCESS { "Done. Press Enter to close." } else { "FAILED: see the lines above. Press Enter to close." });
        wait_for_enter();
    }
    code
}

fn wait_for_enter() {
    let mut line = String::new();
    let _ = std::io::BufRead::read_line(&mut std::io::stdin().lock(), &mut line);
}

fn is_admin() -> bool {
    // SAFETY: a plain query
    unsafe { IsUserAnAdmin() != 0 }
}

fn wide(text: impl AsRef<OsStr>) -> Vec<u16> {
    text.as_ref().encode_wide().chain(Some(0)).collect()
}

/// `arg` as it goes on a command line.
fn quote(arg: impl AsRef<OsStr>) -> String {
    let text = arg.as_ref().to_string_lossy();
    if text.contains(' ') && !text.starts_with('"') { format!("\"{text}\"") } else { text.into_owned() }
}

/// Start this program again through UAC and exit; the new process carries
/// the same arguments.
fn elevate() -> ! {
    let exe = match std::env::current_exe() {
        Ok(exe) => exe,
        Err(e) => {
            eprintln!("uwctl-setup: cannot find myself: {e}");
            std::process::exit(2);
        }
    };
    let parameters = wide(std::env::args_os().skip(1).map(quote).collect::<Vec<_>>().join(" "));
    let verb = wide("runas");
    let mut file = wide(&exe);
    // SAFETY: a zeroed SHELLEXECUTEINFOW is a valid starting point; every
    // member used by the API is set below.
    let mut info: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
    info.cbSize = u32::try_from(std::mem::size_of::<SHELLEXECUTEINFOW>()).unwrap_or(u32::MAX);
    info.fMask = SEE_MASK_NOASYNC;
    info.lpVerb = verb.as_ptr();
    info.lpFile = file.as_mut_ptr();
    info.lpParameters = parameters.as_ptr();
    info.nShow = 1; // SW_SHOWNORMAL
    // SAFETY: the pointers in `info` outlive the call and nothing is inherited.
    let started = unsafe { ShellExecuteExW(&mut info) };
    if started == 0 {
        eprintln!("uwctl-setup: not elevated (declined or failed); nothing was changed.");
        std::process::exit(2);
    }
    std::process::exit(0)
}

/// Run a program and fail with its output unless it reports success.
fn run(program: &str, args: &[&str]) -> Result<String, String> {
    let output = Command::new(program).args(args).output().map_err(|e| format!("cannot start {program}: {e}"))?;
    let text = format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    if output.status.success() {
        Ok(text)
    } else {
        Err(format!("{} {} exited with {}: {}", program, args.join(" "), output.status, text.trim()))
    }
}

fn panel_running() -> bool {
    run("tasklist.exe", &["/NH", "/FI", "IMAGENAME eq uwctl-tray.exe"]).is_ok_and(|out| out.contains("uwctl-tray.exe"))
}

fn stop_panel() -> StepResult {
    let _ = run("taskkill.exe", &["/F", "/IM", "uwctl-tray.exe"]);
    for _ in 0..40 {
        if !panel_running() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    Err("uwctl-tray.exe did not exit".to_string())
}

fn create_dirs(dir: &Path) -> StepResult {
    std::fs::create_dir_all(dir).and_then(|_| std::fs::create_dir_all(DATA_DIR)).map_err(|e| e.to_string())
}

/// Create the logon task, or remove it when the panel should not start with
/// Windows.
fn set_task(autostart: bool, tray: &Path, log: &Path) -> StepResult {
    if autostart {
        let line = format!("\"{}\" --mode gaming --log \"{}\"", tray.display(), log.display());
        run(
            "schtasks.exe",
            &["/Create", "/F", "/SC", "ONLOGON", "/TN", TASK, "/TR", &line, "/RL", "HIGHEST", "/DELAY", "0000:30"],
        )
        .map(|_| ())
    } else {
        run("schtasks.exe", &["/Delete", "/TN", TASK, "/F"]).map(|_| ())
    }
}

/// The installer is copied next to the programs unless it is already there
/// (started from there, or gone after a download).
fn copy_self(me: &Path, setup: &Path) -> StepResult {
    if me == setup || me.file_name().is_none() {
        return Ok(());
    }
    std::fs::copy(me, setup).map(|_| ()).map_err(|e| format!("{} -> {}: {e}", me.display(), setup.display()))
}

fn uninstall_entry(dir: &Path, setup: &Path) -> StepResult {
    let size_kb = u32::try_from((TRAY.len() + CLI.len()) / 1024).unwrap_or(u32::MAX);
    let values: [(&str, &str, String); 9] = [
        ("DisplayName", "REG_SZ", "uwctl".to_string()),
        ("DisplayVersion", "REG_SZ", VERSION.to_string()),
        ("Publisher", "REG_SZ", "uwctl".to_string()),
        ("DisplayIcon", "REG_SZ", dir.join("uwctl-tray.exe").display().to_string()),
        ("InstallLocation", "REG_SZ", dir.display().to_string()),
        ("UninstallString", "REG_SZ", format!("{} --uninstall", quote(setup))),
        ("NoModify", "REG_DWORD", "1".to_string()),
        ("NoRepair", "REG_DWORD", "1".to_string()),
        ("EstimatedSize", "REG_DWORD", size_kb.to_string()),
    ];
    for (name, kind, value) in values {
        run("reg.exe", &["add", UNINSTALL_KEY, "/v", name, "/t", kind, "/d", &value, "/f"])?;
    }
    Ok(())
}

/// Windows keeps a new tray icon in the overflow area until the user drags
/// it out; the panel is opened by clicking the icon, so the icon of exactly
/// this executable is set to always show as soon as Windows has noted it
/// (it can take a few seconds after the panel started). Windows records the
/// program under Program Files with the folder's GUID in place of the path,
/// so the match is on the last two path components.
fn promote_icon(tray: &Path) -> StepResult {
    const KEY: &str = r"HKCU\Control Panel\NotifyIconSettings";
    let mut suffix = PathBuf::new();
    if let Some(dir) = tray.parent().and_then(Path::file_name) {
        suffix.push(dir);
    }
    if let Some(file) = tray.file_name() {
        suffix.push(file);
    }
    let suffix = format!("\\{}", suffix.display());
    for _ in 0..40 {
        std::thread::sleep(Duration::from_millis(500));
        let Ok(text) = run("reg.exe", &["query", KEY, "/s", "/v", "ExecutablePath"]) else { continue };
        let mut key = String::new();
        for line in text.lines() {
            let line = line.trim();
            if line.starts_with("HKEY") {
                key = line.to_string();
            } else if line.ends_with(&suffix) {
                run("reg.exe", &["add", &key, "/v", "IsPromoted", "/t", "REG_DWORD", "/d", "1", "/f"])?;
                return Ok(());
            }
        }
    }
    Err(format!("Windows did not note the tray icon of {} within 20 s; it will be under the hidden icons", tray.display()))
}

fn install(options: &Options) -> ExitCode {
    if !is_admin() {
        elevate();
    }
    let dir = &options.dir;
    let tray = dir.join("uwctl-tray.exe");
    let setup = dir.join("uwctl-setup.exe");
    let log = Path::new(DATA_DIR).join("tray.log");
    let me = std::env::current_exe().unwrap_or_default();

    step!("stopping a running panel", stop_panel());
    step!("creating the directories", create_dirs(dir));
    step!("writing uwctl-tray.exe", std::fs::write(&tray, TRAY).map_err(|e| e.to_string()));
    step!("writing uwctl.exe", std::fs::write(dir.join("uwctl.exe"), CLI).map_err(|e| e.to_string()));
    step!("registering the logon task", set_task(options.autostart, &tray, &log));
    step!("the entry in Apps & features", uninstall_entry(dir, &setup));
    step!("copying the installer (it is the uninstaller)", copy_self(&me, &setup));
    if options.start {
        match Command::new(&tray).arg("--mode").arg("gaming").arg("--log").arg(&log).spawn() {
            Ok(_) => {
                println!("  ok    the panel was started");
                if let Err(e) = promote_icon(&tray) {
                    println!("  note  {e}");
                }
            }
            Err(e) => println!("  note  the panel was not started: {e}"),
        }
    }
    ExitCode::SUCCESS
}

fn uninstall(options: &Options) -> ExitCode {
    if !is_admin() {
        elevate();
    }
    let dir = &options.dir;
    let _ = run("schtasks.exe", &["/Delete", "/TN", TASK, "/F"]);
    step!("stopping the panel", stop_panel());
    step!("removing the entry in Apps & features", run("reg.exe", &["delete", UNINSTALL_KEY, "/f"]).map(|_| ()));
    let me = std::env::current_exe().unwrap_or_default();
    if me.starts_with(dir) {
        // A program cannot delete the directory it runs from: the last step
        // runs from a copy in %TEMP%.
        let temp = std::env::temp_dir().join(format!("uwctl-setup-{}.exe", std::process::id()));
        step!("copying the installer to {}", std::fs::copy(&me, &temp).map(|_| ()).map_err(|e| e.to_string()));
        let mut command = Command::new(&temp);
        // Command quotes arguments itself; a quoted path would arrive with the quotes
        command.arg("--cleanup").arg(dir);
        if options.silent {
            command.arg("--silent");
        }
        step!("starting that copy", command.spawn().map(|_| ()).map_err(|e| e.to_string()));
        if !options.silent {
            println!("  ..   {} is removed when this window closes; press Enter to close it", dir.display());
        }
        return ExitCode::SUCCESS;
    }
    step!("removing the files", std::fs::remove_dir_all(dir).map_err(|e| e.to_string()));
    ExitCode::SUCCESS
}

/// The last step of an uninstall, run from a copy outside the install
/// directory: wait for the window that started this copy to close, remove
/// the directory, then the copy itself.
fn remove_after_exit(dir: &Path, quiet: bool) -> ExitCode {
    std::thread::sleep(Duration::from_millis(1500));
    let result = std::fs::remove_dir_all(dir).map_err(|e| e.to_string());
    if !quiet {
        match &result {
            Ok(()) => println!("  ok    removed {}", dir.display()),
            Err(e) => eprintln!("  FAIL  removing {}: {e}", dir.display()),
        }
    }
    if let Ok(me) = std::env::current_exe() {
        // a program cannot delete itself while it runs: cmd waits, then does it
        let script = format!("/C timeout /T 3 /NOBREAK >NUL & del \"{}\"", me.display());
        let _ = Command::new("cmd.exe").raw_arg(script).stdin(std::process::Stdio::null()).spawn();
    }
    if result.is_ok() { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}
