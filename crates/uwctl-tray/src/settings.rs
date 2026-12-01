//! What the user chose and expects to find again: a few `key = value`
//! lines in a file next to the log.

use std::path::Path;

use crate::theme::ThemeChoice;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Settings {
    pub theme: ThemeChoice,
}

impl Settings {
    pub const DEFAULT: Self = Self { theme: ThemeChoice::System };

    /// Unknown keys and lines without `=` are ignored, so a file written by
    /// a newer version still loads.
    #[must_use]
    pub fn parse(text: &str) -> Self {
        let mut settings = Self::DEFAULT;
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else { continue };
            if key.trim() == "theme" {
                settings.theme = ThemeChoice::parse(value);
            }
        }
        settings
    }

    /// A missing or unreadable file gives the defaults.
    #[must_use]
    pub fn load(path: &Path) -> Self {
        std::fs::read_to_string(path).map(|text| Self::parse(&text)).unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(path, self.to_text())
    }

    #[must_use]
    pub fn to_text(&self) -> String {
        format!("theme = {}\n", self.theme.as_str())
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self::DEFAULT
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_round_trips_and_garbage_is_ignored() {
        let text = "# written by uwctl-tray\ntheme = light\nsomething else\n= x\n colour = blue\n";
        assert_eq!(Settings::parse(text), Settings { theme: ThemeChoice::Light });
        assert_eq!(Settings::parse(""), Settings::DEFAULT);
        let again = Settings::parse(&Settings { theme: ThemeChoice::Dark }.to_text());
        assert_eq!(again.theme, ThemeChoice::Dark);
    }

    #[test]
    fn saving_creates_the_directory_and_loading_a_missing_file_gives_the_defaults() {
        let dir = std::env::temp_dir().join(format!("uwctl-settings-test-{}", std::process::id()));
        let path = dir.join("a").join("settings.ini");
        assert_eq!(Settings::load(&path), Settings::DEFAULT);
        Settings { theme: ThemeChoice::Dark }.save(&path).unwrap();
        assert_eq!(Settings::load(&path).theme, ThemeChoice::Dark);
        std::fs::remove_dir_all(&dir).ok();
    }
}
