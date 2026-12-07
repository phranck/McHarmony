//! Sequence numbers, which run from 0 to 63 and then wrap.
//!
//! The host numbers its command frames with a [`SequenceCounter`]. During a read the remote
//! numbers its data packets on from the sequence number of the read burst, with [`following`],
//! and the host's counter does not advance for them.

use crate::frame::SEQUENCE_MASK;

/// Returns the sequence number that follows `sequence`, wrapping from 63 to 0.
pub(crate) const fn following(sequence: u8) -> u8 {
    sequence.wrapping_add(1) & SEQUENCE_MASK
}

/// Hands out the host's sequence numbers in order, from 0 to 63 and then from 0 again.
#[derive(Debug, Default)]
pub(crate) struct SequenceCounter {
    /// The number [`SequenceCounter::take`] returns next. Starts at 0.
    next: u8,
}

impl SequenceCounter {
    /// Returns the next sequence number and advances the counter.
    pub(crate) fn take(&mut self) -> u8 {
        let current = self.next;
        self.next = following(current);
        current
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A session's first frame carries sequence number 0, the next ones count up.
    #[test]
    fn counts_from_zero() {
        let mut counter = SequenceCounter::default();
        assert_eq!([counter.take(), counter.take(), counter.take()], [0, 1, 2]);
    }

    /// After 63 the counter starts again at 0.
    #[test]
    fn wraps_after_sixty_three() {
        let mut counter = SequenceCounter::default();
        let numbers: Vec<u8> = (0..66).map(|_| counter.take()).collect();
        assert_eq!(numbers[63..], [63, 0, 1]);
        assert_eq!(following(63), 0);
    }
}
