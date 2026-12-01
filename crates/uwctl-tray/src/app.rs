//! The Windows tray application: a tray icon and a popup panel built with
//! GPUI, and a small window that announces the lock keys. The EC itself is
//! only touched by the thread in [`worker`]; this file turns its events
//! into the panel, the icon and the tooltip, and clicks into requests.

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};
use std::sync::mpsc::{self, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use clap::{Parser, ValueEnum};
use futures::StreamExt;
use gpui::{
    App, Application, AsyncApp, Bounds, ClickEvent, Context, FocusHandle, InteractiveElement, IntoElement,
    KeyDownEvent, MouseDownEvent, MouseUpEvent, ParentElement, PlatformDisplay, Render, StatefulInteractiveElement,
    Styled, Subscription, Window, WindowAppearance, WindowBackgroundAppearance, WindowBounds, WindowHandle, WindowKind,
    WindowOptions, div, point, prelude::*, px, rgb, rgba, size, MouseButton as GpuiMouseButton,
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use tray_icon::{
    Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
    menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu},
};
use uwec::control::Mode;
use uwec::OperatingMode;
use uwctl_tray::{
    autostart,
    icon::{Colour, fan_icon},
    locks::{self, LockKey, LockStates, Settler},
    log::Log,
    panel::{Action, Choice, Panel},
    place::{self, Rect},
    settings::Settings,
    theme::{self, ButtonColours, Palette, Theme, ThemeChoice},
    worker::{self, POLL, Request},
};
use windows_sys::Win32::UI::Input::Ime::ImmAssociateContext;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, SetActiveWindow, SetFocus};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE, SWP_NOZORDER, SW_HIDE, SW_SHOWNA,
    SetForegroundWindow, SetWindowPos, ShowWindow,
};

/// The panel's size in points.
const PANEL: (f64, f64) = (320.0, 214.0);
/// The lock-key announcement's size in points, how long it stays and how
/// often the keys are looked at; a change counts only once it has lasted
/// `LOCK_SETTLE`.
const OSD: (f64, f64) = (236.0, 64.0);
const OSD_FOR: Duration = Duration::from_millis(1600);
const OSD_LIFT: f64 = 72.0;
const LOCK_POLL: Duration = Duration::from_millis(100);
const LOCK_SETTLE: Duration = Duration::from_millis(350);
/// A click on the tray this soon after the panel closed by itself only
/// closed it (the click that closes a focused window is the tray's own).
const JUST_HIDDEN: Duration = Duration::from_millis(300);

const MENU_OFFICE: &str = "office";
const MENU_GAMING: &str = "gaming";
const MENU_BOOST: &str = "boost";
const MENU_AUTOSTART: &str = "autostart";
/// Followed by a [`ThemeChoice::as_str`].
const MENU_THEME: &str = "theme:";
const MENU_QUIT: &str = "quit";

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
enum ModeArg {
    Gaming,
    Office,
}

#[derive(Parser, Debug)]
#[command(
    name = "uwctl-tray",
    about = "Tray panel for the EC: modes, Fan Boost, temperatures and fans",
    long_about = None
)]
struct Cli {
    /// The mode applied when the panel starts: a boot without the OEM console brings no power limits
    #[arg(long, value_enum, default_value_t = ModeArg::Gaming)]
    mode: ModeArg,
    /// Do not apply any mode at start
    #[arg(long)]
    no_apply: bool,
    /// Open the panel at start, in the middle of the screen, and keep it there (for testing)
    #[arg(long)]
    show: bool,
    /// Append one line per event to this file (default: %LOCALAPPDATA%\uwctl\tray.log)
    #[arg(long)]
    log: Option<PathBuf>,
    /// For trying the panel: an EC that is not there (readings that move by themselves, writes that succeed after 3 s)
    #[arg(long, hide = true)]
    fake: bool,
    /// For tests: 3 s after start switch to office, 30 s after that back to gaming
    #[arg(long, hide = true)]
    demo: bool,
    /// For tests: quit this many seconds after start
    #[arg(long, hide = true)]
    quit_after: Option<u64>,
}

/// What reaches the UI thread from elsewhere.
enum Ui {
    Ec(worker::Event),
    Tray(TrayIconEvent),
    Menu(MenuEvent),
}

pub fn run() -> ExitCode {
    let cli = Cli::parse();
    let log_file = log_path(cli.log.as_deref());
    let settings_path = log_file.with_file_name("settings.ini");
    let log = Arc::new(Log::open(&log_file));
    let settings = Settings::load(&settings_path);
    let start_mode = match cli.mode {
        ModeArg::Gaming => Mode::Gaming,
        ModeArg::Office => Mode::Office,
    };
    log.line(format!(
        "starting; mode at start: {}; theme {};{}",
        if cli.no_apply { "none (--no-apply)".to_string() } else { start_mode.as_str().to_string() },
        settings.theme.as_str(),
        if cli.fake { " fake EC" } else { "" }
    ));

    let (tx, rx) = mpsc::channel::<Request>();
    let (ui_tx, ui_rx) = futures::channel::mpsc::unbounded::<Ui>();
    let stop = Arc::new(AtomicBool::new(false));
    let from_ec = ui_tx.clone();
    let thread_stop = stop.clone();
    let fake = cli.fake;
    let ec_thread = std::thread::Builder::new().name("ec".into()).spawn(move || {
        let emit = move |e| {
            let _ = from_ec.unbounded_send(Ui::Ec(e));
        };
        if fake {
            worker::serve_fake(rx, POLL, thread_stop, Duration::from_secs(3), emit);
        } else {
            worker::serve(rx, POLL, thread_stop, emit);
        }
    });
    let ec_thread = match ec_thread {
        Ok(thread) => thread,
        Err(e) => {
            log.line(format!("cannot start the EC thread: {e}"));
            return ExitCode::FAILURE;
        }
    };
    // Tray and menu events arrive on the thread that pumps Win32 messages,
    // which is the one Application::run uses.
    let from_tray = ui_tx.clone();
    TrayIconEvent::set_event_handler(Some(move |e| {
        let _ = from_tray.unbounded_send(Ui::Tray(e));
    }));
    let from_menu = ui_tx;
    MenuEvent::set_event_handler(Some(Arc::new(move |e| {
        let _ = from_menu.unbounded_send(Ui::Menu(e));
    })));

    let ec = tx.clone();
    let run_log = log.clone();
    let exit_log = log.clone();
    Application::new().run(move |cx: &mut App| {
        let tray = match TrayParts::build(settings.theme) {
            Ok(parts) => parts,
            Err(e) => {
                run_log.line(format!("cannot create the tray icon: {e}"));
                cx.quit();
                return;
            }
        };
        // Created out of sight: nothing shows until it is asked for.
        let off_screen = |w: f64, h: f64| WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds {
                origin: point(px(-20_000.0), px(-20_000.0)),
                size: size(px(w as f32), px(h as f32)),
            })),
            titlebar: None,
            focus: false,
            show: false,
            kind: WindowKind::PopUp,
            is_movable: false,
            is_resizable: false,
            is_minimizable: false,
            window_background: WindowBackgroundAppearance::Opaque,
            ..Default::default()
        };
        let init = TrayInit {
            tx,
            parts: tray,
            settings,
            settings_path: settings_path.clone(),
            start_mode,
            log_file: log_file.clone(),
            log: log.clone(),
        };
        let view = cx.new(|cx| TrayView::new(init, cx.focus_handle()));
        let window: WindowHandle<TrayView> = match cx.open_window(off_screen(PANEL.0, PANEL.1), |_, _| view.clone()) {
            Ok(window) => window,
            Err(e) => {
                run_log.line(format!("cannot open the panel window: {e:?}"));
                cx.quit();
                return;
            }
        };
        let attached = window.update(cx, |t, window, cx| t.attach(window, cx));
        if let Err(e) = attached {
            run_log.line(format!("cannot prepare the panel window: {e:?}"));
        }
        // The announcement window comes second: it takes the panel's theme.
        let announcement_view = cx.new(|_| OsdView::new(log.clone()));
        let announcement: WindowHandle<OsdView> =
            match cx.open_window(off_screen(OSD.0, OSD.1), |_, _| announcement_view.clone()) {
                Ok(window) => window,
                Err(e) => {
                    run_log.line(format!("cannot open the announcement window: {e:?}"));
                    cx.quit();
                    return;
                }
            };
        let _ = announcement.update(cx, |osd, _, _| osd.handle = Some(announcement));
        view.update(cx, |t, cx| {
            t.announcement = Some(announcement);
            t.push_theme(cx);
        });
        let started = autostart_registered();
        view.update(cx, |t, _| t.autostart_item.set_checked(started));
        run_log.line(format!("start with Windows: {}", if started { "on" } else { "off" }));

        let events_view = view.clone();
        cx.spawn(async move |cx: &mut AsyncApp| {
            let mut ui = ui_rx;
            while let Some(event) = ui.next().await {
                let gone = match event {
                    Ui::Tray(click) => window.update(cx, |t, window, cx| t.tray_click(click, window, cx)).is_err(),
                    Ui::Ec(event) => events_view.update(cx, |t, cx| t.ec_event(event, cx)).is_err(),
                    Ui::Menu(event) => events_view.update(cx, |t, cx| t.menu(event.id().as_ref(), cx)).is_err(),
                };
                if gone {
                    break;
                }
            }
        })
        .detach();
        // The lock keys are looked at on this thread, where a key press is
        // already in the past when it is seen. A change is announced only
        // once it has lasted: a remapped key toggles its lock twice per
        // press, which is no change.
        cx.spawn(async move |cx: &mut AsyncApp| {
            let mut settler = Settler::new(LOCK_SETTLE);
            settler.start(read_locks());
            loop {
                cx.background_executor().timer(LOCK_POLL).await;
                let Some(changes) = settler.observe(read_locks(), Instant::now()) else { continue };
                if announcement.update(cx, |osd, window, cx| osd.announce(&changes, window, cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
        if cli.show {
            let _ = window.update(cx, |t, window, cx| {
                t.pinned = true;
                t.show_centred(window, cx);
            });
            // the announcement stays next to it, so that it can be looked at
            let _ = announcement.update(cx, |osd, window, cx| {
                osd.announce(&[(LockKey::Caps, true)], window, cx);
                osd.generation = 0;
            });
        }
        if cli.demo {
            let (demo_view, demo_log) = (view.clone(), log.clone());
            cx.spawn(async move |cx: &mut AsyncApp| {
                cx.background_executor().timer(Duration::from_secs(3)).await;
                demo_log.line("demo: switching to office");
                let _ = demo_view.update(cx, |t, cx| t.send(Request::SetMode(Mode::Office), cx));
                cx.background_executor().timer(Duration::from_secs(30)).await;
                demo_log.line("demo: switching back to gaming");
                let _ = demo_view.update(cx, |t, cx| t.send(Request::SetMode(Mode::Gaming), cx));
            })
            .detach();
        }
        if let Some(seconds) = cli.quit_after {
            let quit_log = log.clone();
            cx.spawn(async move |cx: &mut AsyncApp| {
                cx.background_executor().timer(Duration::from_secs(seconds)).await;
                quit_log.line(format!("quitting {seconds} s after start (--quit-after)"));
                cx.update(|cx| cx.quit()).ok();
            })
            .detach();
        }
        if !cli.no_apply {
            let _ = ec.send(Request::SetMode(start_mode));
        }
    });
    // The window and the tray icon are gone; the EC thread finishes the
    // write it may be in the middle of before the process ends.
    stop.store(true, AtomicOrdering::Relaxed);
    exit_log.line("window closed, waiting for the EC thread");
    match ec_thread.join() {
        Ok(()) => exit_log.line("exit"),
        Err(_) => {
            exit_log.line("exit: the EC thread panicked");
            return ExitCode::FAILURE;
        }
    }
    ExitCode::SUCCESS
}

fn theme_of(choice: ThemeChoice, system_is_dark: bool) -> Theme {
    choice.resolve(system_is_dark)
}

fn system_is_dark(window: &Window) -> bool {
    matches!(window.appearance(), WindowAppearance::Dark | WindowAppearance::VibrantDark)
}

fn log_path(arg: Option<&Path>) -> PathBuf {
    arg.map(Path::to_path_buf).unwrap_or_else(|| {
        std::env::var_os("LOCALAPPDATA")
            .map_or_else(|| PathBuf::from("uwctl-tray.log"), |d| Path::new(&d).join("uwctl").join("tray.log"))
    })
}

/// The lock keys' toggle states.
fn read_locks() -> LockStates {
    let mut states = LockStates::default();
    for key in LockKey::ALL {
        // SAFETY: a plain state query
        let on = unsafe { GetAsyncKeyState(key.vk()) } & 1 != 0;
        states.set(key, on);
    }
    states
}

/// Whether `schtasks.exe` did what was asked of it.
fn schtasks(args: &[String]) -> bool {
    Command::new("schtasks.exe").args(args).output().is_ok_and(|output| output.status.success())
}

fn autostart_registered() -> bool {
    schtasks(&autostart::query_args())
}

struct TrayParts {
    tray: TrayIcon,
    boost_item: CheckMenuItem,
    autostart_item: CheckMenuItem,
    theme_items: [CheckMenuItem; 3],
}

impl TrayParts {
    fn build(theme: ThemeChoice) -> Result<Self, String> {
        let menu = Menu::new();
        menu.append(&MenuItem::with_id(MENU_OFFICE, "Office", true, None)).map_err(|e| e.to_string())?;
        menu.append(&MenuItem::with_id(MENU_GAMING, "Gaming", true, None)).map_err(|e| e.to_string())?;
        let boost_item = CheckMenuItem::with_id(MENU_BOOST, "Fan boost", true, false, None);
        menu.append(&boost_item).map_err(|e| e.to_string())?;
        menu.append(&PredefinedMenuItem::separator()).map_err(|e| e.to_string())?;
        let autostart_item = CheckMenuItem::with_id(MENU_AUTOSTART, "Start with Windows", true, false, None);
        menu.append(&autostart_item).map_err(|e| e.to_string())?;
        let theme_menu = Submenu::new("Theme", true);
        let theme_items = ThemeChoice::ALL.map(|choice| {
            CheckMenuItem::with_id(format!("{MENU_THEME}{}", choice.as_str()), choice.title(), true, choice == theme, None)
        });
        for item in &theme_items {
            theme_menu.append(item).map_err(|e| e.to_string())?;
        }
        menu.append(&theme_menu).map_err(|e| e.to_string())?;
        menu.append(&PredefinedMenuItem::separator()).map_err(|e| e.to_string())?;
        menu.append(&MenuItem::with_id(MENU_QUIT, "Quit", true, None)).map_err(|e| e.to_string())?;
        let icon = Icon::from_rgba(fan_icon(32, Colour::UNKNOWN), 32, 32).map_err(|e| e.to_string())?;
        let tray = TrayIconBuilder::new()
            .with_tooltip("uwctl")
            .with_icon(icon)
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .build()
            .map_err(|e| e.to_string())?;
        Ok(Self { tray, boost_item, autostart_item, theme_items })
    }
}

/// The panel's state and its window.
struct TrayView {
    panel: Panel,
    tx: Sender<Request>,
    tray: TrayIcon,
    boost_item: CheckMenuItem,
    autostart_item: CheckMenuItem,
    theme_items: [CheckMenuItem; 3],
    settings: Settings,
    settings_path: PathBuf,
    /// The lock-key announcement, which takes the panel's theme.
    announcement: Option<WindowHandle<OsdView>>,
    /// The mode a logon task would apply.
    start_mode: Mode,
    /// The log file the logon task would hand to the panel.
    log_file: PathBuf,
    focus: FocusHandle,
    log: Arc<Log>,
    theme: Theme,
    /// Whether Windows is in its dark app theme.
    system_dark: bool,
    /// Whether the panel is on screen.
    visible: bool,
    /// `--show`: do not hide when the focus is lost.
    pinned: bool,
    /// Whether the window was active at the last activation change.
    was_active: bool,
    hidden_at: Option<Instant>,
    /// Where the tray icon was clicked, in physical pixels.
    open_at: (f64, f64),
    icon_colour: Option<Colour>,
    last_key: Option<(u8, bool, [u8; 3], bool)>,
    _subscriptions: Vec<Subscription>,
}

/// What the panel is started with.
struct TrayInit {
    tx: Sender<Request>,
    parts: TrayParts,
    settings: Settings,
    settings_path: PathBuf,
    /// The mode a logon task would apply.
    start_mode: Mode,
    /// The log file the logon task would hand to the panel.
    log_file: PathBuf,
    log: Arc<Log>,
}

impl TrayView {
    fn new(init: TrayInit, focus: FocusHandle) -> Self {
        let TrayInit { tx, parts, settings, settings_path, start_mode, log_file, log } = init;
        Self {
            panel: Panel::default(),
            tx,
            tray: parts.tray,
            boost_item: parts.boost_item,
            autostart_item: parts.autostart_item,
            theme_items: parts.theme_items,
            theme: settings.theme.resolve(false),
            settings,
            settings_path,
            announcement: None,
            start_mode,
            log_file,
            focus,
            log,
            system_dark: false,
            visible: false,
            pinned: false,
            was_active: false,
            hidden_at: None,
            open_at: (0.0, 0.0),
            icon_colour: None,
            last_key: None,
            _subscriptions: Vec::new(),
        }
    }

    /// What the window needs once it exists: closing it only hides it,
    /// losing the focus hides it too (unless it is pinned for a test), and
    /// "follow system" follows the theme of this window.
    fn attach(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.system_dark = system_is_dark(window);
        self.apply_theme(self.settings.theme);
        self._subscriptions.push(cx.observe_window_activation(window, |this, window, _cx| {
            let active = window.is_window_active();
            if active != this.was_active {
                this.log.line(format!("window active: {active} (visible {})", this.visible));
            }
            if this.visible && !this.pinned && this.was_active && !active {
                this.hide(window);
            }
            this.was_active = active;
        }));
        self._subscriptions.push(cx.observe_window_appearance(window, |this, window, cx| {
            this.system_dark = system_is_dark(window);
            if this.settings.theme == ThemeChoice::System {
                this.apply_theme(ThemeChoice::System);
                cx.notify();
            }
        }));
        let weak = cx.weak_entity();
        window.on_window_should_close(cx, move |window, cx| {
            weak.update(cx, |t, _| t.hide(window)).ok();
            false
        });
        // The panel takes no text, so it gets no input method: an IME takes
        // Escape for itself (it cancels a composition with it), and Escape
        // is what closes the panel.
        if let Some(hwnd) = hwnd(window) {
            unsafe { ImmAssociateContext(hwnd, std::ptr::null_mut()) };
        }
    }

    /// Give the theme to everything that has a colour.
    fn apply_theme(&mut self, choice: ThemeChoice) {
        self.theme = theme_of(choice, self.system_dark);
        for (item, c) in self.theme_items.iter().zip(ThemeChoice::ALL) {
            item.set_checked(c == choice);
        }
    }

    /// Hand the panel's theme to the announcement window.
    fn push_theme(&mut self, cx: &mut Context<Self>) {
        let theme = self.theme;
        if let Some(announcement) = self.announcement {
            let _ = announcement.update(cx, |osd, _, cx| {
                osd.theme = theme;
                cx.notify();
            });
        }
        cx.notify();
    }

    fn tray_click(&mut self, event: TrayIconEvent, window: &mut Window, cx: &mut Context<Self>) {
        let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, position, .. } = event
        else {
            return;
        };
        self.log.line(format!("tray click at {},{} (visible {})", position.x, position.y, self.visible));
        self.open_at = (position.x, position.y);
        let just_hidden = self.hidden_at.is_some_and(|t| t.elapsed() < JUST_HIDDEN);
        if self.visible || just_hidden {
            self.hide(window);
        } else {
            self.show(window, cx);
        }
        cx.notify();
    }

    /// Show the panel in the middle of the primary screen (`--show`).
    fn show_centred(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let scale = f64::from(window.scale_factor());
        let area = work_area(cx, (f64::INFINITY, f64::INFINITY));
        self.open_at = ((area.x + area.w / 2.0 - PANEL.0 / 2.0 - 12.0) * scale, (area.y + area.h / 2.0 - PANEL.1 / 2.0 - 12.0) * scale);
        self.show(window, cx);
    }

    fn show(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(hwnd) = hwnd(window) else { return };
        let scale = f64::from(window.scale_factor());
        let area = work_area(cx, (self.open_at.0 / scale, self.open_at.1 / scale));
        let (x, y) = place::panel_origin((self.open_at.0 / scale, self.open_at.1 / scale), PANEL, area);
        let width = PANEL.0 * scale;
        let height = PANEL.1 * scale;
        unsafe {
            SetWindowPos(
                hwnd,
                std::ptr::null_mut(),
                (x * scale) as i32,
                (y * scale) as i32,
                width as i32,
                height as i32,
                SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
            );
            ShowWindow(hwnd, SW_SHOWNA);
            // Not gpui's own activate_window(): for a window created with
            // `show: false` it re-applies the placement gpui saved at
            // creation, which would undo the position set above. The three
            // calls are what it does besides: foreground, active, focused.
            SetForegroundWindow(hwnd);
            SetActiveWindow(hwnd);
            SetFocus(hwnd);
        }
        self.focus.focus(window);
        self.visible = true;
        self.was_active = false;
        self.hidden_at = None;
        self.log.line("show");
        let _ = self.tx.send(Request::Refresh);
        window.refresh();
    }

    fn hide(&mut self, window: &mut Window) {
        if let Some(hwnd) = hwnd(window) {
            unsafe { ShowWindow(hwnd, SW_HIDE) };
        }
        self.visible = false;
        self.hidden_at = Some(Instant::now());
        self.log.line("hide");
    }

    fn ec_event(&mut self, event: worker::Event, cx: &mut Context<Self>) {
        let finished = matches!(event, worker::Event::Finished(_));
        // the log gets a line whenever the mode-related state changes, not every two seconds
        if let worker::Event::Reading(r) = &event {
            let key = (r.status.fan_mode, r.status.fan_boost, r.limits, r.activated);
            if self.last_key != Some(key) {
                self.last_key = Some(key);
                self.log.line(format!(
                    "reading: mode {} fan boost {} limits {} activated {}",
                    r.status.mode.as_str(),
                    if r.status.fan_boost { "on" } else { "off" },
                    worker::describe_limits(r.limits),
                    if r.activated { "yes" } else { "no" }
                ));
            }
        }
        self.panel.apply(event);
        if finished {
            self.log.line(match &self.panel.message {
                Some(m) => format!("write finished, ok {}: {}", m.ok, m.text),
                None => "write finished".to_string(),
            });
        }
        if let Some(r) = &self.panel.reading {
            let colour = if r.status.fan_boost_active {
                Colour::BOOST
            } else {
                match r.status.mode {
                    OperatingMode::Gaming => Colour::GAMING,
                    OperatingMode::Office => Colour::QUIET,
                    _ => Colour::UNKNOWN,
                }
            };
            if self.icon_colour != Some(colour) {
                match Icon::from_rgba(fan_icon(32, colour), 32, 32) {
                    Ok(icon) => {
                        let _ = self.tray.set_icon(Some(icon));
                        self.icon_colour = Some(colour);
                    }
                    Err(e) => self.log.line(format!("cannot build the tray icon: {e}")),
                }
            }
            let gpu = r
                .gpu
                .as_ref()
                .and_then(|g| g.temp_c)
                .map_or_else(|| "--".to_string(), |t| format!("{t} °C"));
            let _ = self.tray.set_tooltip(Some(format!(
                "uwctl — {} · CPU {} °C · GPU {gpu}",
                r.status.mode.as_str(),
                r.status.cpu_temp_c
            )));
            self.boost_item.set_checked(r.status.fan_boost);
        }
        cx.notify();
    }

    fn menu(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(choice) = id.strip_prefix(MENU_THEME) {
            self.set_theme(ThemeChoice::parse(choice), cx);
            return;
        }
        let action = match id {
            MENU_OFFICE => Some(Action::Mode(Choice::Office)),
            MENU_GAMING => Some(Action::Mode(Choice::Gaming)),
            MENU_BOOST => self.panel.known.boost.map(|on| Action::Boost(!on)),
            MENU_AUTOSTART => {
                self.toggle_autostart();
                return;
            }
            MENU_QUIT => {
                self.log.line("quit from the menu");
                cx.quit();
                return;
            }
            _ => None,
        };
        if let Some(action) = action {
            if let Some(request) = self.panel.request(action) {
                self.send_with(action, request, cx);
            }
        }
    }

    fn set_theme(&mut self, choice: ThemeChoice, cx: &mut Context<Self>) {
        self.settings.theme = choice;
        if let Err(e) = self.settings.save(&self.settings_path) {
            self.log.line(format!("cannot save the settings to {}: {e}", self.settings_path.display()));
        }
        self.apply_theme(choice);
        self.push_theme(cx);
        self.log.line(format!("theme: {} -> {:?}", choice.as_str(), self.theme));
        cx.notify();
    }

    /// Register or remove the logon task. The panel runs elevated, so it
    /// may do that itself.
    fn toggle_autostart(&mut self) {
        let on = !autostart_registered();
        let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("uwctl-tray.exe"));
        let done = if on {
            schtasks(&autostart::create_args(&exe, self.start_mode.as_str(), &self.log_file))
        } else {
            schtasks(&autostart::delete_args())
        };
        if done {
            self.autostart_item.set_checked(on);
        }
        self.log.line(format!("start with Windows: asked {}, {}", if on { "on" } else { "off" }, if done { "done" } else { "schtasks failed" }));
    }

    fn send(&mut self, request: Request, cx: &mut Context<Self>) {
        let action = match request {
            Request::Refresh => Action::Refresh,
            Request::SetMode(mode) => Action::Mode(match mode {
                Mode::Office => Choice::Office,
                Mode::Gaming => Choice::Gaming,
            }),
            Request::Boost(on) => Action::Boost(on),
        };
        self.send_with(action, request, cx);
    }

    fn send_with(&mut self, action: Action, request: Request, cx: &mut Context<Self>) {
        self.log.line(format!("request {request:?}"));
        self.panel.sent(action);
        let _ = self.tx.send(request);
        cx.notify();
    }

    fn act(&mut self, action: Action, cx: &mut Context<Self>) {
        self.log.line(format!("action {action:?}"));
        if let Some(request) = self.panel.request(action) {
            self.send_with(action, request, cx);
        }
    }
}

/// The lock-key announcement window: a pill at the bottom of the screen.
struct OsdView {
    theme: Theme,
    log: Arc<Log>,
    title: &'static str,
    state: &'static str,
    key: Option<LockKey>,
    on: bool,
    /// Raised with every announcement; an older timer must not hide a newer one.
    generation: u64,
    handle: Option<WindowHandle<OsdView>>,
}

impl OsdView {
    fn new(log: Arc<Log>) -> Self {
        Self { theme: Theme::Dark, log, title: "", state: "", key: None, on: false, generation: 0, handle: None }
    }

    /// Show the keys that changed; they stay for [`OSD_FOR`].
    fn announce(&mut self, changes: &[(LockKey, bool)], window: &mut Window, cx: &mut Context<Self>) {
        let Some((key, on)) = changes.last().copied() else { return };
        (self.title, self.state) = locks::announcement(key, on);
        self.key = Some(key);
        self.on = on;
        self.generation = self.generation.wrapping_add(1);
        let generation = self.generation;
        self.log.line(format!("lock key: {} {}", self.title, if on { "on" } else { "off" }));
        let scale = f64::from(window.scale_factor());
        let area = work_area(cx, (f64::INFINITY, f64::INFINITY));
        let x = area.x + (area.w - OSD.0) / 2.0;
        let y = area.y + area.h - OSD.1 - OSD_LIFT;
        if let Some(hwnd) = hwnd(window) {
            unsafe {
                // the same two steps that show the panel, then on top of everything
                SetWindowPos(
                    hwnd,
                    std::ptr::null_mut(),
                    (x * scale) as i32,
                    (y * scale) as i32,
                    (OSD.0 * scale) as i32,
                    (OSD.1 * scale) as i32,
                    SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
                );
                ShowWindow(hwnd, SW_SHOWNA);
                SetWindowPos(
                    hwnd,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
                );
            }
        }
        window.refresh();
        cx.notify();
        let Some(handle) = self.handle else { return };
        cx.spawn(async move |_, cx: &mut AsyncApp| {
            cx.background_executor().timer(OSD_FOR).await;
            let _ = handle.update(cx, |osd, window, _| osd.expire(generation, window));
        })
        .detach();
    }

    fn expire(&mut self, generation: u64, window: &mut Window) {
        if self.generation == generation {
            if let Some(hwnd) = hwnd(window) {
                unsafe { ShowWindow(hwnd, SW_HIDE) };
            }
        }
    }
}

impl Render for OsdView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme::palette(self.theme);
        let accent = self.key.map_or(p.muted, |key| theme::lock_colour(key, self.on, p));
        // sized explicitly, not "full": what the window reports as its size
        // is not trustworthy before it has been shown once
        div()
            .flex()
            .flex_row()
            .items_center()
            .justify_center()
            .gap_2()
            .w(px(OSD.0 as f32))
            .h(px(OSD.1 as f32))
            .bg(rgb(p.bg))
            .border_1()
            .border_color(rgb(p.border))
            .text_sm()
            .text_color(rgb(p.text))
            .font_family("Segoe UI")
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(div().size(px(10.0)).rounded_full().bg(rgb(accent)))
                    .child(div().child(self.title.to_string()))
                    .child(div().text_color(rgb(accent)).child(self.state.to_string())),
            )
    }
}

/// The panel window's Win32 handle.
fn hwnd(window: &Window) -> Option<windows_sys::Win32::Foundation::HWND> {
    match HasWindowHandle::window_handle(window).ok()?.as_raw() {
        RawWindowHandle::Win32(handle) => Some(handle.hwnd.get() as *mut core::ffi::c_void),
        _ => None,
    }
}

/// The screen the point (in points) is on, as a rectangle in points; an
/// infinite point gives the primary screen.
fn work_area(cx: &App, at: (f64, f64)) -> Rect {
    let displays = cx.displays();
    let bounds = |d: &dyn PlatformDisplay| {
        let b = d.bounds();
        Rect {
            x: f64::from(b.origin.x),
            y: f64::from(b.origin.y),
            w: f64::from(b.size.width),
            h: f64::from(b.size.height),
        }
    };
    let contains = |r: &Rect| (r.x..=r.x + r.w).contains(&at.0) && (r.y..=r.y + r.h).contains(&at.1);
    let found = displays.iter().map(|d| bounds(d.as_ref())).find(contains);
    let primary = cx.primary_display().map(|d| bounds(d.as_ref()));
    let fallback = displays.first().map(|d| bounds(d.as_ref()));
    found.or(primary).or(fallback).unwrap_or(Rect { x: 0.0, y: 0.0, w: 1920.0, h: 1080.0 })
}

impl Render for TrayView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme::palette(self.theme);
        let sensors = self.panel.sensors();
        let office = self.panel.mode_button(Choice::Office);
        let gaming = self.panel.mode_button(Choice::Gaming);
        let boost_state = self.panel.boost_button();
        let boost_next = self.panel.known.boost != Some(true);
        // the line at the top takes the colour of what is under way or in place
        let accent = match self.panel.pending {
            Some(Action::Mode(Choice::Office)) => theme::OFFICE,
            Some(Action::Mode(Choice::Gaming)) => theme::GAMING,
            Some(Action::Boost(true)) => theme::BOOST,
            _ if self.panel.known.boost == Some(true) => theme::BOOST,
            _ => match self.panel.current() {
                Some(Choice::Office) => theme::OFFICE,
                Some(Choice::Gaming) => theme::GAMING,
                None => p.muted,
            },
        };
        let footer = self.panel.footer();
        let (busy, message) = (self.panel.busy.clone(), self.panel.message.clone());
        let status = match (busy, &message) {
            (Some(step), _) => (format!("working: {step}"), p.muted),
            (None, Some(m)) => (m.text.clone(), if m.ok { p.text } else { theme::BOOST }),
            (None, None) => (footer, p.muted),
        };

        div()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                this.log.line(format!("key {}", event.keystroke.key));
                if event.keystroke.key == "escape" {
                    this.hide(window);
                    cx.notify();
                }
            }))
            .on_mouse_down(GpuiMouseButton::Left, cx.listener(|this, event: &MouseDownEvent, _, _| {
                this.log.line(format!("mouse down at {},{}", f32::from(event.position.x), f32::from(event.position.y)));
            }))
            .on_mouse_up(GpuiMouseButton::Left, cx.listener(|this, event: &MouseUpEvent, _, _| {
                this.log.line(format!("mouse up at {},{}", f32::from(event.position.x), f32::from(event.position.y)));
            }))
            .flex()
            .flex_col()
            .size_full()
            .bg(rgba((p.bg << 8) | 0xFF))
            .text_color(rgba((p.text << 8) | 0xFF))
            .font_family("Segoe UI")
            .text_sm()
            .child(div().h(px(3.0)).w_full().flex_shrink_0().bg(rgba((accent << 8) | 0xFF)))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .p_4()
                    .child(sensor_row("CPU", &sensors[0], p))
                    .child(sensor_row("GPU", &sensors[1], p))
                    .child(
                        div().flex().flex_row().gap_2().items_center().child(
                            div().flex().flex_row().gap_2().flex_1().items_center()
                                .child(button("Office", theme::button_colours(p, theme::OFFICE, office), cx.listener(|this, _, _, cx| {
                                    this.act(Action::Mode(Choice::Office), cx);
                                })))
                                .child(button("Gaming", theme::button_colours(p, theme::GAMING, gaming), cx.listener(|this, _, _, cx| {
                                    this.act(Action::Mode(Choice::Gaming), cx);
                                }))),
                        )
                        .child(button("Fan boost", theme::button_colours(p, theme::BOOST, boost_state), cx.listener(move |this, _, _, cx| {
                            this.act(Action::Boost(boost_next), cx);
                        }))),
                    )
                    .child(div().text_xs().truncate().text_color(rgba((status.1 << 8) | 0xFF)).child(status.0)),
            )
    }
}

fn sensor_row(label: &'static str, sensor: &uwctl_tray::panel::Sensor, p: Palette) -> impl IntoElement {
    let temp = sensor.temp.trim_end_matches(" °C").parse::<u8>().ok();
    let temp_colour = temp.map_or(p.muted, |t| theme::temperature_colour(t, p));
    div()
        .flex()
        .flex_row()
        .items_baseline()
        .gap_3()
        .child(div().w(px(34.0)).text_xs().text_color(rgba((p.muted << 8) | 0xFF)).child(label))
        .child(div().min_w(px(78.0)).text_xl().text_color(rgba((temp_colour << 8) | 0xFF)).child(sensor.temp.clone()))
        .child(div().text_xs().text_color(rgba((p.muted << 8) | 0xFF)).child(sensor.fan.clone()))
}

/// A pill whose look follows its state.
fn button(
    label: &'static str,
    colours: ButtonColours,
    click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    div()
        .id(label)
        .flex_1()
        .flex()
        .justify_center()
        .items_center()
        .py_1()
        .px_2()
        .rounded_md()
        .cursor_pointer()
        .bg(rgba(colours.fill))
        .hover(|s| s.bg(rgba(colours.fill_hover)))
        .text_color(rgba(colours.text))
        .when(colours.border.is_some(), |d| {
            d.border_1().border_color(rgba(colours.border.unwrap_or_default()))
        })
        .child(label)
        .on_click(click)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_log_file_defaults_to_local_app_data() {
        assert_eq!(log_path(Some(Path::new(r"E:\x.log"))), PathBuf::from(r"E:\x.log"));
        let default = log_path(None);
        assert!(
            default.ends_with("uwctl/tray.log") || default.ends_with("uwctl\\tray.log") || default == Path::new("uwctl-tray.log"),
            "{default:?}"
        );
    }

    #[test]
    fn the_menu_names_are_distinct() {
        let names = [MENU_OFFICE, MENU_GAMING, MENU_BOOST, MENU_AUTOSTART, MENU_QUIT];
        for (i, a) in names.iter().enumerate() {
            assert!(!names[..i].contains(a));
            assert!(!a.starts_with(MENU_THEME));
        }
    }

    #[test]
    fn the_theme_menu_ids_carry_their_choice() {
        for choice in ThemeChoice::ALL {
            let id = format!("{MENU_THEME}{}", choice.as_str());
            assert_eq!(ThemeChoice::parse(id.strip_prefix(MENU_THEME).unwrap_or("")), choice);
        }
    }
}
