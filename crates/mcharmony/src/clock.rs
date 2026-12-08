//! The computer's time of day, which the clock on the remote's screen shows.
//!
//! The remote's own clock is a state of the remote, not of its configuration, so the window shows
//! the computer's local time. A background thread sends it once at start and then at the start of
//! every minute.

use std::fmt;
use std::thread;
use std::time::Duration;

use chrono::{Local, Timelike};
use iced::futures::Stream;
use iced::futures::channel::mpsc::UnboundedSender;

use crate::thread_stream;

/// One minute, the step of the clock.
const MINUTE: Duration = Duration::from_secs(60);

/// A time of day to the minute, as the clock shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClockTime {
    /// The hour, from 0 to 23.
    pub hour: u32,
    /// The minute, from 0 to 59.
    pub minute: u32,
}

impl ClockTime {
    /// Returns the computer's local time of day.
    #[must_use]
    pub fn now() -> Self {
        let now = Local::now();
        Self {
            hour: now.hour(),
            minute: now.minute(),
        }
    }
}

impl fmt::Display for ClockTime {
    /// Writes the time with 24 hours and two digits each, such as `07:05`.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{:02}:{:02}", self.hour, self.minute)
    }
}

/// Starts the clock thread and returns the stream of the times it sends: the time at once, and the
/// new time at the start of every minute. The thread ends at its first send after the stream is
/// dropped, so within a minute.
pub fn ticks() -> impl Stream<Item = ClockTime> {
    thread_stream::spawn(tick)
}

/// Sends the time to `sender`, then sleeps until the next minute starts, until the receiving side
/// is gone.
fn tick(sender: &UnboundedSender<ClockTime>) {
    while sender.unbounded_send(ClockTime::now()).is_ok() {
        let now = Local::now();
        thread::sleep(until_next_minute(now.second(), now.nanosecond()));
    }
}

/// Returns how long it is from `second` and `nanosecond` within a minute until the next minute
/// starts. A leap second, which chrono gives as a second of 59 with more than a second of
/// nanoseconds, gives no wait at all.
fn until_next_minute(second: u32, nanosecond: u32) -> Duration {
    let elapsed =
        Duration::from_secs(u64::from(second)) + Duration::from_nanos(u64::from(nanosecond));
    MINUTE.saturating_sub(elapsed)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Half a second in nanoseconds.
    const HALF_SECOND_NANOS: u32 = 500_000_000;

    /// Nanoseconds half a second into a leap second, as chrono gives them: more than a second.
    const LEAP_SECOND_NANOS: u32 = 1_500_000_000;

    /// The clock writes hours and minutes with two digits each.
    #[test]
    fn writes_hours_and_minutes_with_two_digits() {
        assert_eq!(ClockTime { hour: 7, minute: 5 }.to_string(), "07:05");
        assert_eq!(
            ClockTime {
                hour: 21,
                minute: 48
            }
            .to_string(),
            "21:48"
        );
    }

    /// The clock waits a whole minute from a minute's start, and only the rest of a minute from
    /// within it.
    #[test]
    fn waits_until_the_next_minute_starts() {
        assert_eq!(until_next_minute(0, 0), Duration::from_secs(60));
        assert_eq!(until_next_minute(30, 0), Duration::from_secs(30));
        assert_eq!(
            until_next_minute(59, HALF_SECOND_NANOS),
            Duration::from_millis(500)
        );
        assert_eq!(until_next_minute(59, LEAP_SECOND_NANOS), Duration::ZERO);
    }
}
