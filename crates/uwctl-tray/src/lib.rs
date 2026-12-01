//! The tray application, split so that everything that needs a window
//! toolkit stays in the binary: [`worker`] is the EC thread, [`panel`] what
//! the panel shows, [`theme`] its colours, [`place`] where it opens,
//! [`icon`] the tray icon, [`locks`] the lock-key announcements,
//! [`autostart`] the logon task, [`settings`] what the user chose, [`log`]
//! its log file.

pub mod autostart;
pub mod icon;
pub mod locks;
pub mod log;
pub mod panel;
pub mod place;
pub mod settings;
pub mod theme;
pub mod worker;
