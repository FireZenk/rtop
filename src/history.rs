//! A fixed-size memory of past readings, for the charts.

use std::collections::VecDeque;

/// Readings kept. Charts show two per column, so this fills one 512 columns wide.
const CAPACITY: usize = 1024;

/// Past readings, oldest first. The oldest ones are dropped once it is full.
#[derive(Debug, Clone, Default)]
pub struct History {
    samples: VecDeque<f32>,
}

impl History {
    pub fn push(&mut self, sample: f32) {
        if self.samples.len() == CAPACITY {
            self.samples.pop_front();
        }
        self.samples.push_back(sample);
    }

    /// The reading taken `age` samples ago; 0 is the latest.
    pub fn ago(&self, age: usize) -> Option<f32> {
        self.samples.iter().rev().nth(age).copied()
    }
}

impl Extend<f32> for History {
    fn extend<I: IntoIterator<Item = f32>>(&mut self, samples: I) {
        samples.into_iter().for_each(|sample| self.push(sample));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_back_from_the_latest() {
        let mut history = History::default();
        assert_eq!(history.ago(0), None);
        history.extend([1.0, 2.0, 3.0]);
        assert_eq!(history.ago(0), Some(3.0));
        assert_eq!(history.ago(2), Some(1.0));
        assert_eq!(history.ago(3), None);
    }

    #[test]
    fn forgets_the_oldest_when_full() {
        let mut history = History::default();
        history.extend((0..=CAPACITY).map(|sample| sample as f32));
        assert_eq!(history.ago(0), Some(CAPACITY as f32));
        assert_eq!(history.ago(CAPACITY - 1), Some(1.0));
        assert_eq!(history.ago(CAPACITY), None);
    }
}
