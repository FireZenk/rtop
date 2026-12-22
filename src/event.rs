//! Turns terminal input and the passing of time into a single stream of events.

use std::io;
use std::time::{Duration, Instant};

use ratatui::crossterm::event::{self, Event as TermEvent, KeyEvent};

#[derive(Debug)]
pub enum Event {
    /// Time to take a new sample.
    Tick,
    Key(KeyEvent),
    /// The terminal changed size and needs a redraw.
    Resize,
}

/// Blocks on input until the next tick is due, so an idle rtop uses no CPU.
#[derive(Debug)]
pub struct EventLoop {
    last_tick: Instant,
}

impl EventLoop {
    pub fn new() -> Self {
        Self {
            last_tick: Instant::now(),
        }
    }

    /// Waits for the next event. `tick_rate` is read on every call, so it can change at runtime.
    pub fn next(&mut self, tick_rate: Duration) -> io::Result<Event> {
        loop {
            let timeout = time_left(self.last_tick.elapsed(), tick_rate);
            // Checked before input, so a held key can't starve the ticks.
            if timeout.is_zero() {
                self.last_tick = Instant::now();
                return Ok(Event::Tick);
            }
            if event::poll(timeout)? {
                match event::read()? {
                    // Windows also reports key releases; those are not key presses.
                    TermEvent::Key(key) if !key.is_release() => return Ok(Event::Key(key)),
                    TermEvent::Resize(..) => return Ok(Event::Resize),
                    _ => {}
                }
            }
        }
    }
}

fn time_left(elapsed: Duration, tick_rate: Duration) -> Duration {
    tick_rate.saturating_sub(elapsed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waits_only_for_the_rest_of_the_tick() {
        let rate = Duration::from_millis(1000);
        assert_eq!(
            time_left(Duration::from_millis(300), rate),
            Duration::from_millis(700)
        );
    }

    #[test]
    fn overdue_tick_does_not_wait() {
        let rate = Duration::from_millis(250);
        assert!(time_left(Duration::from_secs(5), rate).is_zero());
    }
}
