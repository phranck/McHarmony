//! A stream that a thread of its own feeds, for the parts of the window that wait on something
//! outside it, such as the clock and the USB watcher.

use std::thread;

use iced::futures::Stream;
use iced::futures::channel::mpsc::{self, UnboundedSender};

/// Starts a thread that runs `work` with the sending side of an unbounded channel, and returns the
/// receiving side as the stream of what `work` sends.
///
/// A send fails once the stream is dropped, and `work` is expected to end at the first send or
/// check of `UnboundedSender::is_closed` that finds it so.
pub fn spawn<Item: Send + 'static>(
    work: impl FnOnce(&UnboundedSender<Item>) + Send + 'static,
) -> impl Stream<Item = Item> {
    let (sender, receiver) = mpsc::unbounded();
    thread::spawn(move || work(&sender));
    receiver
}
