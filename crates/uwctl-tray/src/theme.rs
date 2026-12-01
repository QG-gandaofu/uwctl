//! The panel's colours: two themes and one accent per state. Office is
//! blue, Gaming orange, Fan Boost red; everything else is neutral.

use crate::panel::ButtonState;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Theme {
    Dark,
    Light,
}

/// What the user asked for; `System` follows the Windows app theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThemeChoice {
    Dark,
    Light,
    #[default]
    System,
}

impl ThemeChoice {
    pub const ALL: [Self; 3] = [Self::Dark, Self::Light, Self::System];

    /// `dark`, `light` or `system`; an empty or unknown text is `System`.
    #[must_use]
    pub fn parse(text: &str) -> Self {
        match text.trim().to_ascii_lowercase().as_str() {
            "dark" => Self::Dark,
            "light" => Self::Light,
            _ => Self::System,
        }
    }

    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Dark => "dark",
            Self::Light => "light",
            Self::System => "system",
        }
    }

    /// What the menu calls it.
    #[must_use]
    pub fn title(self) -> &'static str {
        match self {
            Self::Dark => "Dark",
            Self::Light => "Light",
            Self::System => "Follow system",
        }
    }

    #[must_use]
    pub fn resolve(self, system_is_dark: bool) -> Theme {
        match self {
            Self::Dark => Theme::Dark,
            Self::Light => Theme::Light,
            Self::System if system_is_dark => Theme::Dark,
            Self::System => Theme::Light,
        }
    }
}

/// The neutral colours of one theme, `0xRRGGBB`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    /// The panel's background.
    pub bg: u32,
    /// A button that is off.
    pub surface: u32,
    pub surface_hover: u32,
    pub text: u32,
    /// Labels, units, the status line.
    pub muted: u32,
    pub border: u32,
}

#[must_use]
pub fn palette(theme: Theme) -> Palette {
    match theme {
        Theme::Dark => Palette {
            bg: 0x1C_1D_22,
            surface: 0x2C_2D_33,
            surface_hover: 0x3A_3B_42,
            text: 0xE8_E8_EA,
            muted: 0x9A_9A_A2,
            border: 0x30_31_3A,
        },
        Theme::Light => Palette {
            bg: 0xF4_F5_F7,
            surface: 0xFF_FF_FF,
            surface_hover: 0xE6_E8_ED,
            text: 0x1C_1D_22,
            muted: 0x63_66_70,
            border: 0xD5_D8_DE,
        },
    }
}

pub const OFFICE: u32 = 0x3A_8F_E6;
pub const GAMING: u32 = 0xF2_8C_28;
pub const BOOST: u32 = 0xE5_48_4D;

/// Text on a filled accent: dark on the light orange, white on the others.
#[must_use]
pub fn on_accent(accent: u32) -> u32 {
    if accent == GAMING { 0x1C_1D_22 } else { 0xFF_FF_FF }
}

/// An accent with transparency, as `0xRRGGBBAA`.
#[must_use]
pub fn tint(accent: u32, alpha: u8) -> u32 {
    (accent << 8) | u32::from(alpha)
}

/// The colours of a button in one state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ButtonColours {
    pub fill: u32,
    pub fill_hover: u32,
    pub text: u32,
    /// A line around the button while its write is under way.
    pub border: Option<u32>,
}

#[must_use]
pub fn button_colours(p: Palette, accent: u32, state: ButtonState) -> ButtonColours {
    match state {
        ButtonState::On => ButtonColours {
            fill: (accent << 8) | 0xFF,
            fill_hover: (lighten(accent) << 8) | 0xFF,
            text: (on_accent(accent) << 8) | 0xFF,
            border: None,
        },
        ButtonState::Pending => ButtonColours {
            fill: tint(accent, 0x3A),
            fill_hover: tint(accent, 0x55),
            text: (accent << 8) | 0xFF,
            border: Some((accent << 8) | 0xFF),
        },
        ButtonState::Off => ButtonColours {
            fill: (p.surface << 8) | 0xFF,
            fill_hover: (p.surface_hover << 8) | 0xFF,
            text: (p.text << 8) | 0xFF,
            border: None,
        },
    }
}

/// One step towards white, for the hover of a filled accent.
fn lighten(colour: u32) -> u32 {
    let mix = |shift: u32| (colour >> shift) & 0xFF;
    let towards_white = |c: u32| (c + 0xFF) / 2;
    (towards_white(mix(16)) << 16) | (towards_white(mix(8)) << 8) | towards_white(mix(0))
}

/// A temperature's colour: red from 90 °C, orange from 80 °C.
#[must_use]
pub fn temperature_colour(temp_c: u8, p: Palette) -> u32 {
    if temp_c >= 90 {
        BOOST
    } else if temp_c >= 80 {
        GAMING
    } else {
        p.text
    }
}

/// The colour of a lock key's announcement: red for Caps Lock on (the
/// classic surprise), orange for Insert on, blue for the other locks on,
/// muted when off.
#[must_use]
pub fn lock_colour(key: crate::locks::LockKey, on: bool, p: Palette) -> u32 {
    use crate::locks::LockKey;
    match (key, on) {
        (LockKey::Caps, true) => BOOST,
        (LockKey::Insert, true) => GAMING,
        (_, true) => OFFICE,
        (_, false) => p.muted,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_choice_round_trips_and_falls_back_to_system() {
        for c in ThemeChoice::ALL {
            assert_eq!(ThemeChoice::parse(c.as_str()), c);
        }
        assert_eq!(ThemeChoice::parse("  DARK "), ThemeChoice::Dark);
        assert_eq!(ThemeChoice::parse("nope"), ThemeChoice::System);
        assert_eq!(ThemeChoice::parse(""), ThemeChoice::System);
        assert_eq!(ThemeChoice::default(), ThemeChoice::System);
    }

    #[test]
    fn system_follows_windows_and_the_others_do_not() {
        assert_eq!(ThemeChoice::System.resolve(true), Theme::Dark);
        assert_eq!(ThemeChoice::System.resolve(false), Theme::Light);
        assert_eq!(ThemeChoice::Dark.resolve(false), Theme::Dark);
        assert_eq!(ThemeChoice::Light.resolve(true), Theme::Light);
    }

    #[test]
    fn light_is_light_dark_is_dark() {
        assert!(palette(Theme::Light).bg > 0x80_00_00);
        assert!(palette(Theme::Dark).bg < 0x40_00_00);
        assert!(palette(Theme::Light).text < palette(Theme::Light).bg);
        assert!(palette(Theme::Dark).text > palette(Theme::Dark).bg);
    }

    #[test]
    fn buttons_take_the_accent_when_on_and_a_tint_when_pending() {
        let p = palette(Theme::Dark);
        let on = button_colours(p, OFFICE, ButtonState::On);
        assert_eq!(on.fill, 0x3A_8F_E6_FF);
        assert_eq!(on.text, 0xFF_FF_FF_FF, "white on blue");
        assert_eq!(on.border, None);
        let pending = button_colours(p, GAMING, ButtonState::Pending);
        assert_eq!(pending.fill, 0xF2_8C_28_3A);
        assert_eq!(pending.text, 0xF2_8C_28_FF);
        assert_eq!(pending.border, Some(0xF2_8C_28_FF));
        let off = button_colours(p, GAMING, ButtonState::Off);
        assert_eq!(off.fill, 0x2C_2D_33_FF);
        assert_eq!(off.text, 0xE8_E8_EA_FF);
        assert_eq!(button_colours(p, GAMING, ButtonState::On).text >> 8, 0x1C_1D_22, "dark on orange");
        assert!(lighten(GAMING) > GAMING);
    }

    #[test]
    fn hot_temperatures_are_coloured() {
        let p = palette(Theme::Light);
        assert_eq!(temperature_colour(60, p), p.text);
        assert_eq!(temperature_colour(80, p), GAMING);
        assert_eq!(temperature_colour(92, p), BOOST);
    }

    #[test]
    fn lock_announcements_warn_about_caps_lock() {
        use crate::locks::LockKey;
        let p = palette(Theme::Light);
        assert_eq!(lock_colour(LockKey::Caps, true, p), BOOST);
        assert_eq!(lock_colour(LockKey::Insert, true, p), GAMING);
        assert_eq!(lock_colour(LockKey::Num, true, p), OFFICE);
        assert_eq!(lock_colour(LockKey::Caps, false, p), p.muted);
    }
}
