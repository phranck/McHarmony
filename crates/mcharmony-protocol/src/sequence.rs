//! The sequence counter that command frames and data packets share.

/// Number of distinct sequence numbers. The counter runs from 0 to 63 and then wraps.
const SEQUENCE_RANGE: u8 = 64;

/// Hands out the sequence numbers of a session in order, from 0 to 63 and then from 0 again.
#[derive(Debug, Default)]
pub struct SequenceCounter {
    /// The number [`SequenceCounter::take`] returns next. Starts at 0.
    next: u8,
}

impl SequenceCounter {
    /// Returns the next sequence number and advances the counter, wrapping after 63.
    pub fn take(&mut self) -> u8 {
        let current = self.next;
        self.next = (current + 1) % SEQUENCE_RANGE;
        current
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_from_zero() {
        let mut counter = SequenceCounter::default();
        assert_eq!([counter.take(), counter.take(), counter.take()], [0, 1, 2]);
    }

    #[test]
    fn wraps_after_sixty_three() {
        let mut counter = SequenceCounter::default();
        let numbers: Vec<u8> = (0..66).map(|_| counter.take()).collect();
        assert_eq!(numbers[63..], [63, 0, 1]);
    }
}
