//! The time of a recording: it stands still during a pause. Every moment here is counted from when the PC started.

use std::time::Duration;

/// Somebody asks for the time many times a second. If nobody did for so long, the PC slept.
const SLEPT: Duration = Duration::from_secs(5);

#[derive(Clone, Debug, Default)]
pub struct Clock {
    start: Option<Duration>,
    /// When somebody last asked for the time.
    seen: Duration,
    /// When each pause began and ended. Only the last can be without an end.
    pauses: Vec<(Duration, Option<Duration>)>,
    end: Option<Duration>,
}

impl Clock {
    pub fn start(&mut self, now: Duration) {
        (self.start, self.seen) = (Some(now), now);
    }

    /// Has to be called with the time it is, before anything else is asked about it. Whoever comes first after the PC slept leaves that
    /// out, or some would count it and others not.
    pub fn look(&mut self, now: Duration) {
        if self.start.is_some() && self.end.is_none() && now.saturating_sub(self.seen) > SLEPT {
            self.leave_out(self.seen, now);
        }
        self.seen = self.seen.max(now);
    }

    /// How long the recording is right now.
    pub fn so_far(&mut self, now: Duration) -> Duration {
        self.look(now);
        self.long(now)
    }

    pub fn end(&mut self, now: Duration) {
        self.look(now);
        self.end.get_or_insert(now);
    }

    pub fn pause(&mut self, on: bool, now: Duration) {
        self.look(now);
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
    fn leave_out(&mut self, from: Duration, to: Duration) {
        self.seen = self.seen.max(to);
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
    fn whoever_wakes_up_first_leaves_the_sleep_out() {
        const HOURS: u64 = 8 * 3_600_000;
        let awake = || {
            let mut clock = Clock::default();
            clock.start(ms(0));
            (0..=100).for_each(|at| _ = clock.so_far(ms(at * 10)));
            clock
        };
        // The one that listens, the one that looks, somebody who pauses or stops it.
        let mut clock = awake();
        assert_eq!(clock.so_far(ms(HOURS)), ms(1000));
        assert_eq!((clock.so_far(ms(HOURS + 20)), clock.at(ms(HOURS + 10))), (ms(1020), Some(ms(1010))));
        let mut clock = awake();
        clock.pause(true, ms(HOURS));
        assert_eq!(clock.so_far(ms(2 * HOURS)), ms(1000));
        clock.pause(false, ms(3 * HOURS));
        assert_eq!(clock.so_far(ms(3 * HOURS + 50)), ms(1050));
        let mut clock = awake();
        clock.end(ms(HOURS));
        assert_eq!(clock.so_far(ms(2 * HOURS)), ms(1000));
        // One that takes its time isn't asleep.
        assert_eq!(awake().so_far(ms(5900)), ms(5900));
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
