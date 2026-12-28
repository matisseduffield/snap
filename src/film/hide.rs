//! What must not be seen on a recording. A shot is over in a moment, but here windows also move, open and close.

use crate::marks::Box2;
use std::{collections::VecDeque, time::Duration};

/// Windows takes about this long to let one appear or go, and it can be seen on the way.
const FADES: Duration = Duration::from_millis(500);

/// What was found out about such windows at one moment.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    /// Each one that's there, and where.
    pub windows: Vec<(isize, Box2)>,
    /// The parts of them that can be seen.
    pub parts: Vec<Box2>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Cover {
    /// Everything but these parts may be shown.
    Parts(Vec<Box2>),
    /// This moment may not be shown at all.
    All,
}

#[derive(Default)]
pub struct Hiding {
    seen: VecDeque<(Duration, Found)>,
    /// When one came or went.
    changed: Option<Duration>,
}

impl Hiding {
    /// Nothing for `found` means that it couldn't be found out.
    pub fn look(&mut self, now: Duration, found: Option<Found>) -> Cover {
        let Some(found) = found else {
            self.changed = Some(now);
            return Cover::All;
        };
        let ids = |found: &Found| found.windows.iter().map(|(id, _)| *id).collect::<std::collections::BTreeSet<_>>();
        if self.seen.back().is_some_and(|(_, before)| ids(before) != ids(&found)) {
            self.changed = Some(now);
        }
        // The picture may be a little older than the list, so what was so a moment ago still counts.
        while self.seen.len() > 1 && self.seen.front().is_some_and(|(then, _)| now.saturating_sub(*then) > FADES) {
            self.seen.pop_front();
        }
        self.seen.push_back((now, found));
        if self.changed.is_some_and(|then| now.saturating_sub(then) < FADES) {
            return Cover::All;
        }
        let mut parts: Vec<Box2> = Vec::new();
        let mut add = |part: Box2| {
            if !part.is_empty() && !parts.contains(&part) {
                parts.push(part);
            }
        };
        for (_, found) in &self.seen {
            found.parts.iter().for_each(|part| add(*part));
        }
        // One that moves is somewhere between where it was and where it is.
        for (id, now) in &self.seen[self.seen.len() - 1].1.windows {
            let was = self.seen.iter().flat_map(|(_, found)| &found.windows).filter(|(other, _)| other == id);
            let whole = was.fold(*now, |a, (_, b)| Box2::new(a.left.min(b.left), a.top.min(b.top), a.right.max(b.right), a.bottom.max(b.bottom)));
            if whole != *now {
                add(whole);
            }
        }
        Cover::Parts(parts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }

    fn found(all: &[(isize, i32)]) -> Option<Found> {
        let windows: Vec<_> = all.iter().map(|(id, x)| (*id, Box2::new(*x, 0, x + 10, 10))).collect();
        Some(Found { parts: windows.iter().map(|(_, area)| *area).collect(), windows })
    }

    #[test]
    fn a_password_window_that_stays_is_covered_and_nothing_else() {
        let mut hiding = Hiding::default();
        assert_eq!(hiding.look(at(0), found(&[(1, 5)])), Cover::Parts(vec![Box2::new(5, 0, 15, 10)]));
        assert_eq!(hiding.look(at(16), found(&[(1, 5)])), Cover::Parts(vec![Box2::new(5, 0, 15, 10)]));
        assert_eq!(Hiding::default().look(at(0), found(&[])), Cover::Parts(vec![]));
    }

    #[test]
    fn nothing_is_shown_while_one_comes_or_goes_or_when_it_cant_be_told() {
        let mut hiding = Hiding::default();
        assert!(matches!(hiding.look(at(0), found(&[])), Cover::Parts(_)));
        assert_eq!(hiding.look(at(100), found(&[(1, 5)])), Cover::All);
        assert_eq!(hiding.look(at(590), found(&[(1, 5)])), Cover::All);
        assert!(matches!(hiding.look(at(610), found(&[(1, 5)])), Cover::Parts(_)));
        assert_eq!(hiding.look(at(700), found(&[])), Cover::All);
        assert_eq!(hiding.look(at(1300), found(&[])), Cover::Parts(vec![]));
        assert_eq!(hiding.look(at(1400), None), Cover::All);
        assert_eq!(hiding.look(at(1416), found(&[])), Cover::All);
    }

    #[test]
    fn one_that_moves_is_covered_all_the_way() {
        let mut hiding = Hiding::default();
        hiding.look(at(0), found(&[(1, 0)]));
        let Cover::Parts(parts) = hiding.look(at(16), found(&[(1, 100)])) else { panic!() };
        assert!((0..110).all(|x| parts.iter().any(|part| part.holds(x, 5))));
        let Cover::Parts(parts) = hiding.look(at(2000), found(&[(1, 100)])) else { panic!() };
        assert!(parts.iter().all(|part| !part.holds(50, 5)));
    }
}
