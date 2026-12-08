//! Follows plugging and unplugging of the Harmony Touch and identifies it when it appears.
//!
//! `hidapi` offers no notification when a device appears, so a background thread looks at the
//! device list once per [`POLL_INTERVAL`].

use std::thread;
use std::time::Duration;

use iced::futures::Stream;
use iced::futures::channel::mpsc::UnboundedSender;
use mcharmony_protocol::{HidApi, SysInfo, identify, is_connected};

use crate::remote_read::USB_UNAVAILABLE;
use crate::thread_stream;

/// How long the watcher waits between two looks at the USB device list. One second makes a
/// plugged remote appear without a noticeable delay while costing next to nothing.
const POLL_INTERVAL: Duration = Duration::from_secs(1);

/// What is known about the remote. The watcher sends each new state, and the window shows the
/// last one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum RemoteState {
    /// No Harmony Touch is connected. The state at start, until the watcher reports otherwise.
    #[default]
    Absent,
    /// A Harmony Touch is connected and identified itself.
    Identified(SysInfo),
    /// A Harmony Touch is connected, but the handshake or the read of `/sys/sysinfo` failed.
    Unreadable,
    /// The system gives no access to USB devices, so the watcher cannot look for a remote.
    UsbUnavailable,
}

impl RemoteState {
    /// Returns whether the state is [`RemoteState::Identified`].
    #[must_use]
    pub fn is_identified(&self) -> bool {
        matches!(self, Self::Identified(_))
    }
}

/// Remembers whether the remote was present at the last look, so that only changes are reported.
#[derive(Debug, Default)]
struct PresenceTracker {
    /// Presence at the last look, or `None` before the first one.
    present: Option<bool>,
}

impl PresenceTracker {
    /// Records the presence seen now and returns the state it leads to.
    ///
    /// The first look always reports, later looks only when the presence changed. `identify` runs
    /// only when the remote has just appeared.
    fn observe(
        &mut self,
        present: bool,
        identify: impl FnOnce() -> RemoteState,
    ) -> Option<RemoteState> {
        if self.present == Some(present) {
            return None;
        }
        self.present = Some(present);
        Some(if present {
            identify()
        } else {
            RemoteState::Absent
        })
    }
}

/// Starts the watcher thread and returns the stream of the states it sees.
///
/// The thread ends at its first look after the stream is dropped, so within a
/// [`POLL_INTERVAL`].
pub fn states() -> impl Stream<Item = RemoteState> {
    thread_stream::spawn(watch)
}

/// Looks at the device list once per [`POLL_INTERVAL`] and sends every change to `sender`, until
/// the receiving side is gone. Without USB access it sends [`RemoteState::UsbUnavailable`] and
/// ends.
fn watch(sender: &UnboundedSender<RemoteState>) {
    let mut api = match HidApi::new() {
        Ok(api) => api,
        Err(error) => {
            eprintln!("{USB_UNAVAILABLE}: {error}");
            let _ = sender.unbounded_send(RemoteState::UsbUnavailable);
            return;
        }
    };
    let mut tracker = PresenceTracker::default();
    while !sender.is_closed() {
        if let Err(error) = api.refresh_devices() {
            eprintln!("The USB device list could not be refreshed: {error}");
        }
        let state = tracker.observe(is_connected(&api), || read_remote(&api));
        if let Some(state) = state
            && sender.unbounded_send(state).is_err()
        {
            return;
        }
        thread::sleep(POLL_INTERVAL);
    }
}

/// Identifies the remote in `api`'s device list.
///
/// A failure is written to standard error and reported as [`RemoteState::Unreadable`].
fn read_remote(api: &HidApi) -> RemoteState {
    match identify(api) {
        Ok(info) => RemoteState::Identified(info),
        Err(error) => {
            eprintln!("The remote could not be read: {error}");
            RemoteState::Unreadable
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcharmony_protocol::fixtures::touch;

    /// The first look reports a missing remote and does not try to identify one.
    #[test]
    fn reports_a_missing_remote_at_the_first_look() {
        let mut tracker = PresenceTracker::default();
        let state = tracker.observe(false, || panic!("nothing to identify"));
        assert_eq!(state, Some(RemoteState::Absent));
    }

    /// A remote that appears is identified once and not again while it stays.
    #[test]
    fn identifies_a_remote_once_when_it_appears() {
        let mut tracker = PresenceTracker::default();
        tracker.observe(false, || panic!("nothing to identify"));
        assert_eq!(
            tracker.observe(true, || RemoteState::Identified(touch())),
            Some(RemoteState::Identified(touch()))
        );
        assert_eq!(tracker.observe(true, || panic!("identified twice")), None);
    }

    /// Unplugging is reported once, and plugging in again identifies the remote anew.
    #[test]
    fn reports_unplugging_and_plugging_again() {
        let mut tracker = PresenceTracker::default();
        tracker.observe(true, || RemoteState::Identified(touch()));
        assert_eq!(
            tracker.observe(false, || panic!("nothing to identify")),
            Some(RemoteState::Absent)
        );
        assert_eq!(
            tracker.observe(false, || panic!("nothing to identify")),
            None
        );
        assert_eq!(
            tracker.observe(true, || RemoteState::Unreadable),
            Some(RemoteState::Unreadable)
        );
    }
}
