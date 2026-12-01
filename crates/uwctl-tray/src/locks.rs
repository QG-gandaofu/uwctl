//! The lock keys the panel announces: which ones, their names, and what
//! changed between two looks at the keyboard.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LockKey {
    Caps,
    Num,
    Scroll,
    Insert,
}

impl LockKey {
    pub const ALL: [Self; 4] = [Self::Caps, Self::Num, Self::Scroll, Self::Insert];

    /// The Win32 virtual-key code whose toggle state is the lock.
    #[must_use]
    pub fn vk(self) -> i32 {
        match self {
            Self::Caps => 0x14,
            Self::Num => 0x90,
            Self::Scroll => 0x91,
            Self::Insert => 0x2D,
        }
    }

    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Caps => "Caps Lock",
            Self::Num => "Num Lock",
            Self::Scroll => "Scroll Lock",
            Self::Insert => "Insert",
        }
    }
}

/// The toggle state of every [`LockKey`], in the order of [`LockKey::ALL`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LockStates([bool; LockKey::ALL.len()]);

impl LockStates {
    #[must_use]
    pub fn get(self, key: LockKey) -> bool {
        self.0[Self::index(key)]
    }

    pub fn set(&mut self, key: LockKey, on: bool) {
        self.0[Self::index(key)] = on;
    }

    /// The keys whose state differs, with their state in `self`.
    #[must_use]
    pub fn changes_from(self, previous: Self) -> Vec<(LockKey, bool)> {
        LockKey::ALL
            .iter()
            .copied()
            .filter(|key| self.get(*key) != previous.get(*key))
            .map(|key| (key, self.get(key)))
            .collect()
    }

    fn index(key: LockKey) -> usize {
        LockKey::ALL.iter().position(|k| *k == key).expect("every LockKey is in ALL")
    }
}

/// The two lines of the announcement for a key: its name and the state.
#[must_use]
pub fn announcement(key: LockKey, on: bool) -> (&'static str, &'static str) {
    (key.name(), if on { "On" } else { "Off" })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_has_a_code_and_a_name() {
        let codes: Vec<i32> = LockKey::ALL.iter().map(|k| k.vk()).collect();
        for (i, code) in codes.iter().enumerate() {
            assert!(!codes[..i].contains(code), "virtual-key codes must differ");
            assert!(!LockKey::ALL[i].name().is_empty());
        }
        assert_eq!(LockKey::Caps.vk(), 0x14);
        assert_eq!(LockKey::Num.vk(), 0x90);
    }

    #[test]
    fn changes_list_only_what_moved() {
        let mut before = LockStates::default();
        let mut after = before;
        assert!(after.changes_from(before).is_empty());
        after.set(LockKey::Caps, true);
        after.set(LockKey::Num, true);
        assert_eq!(after.changes_from(before), vec![(LockKey::Caps, true), (LockKey::Num, true)]);
        before.set(LockKey::Num, true);
        assert_eq!(after.changes_from(before), vec![(LockKey::Caps, true)]);
        assert!(after.changes_from(after).is_empty());
        before.set(LockKey::Caps, true);
        after.set(LockKey::Caps, false);
        assert_eq!(after.changes_from(before), vec![(LockKey::Caps, false)]);
    }

    #[test]
    fn the_announcement_names_the_key_and_the_state() {
        assert_eq!(announcement(LockKey::Caps, true), ("Caps Lock", "On"));
        assert_eq!(announcement(LockKey::Insert, false), ("Insert", "Off"));
    }
}
