//! Follows plugging and unplugging of the Harmony Touch and identifies it when it appears.
//!
//! `hidapi` offers no notification when a device appears, so a background thread looks at the
//! device list once per [`POLL_INTERVAL`].

use std::thread;
use std::time::Duration;

use iced::futures::Stream;
use iced::futures::channel::mpsc::{self, UnboundedSender};
use mcharmony_protocol::{HidApi, HidTransport, Session, SysInfo};

/// How long the watcher waits between two looks at the USB device list. One second makes a
/// plugged remote appear without a noticeable delay while costing next to nothing.
const POLL_INTERVAL: Duration = Duration::from_secs(1);

/// What the watcher reports about the remote.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RemoteEvent {
    /// A Harmony Touch was plugged in and identified itself.
    Connected(SysInfo),
    /// A Harmony Touch was plugged in, but the handshake or the read of `/sys/sysinfo` failed.
    Unreadable,
    /// No Harmony Touch is connected, either from the start or after it was unplugged.
    Disconnected,
}

/// Remembers whether the remote was present at the last look, so that only changes are reported.
#[derive(Debug, Default)]
struct PresenceTracker {
    /// Presence at the last look, or `None` before the first one.
    present: Option<bool>,
}

impl PresenceTracker {
    /// Records the presence seen now and returns the event it causes.
    ///
    /// The first look always reports, later looks only when the presence changed. `identify` runs
    /// only when the remote has just appeared.
    fn observe(
        &mut self,
        present: bool,
        identify: impl FnOnce() -> RemoteEvent,
    ) -> Option<RemoteEvent> {
        if self.present == Some(present) {
            return None;
        }
        self.present = Some(present);
        Some(if present {
            identify()
        } else {
            RemoteEvent::Disconnected
        })
    }
}

/// Starts the watcher thread and returns the stream of its events.
///
/// The thread ends once the stream is dropped.
pub fn events() -> impl Stream<Item = RemoteEvent> {
    let (sender, receiver) = mpsc::unbounded();
    thread::spawn(move || watch(&sender));
    receiver
}

/// Looks at the device list once per [`POLL_INTERVAL`] and sends every change to `sender`, until
/// the receiving side is gone.
fn watch(sender: &UnboundedSender<RemoteEvent>) {
    let mut api = match HidApi::new() {
        Ok(api) => api,
        Err(error) => {
            eprintln!("USB access is not available: {error}");
            let _ = sender.unbounded_send(RemoteEvent::Unreadable);
            return;
        }
    };
    let mut tracker = PresenceTracker::default();
    while !sender.is_closed() {
        if let Err(error) = api.refresh_devices() {
            eprintln!("The USB device list could not be refreshed: {error}");
        }
        let event = tracker.observe(HidTransport::is_connected(&api), || identify(&api));
        if let Some(event) = event
            && sender.unbounded_send(event).is_err()
        {
            return;
        }
        thread::sleep(POLL_INTERVAL);
    }
}

/// Opens the remote, runs the handshake and reads its system information.
///
/// The device is closed again when this returns. A failure is written to standard error and
/// reported as [`RemoteEvent::Unreadable`].
fn identify(api: &HidApi) -> RemoteEvent {
    let result = HidTransport::open(api)
        .and_then(Session::connect)
        .and_then(|mut session| session.read_sysinfo());
    match result {
        Ok(info) => RemoteEvent::Connected(info),
        Err(error) => {
            eprintln!("The remote could not be read: {error}");
            RemoteEvent::Unreadable
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcharmony_protocol::Model;

    /// The system information of a Harmony Touch with firmware 4.15.330.
    fn touch() -> SysInfo {
        SysInfo {
            model: Model::HarmonyTouch,
            firmware: "4.15.330".to_owned(),
        }
    }

    #[test]
    fn reports_a_missing_remote_at_the_first_look() {
        let mut tracker = PresenceTracker::default();
        let event = tracker.observe(false, || panic!("nothing to identify"));
        assert_eq!(event, Some(RemoteEvent::Disconnected));
    }

    #[test]
    fn identifies_a_remote_once_when_it_appears() {
        let mut tracker = PresenceTracker::default();
        tracker.observe(false, || panic!("nothing to identify"));
        assert_eq!(
            tracker.observe(true, || RemoteEvent::Connected(touch())),
            Some(RemoteEvent::Connected(touch()))
        );
        assert_eq!(tracker.observe(true, || panic!("identified twice")), None);
    }

    #[test]
    fn reports_unplugging_and_plugging_again() {
        let mut tracker = PresenceTracker::default();
        tracker.observe(true, || RemoteEvent::Connected(touch()));
        assert_eq!(
            tracker.observe(false, || panic!("nothing to identify")),
            Some(RemoteEvent::Disconnected)
        );
        assert_eq!(
            tracker.observe(false, || panic!("nothing to identify")),
            None
        );
        assert_eq!(
            tracker.observe(true, || RemoteEvent::Unreadable),
            Some(RemoteEvent::Unreadable)
        );
    }
}
