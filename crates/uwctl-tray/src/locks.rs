//! The lock keys the panel announces: which ones, their names, what
//! changed between two looks at the keyboard, and how to tell a real
//! change from one that is undone at once.

use std::time::{Duration, Instant};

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

/// Reports a change of the lock keys only once it has lasted: a key that is
/// remapped (PowerToys Keyboard Manager and the like) toggles its lock
/// twice per press, on the press and again on the release, a few tens of
/// milliseconds apart. The lock ends up as it was, and that is no change.
#[derive(Debug)]
pub struct Settler {
    /// The state everything is in accord with.
    settled: LockStates,
    /// A state different from `settled`, and since when it has been seen.
    candidate: Option<(LockStates, Instant)>,
    settle: Duration,
}

impl Settler {
    #[must_use]
    pub fn new(settle: Duration) -> Self {
        Self { settled: LockStates::default(), candidate: None, settle }
    }

    /// The state at the first look: nothing is announced for it.
    pub fn start(&mut self, now: LockStates) {
        self.settled = now;
        self.candidate = None;
    }

    /// A look at the keys, taken at `at`. Returns the keys whose state has
    /// been different from the settled state for at least `settle`, and
    /// takes that state as the new settled one.
    pub fn observe(&mut self, now: LockStates, at: Instant) -> Option<Vec<(LockKey, bool)>> {
        if now == self.settled {
            self.candidate = None;
            return None;
        }
        match self.candidate {
            Some((state, since)) if state == now => {
                if at.saturating_duration_since(since) < self.settle {
                    return None;
                }
                let changes = now.changes_from(self.settled);
                self.settled = now;
                self.candidate = None;
                Some(changes)
            }
            _ => {
                self.candidate = Some((now, at));
                None
            }
        }
    }

    /// The state the next change is measured from.
    #[must_use]
    pub fn settled(&self) -> LockStates {
        self.settled
    }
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

    #[test]
    fn a_change_is_announced_once_it_has_lasted() {
        let mut s = Settler::new(Duration::from_millis(350));
        let t0 = Instant::now();
        s.start(LockStates::default());
        let mut on = LockStates::default();
        on.set(LockKey::Caps, true);
        assert_eq!(s.observe(on, t0), None, "the first look only starts the wait");
        assert_eq!(s.observe(on, t0 + Duration::from_millis(150)), None, "not yet");
        assert_eq!(s.observe(on, t0 + Duration::from_millis(300)), None, "still not");
        assert_eq!(s.observe(on, t0 + Duration::from_millis(351)), Some(vec![(LockKey::Caps, true)]));
        assert_eq!(s.settled(), on, "the new state is the reference now");
        assert_eq!(s.observe(on, t0 + Duration::from_secs(2)), None, "and not announced again");
        let mut off = on;
        off.set(LockKey::Caps, false);
        assert_eq!(s.observe(off, t0 + Duration::from_secs(3)), None);
        assert_eq!(s.observe(off, t0 + Duration::from_millis(3_400)), Some(vec![(LockKey::Caps, false)]));
    }

    #[test]
    fn a_toggle_that_is_undone_at_once_is_no_change() {
        // what a remapped key does: the lock goes on at the press and off at the release
        let mut s = Settler::new(Duration::from_millis(350));
        let t0 = Instant::now();
        let off = LockStates::default();
        let mut on = off;
        on.set(LockKey::Num, true);
        s.start(off);
        for (i, state) in [on, off, on, off, on, off].into_iter().enumerate() {
            assert_eq!(s.observe(state, t0 + Duration::from_millis(150 * (i as u64 + 1))), None, "look {i}");
        }
        assert_eq!(s.settled(), off);
        // and the next real change is still measured from the settled state
        let mut caps = off;
        caps.set(LockKey::Caps, true);
        assert_eq!(s.observe(caps, t0 + Duration::from_millis(2_000)), None);
        assert_eq!(s.observe(caps, t0 + Duration::from_millis(2_400)), Some(vec![(LockKey::Caps, true)]));
    }

    #[test]
    fn a_change_while_another_is_pending_starts_the_wait_over() {
        let mut s = Settler::new(Duration::from_millis(350));
        let t0 = Instant::now();
        s.start(LockStates::default());
        let mut caps = LockStates::default();
        caps.set(LockKey::Caps, true);
        let mut both = caps;
        both.set(LockKey::Num, true);
        assert_eq!(s.observe(caps, t0), None);
        assert_eq!(s.observe(both, t0 + Duration::from_millis(200)), None, "a different state: the wait starts again");
        assert_eq!(s.observe(both, t0 + Duration::from_millis(520)), None, "only 320 ms in");
        assert_eq!(s.observe(both, t0 + Duration::from_millis(560)), Some(vec![(LockKey::Caps, true), (LockKey::Num, true)]));
    }
}
