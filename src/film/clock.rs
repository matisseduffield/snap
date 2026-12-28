//! The time of a recording: it stands still during a pause. Every moment here is counted from when the PC started.

use std::time::Duration;

#[derive(Clone, Debug, Default)]
pub struct Clock {
    start: Option<Duration>,
    /// When each pause began and ended. Only the last can be without an end.
    pauses: Vec<(Duration, Option<Duration>)>,
    end: Option<Duration>,
}

impl Clock {
    pub fn start(&mut self, now: Duration) {
        self.start = Some(now);
    }

    pub fn end(&mut self, now: Duration) {
        self.end.get_or_insert(now);
    }

    pub fn pause(&mut self, on: bool, now: Duration) {
        match (on, self.pauses.last_mut()) {
            (true, Some((_, None))) => {}
            (true, _) => self.pauses.push((now, None)),
            (false, Some((_, end @ None))) => *end = Some(now),
            _ => {}
        }
    }

    pub fn paused(&self) -> bool {
        matches!(self.pauses.last(), Some((_, None)))
    }

    /// Leaves out a time that's already over, such as when the PC slept.
    pub fn leave_out(&mut self, from: Duration, to: Duration) {
        if !self.paused() && from < to {
            self.pauses.push((from, Some(to)));
        }
    }

    /// How long the recording was at that moment.
    pub fn long(&self, now: Duration) -> Duration {
        let Some(start) = self.start else { return Duration::ZERO };
        let now = self.end.map_or(now, |end| end.min(now));
        let out: Duration = self.pauses.iter().map(|(from, to)| to.unwrap_or(now).min(now).saturating_sub((*from).max(start))).sum();
        now.saturating_sub(start).saturating_sub(out)
    }

    /// The same, but nothing for a moment that isn't part of it.
    pub fn at(&self, then: Duration) -> Option<Duration> {
        let inside = self.start.is_some_and(|start| then >= start) && self.end.is_none_or(|end| then <= end);
        let paused = self.pauses.iter().any(|(from, to)| then >= *from && to.is_none_or(|to| then < to));
        (inside && !paused).then(|| self.long(then))
    }
}

/// Where the frame with this number belongs.
pub fn place(number: u64, rate: u32) -> Duration {
    Duration::from_nanos((u128::from(number) * 1_000_000_000).div_ceil(u128::from(rate.max(1))) as u64)
}

/// The number of the frame that belongs at this moment.
pub fn number(at: Duration, rate: u32) -> u64 {
    (at.as_nanos() * u128::from(rate) / 1_000_000_000) as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }

    #[test]
    fn a_pause_is_left_out_of_the_time() {
        let mut clock = Clock::default();
        assert_eq!((clock.long(ms(5)), clock.at(ms(5))), (ms(0), None));
        clock.start(ms(1000));
        clock.pause(true, ms(1500));
        clock.pause(true, ms(1600));
        assert!(clock.paused());
        assert_eq!((clock.long(ms(1900)), clock.at(ms(1900))), (ms(500), None));
        clock.pause(false, ms(2000));
        clock.pause(false, ms(2100));
        assert_eq!((clock.long(ms(2250)), clock.at(ms(2250))), (ms(750), Some(ms(750))));
        // What was heard before the pause still finds its place after it.
        assert_eq!((clock.at(ms(1400)), clock.at(ms(900))), (Some(ms(400)), None));
        clock.end(ms(3000));
        clock.end(ms(4000));
        assert_eq!((clock.long(ms(9000)), clock.at(ms(3001))), (ms(1500), None));
    }

    #[test]
    fn a_time_the_pc_slept_through_is_left_out() {
        let mut clock = Clock::default();
        clock.start(ms(0));
        clock.leave_out(ms(100), ms(90_100));
        assert_eq!(clock.long(ms(90_200)), ms(200));
        clock.pause(true, ms(90_300));
        clock.leave_out(ms(90_300), ms(99_000));
        assert_eq!(clock.long(ms(99_000)), ms(300));
    }

    #[test]
    fn every_frame_is_found_where_it_was_put() {
        for rate in [1, 10, 24, 30, 60, 144] {
            for at in (0..5000).chain(50_000_000..50_000_100) {
                assert_eq!(number(place(at, rate), rate), at);
            }
        }
        assert_eq!((place(60, 60), place(1, 50)), (ms(1000), ms(20)));
    }
}
