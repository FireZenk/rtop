//! Application state, and what each event does to it.

use std::io;
use std::time::Duration;

use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::event::{Event, EventLoop};
use crate::history::History;
use crate::system::{Host, Sampler, Snapshot};
use crate::ui;

/// Refresh intervals `+` and `-` step through, fastest first.
const TICK_RATES_MS: [u64; 5] = [250, 500, 1000, 2000, 5000];
const DEFAULT_RATE: usize = 2;

#[derive(Debug)]
pub struct App {
    pub host: Host,
    pub snapshot: Snapshot,
    /// Total CPU usage of every snapshot so far, 0 to 100.
    pub cpu_history: History,
    /// Samples taken so far; drives the footer spinner.
    pub ticks: usize,
    pub paused: bool,
    sampler: Sampler,
    rate: usize,
    running: bool,
}

impl App {
    pub fn new() -> Self {
        let mut sampler = Sampler::new();
        let snapshot = sampler.sample();
        Self::with(Host::detect(), sampler, snapshot)
    }

    pub fn with(host: Host, sampler: Sampler, snapshot: Snapshot) -> Self {
        let mut cpu_history = History::default();
        cpu_history.extend(snapshot.cpu);
        Self {
            host,
            snapshot,
            cpu_history,
            ticks: 0,
            paused: false,
            sampler,
            rate: DEFAULT_RATE,
            running: true,
        }
    }

    pub fn run(mut self, terminal: &mut DefaultTerminal) -> io::Result<()> {
        let mut events = EventLoop::new();
        while self.running {
            terminal.draw(|frame| ui::draw(frame, &self))?;
            match events.next(self.tick_rate())? {
                Event::Tick => self.on_tick(),
                Event::Key(key) => self.on_key(key),
                Event::Resize => {}
            }
        }
        Ok(())
    }

    pub fn tick_rate(&self) -> Duration {
        Duration::from_millis(TICK_RATES_MS[self.rate])
    }

    fn on_tick(&mut self) {
        if !self.paused {
            self.snapshot = self.sampler.sample();
            self.cpu_history.extend(self.snapshot.cpu);
            self.ticks = self.ticks.wrapping_add(1);
        }
    }

    fn on_key(&mut self, key: KeyEvent) {
        match key.code {
            // Raw mode swallows the usual SIGINT, so Ctrl-C has to be handled here.
            KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                self.running = false;
            }
            KeyCode::Char('q') | KeyCode::Esc => self.running = false,
            KeyCode::Char('p') | KeyCode::Char(' ') => self.paused = !self.paused,
            KeyCode::Char('+') | KeyCode::Char('=') => self.rate = self.rate.saturating_sub(1),
            KeyCode::Char('-') => self.rate = (self.rate + 1).min(TICK_RATES_MS.len() - 1),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> App {
        let host = Host {
            name: "box".into(),
            os: "TestOS 1.0".into(),
            arch: "x86_64".into(),
        };
        App::with(host, Sampler::default(), Snapshot::default())
    }

    fn press(app: &mut App, code: KeyCode) {
        app.on_key(KeyEvent::new(code, KeyModifiers::NONE));
    }

    #[test]
    fn quits_on_q_esc_and_ctrl_c() {
        for key in [
            KeyEvent::new(KeyCode::Char('q'), KeyModifiers::NONE),
            KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE),
            KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL),
        ] {
            let mut app = app();
            app.on_key(key);
            assert!(!app.running, "{key:?} should quit");
        }
    }

    #[test]
    fn plain_c_does_not_quit() {
        let mut app = app();
        press(&mut app, KeyCode::Char('c'));
        assert!(app.running);
    }

    #[test]
    fn pause_freezes_sampling() {
        let mut app = app();
        press(&mut app, KeyCode::Char('p'));
        app.on_tick();
        assert_eq!(app.ticks, 0);
        press(&mut app, KeyCode::Char('p'));
        app.on_tick();
        assert_eq!(app.ticks, 1);
    }

    #[test]
    fn remembers_cpu_usage_from_the_first_snapshot() {
        let snapshot = Snapshot {
            cpu: Some(42.0),
            ..Snapshot::default()
        };
        let mut app = App::with(app().host, Sampler::new(), snapshot);
        assert_eq!(app.cpu_history.ago(0), Some(42.0));
        app.on_tick();
        assert_eq!(app.cpu_history.ago(0), app.snapshot.cpu);
        assert_eq!(app.cpu_history.ago(1), Some(42.0));
    }

    #[test]
    fn refresh_rate_stays_within_bounds() {
        let mut app = app();
        for _ in 0..10 {
            press(&mut app, KeyCode::Char('+'));
        }
        assert_eq!(app.tick_rate(), Duration::from_millis(250));
        for _ in 0..10 {
            press(&mut app, KeyCode::Char('-'));
        }
        assert_eq!(app.tick_rate(), Duration::from_millis(5000));
    }
}
