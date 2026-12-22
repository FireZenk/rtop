//! Draws the whole screen from the current [`App`] state.

use std::time::Duration;

use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Paragraph};

use crate::app::App;

const MIN_WIDTH: u16 = 60;
const MIN_HEIGHT: u16 = 16;

const ACCENT: Color = Color::Cyan;
const MUTED: Color = Color::DarkGray;
const SPINNER: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];

pub fn draw(frame: &mut Frame, app: &App) {
    let area = frame.area();
    if area.width < MIN_WIDTH || area.height < MIN_HEIGHT {
        return draw_too_small(frame, area);
    }

    let [header, body, footer] = Layout::vertical([
        Constraint::Length(3),
        Constraint::Fill(1),
        Constraint::Length(1),
    ])
    .areas(area);
    let [cpu, lower] =
        Layout::vertical([Constraint::Percentage(40), Constraint::Fill(1)]).areas(body);
    let [left, processes] =
        Layout::horizontal([Constraint::Percentage(40), Constraint::Fill(1)]).areas(lower);
    let [memory, network] =
        Layout::vertical([Constraint::Percentage(50), Constraint::Fill(1)]).areas(left);

    draw_header(frame, header, app);
    draw_placeholder(frame, cpu, "cpu", Color::Green);
    draw_placeholder(frame, memory, "memory", Color::Magenta);
    draw_placeholder(frame, network, "network", Color::Blue);
    draw_placeholder(frame, processes, "processes", Color::Yellow);
    draw_footer(frame, footer, app);
}

fn panel(title: &str, color: Color) -> Block<'_> {
    Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(MUTED)
        .title(Line::from(format!(" {title} ")).fg(color).bold())
}

fn draw_header(frame: &mut Frame, area: Rect, app: &App) {
    let block = panel("rtop", ACCENT);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let mut stats = Vec::new();
    if let Some([one, five, fifteen]) = app.snapshot.load {
        stats.push("load ".fg(MUTED));
        stats.push(format!("{one:.2} {five:.2} {fifteen:.2}  ").into());
    }
    if let Some(uptime) = app.snapshot.uptime {
        stats.push("up ".fg(MUTED));
        stats.push(format!("{} ", format_uptime(uptime)).into());
    }
    let stats = Line::from(stats);

    // The stats keep their full width; a long OS name gets cut instead.
    let [left, right] = Layout::horizontal([
        Constraint::Fill(1),
        Constraint::Length(stats.width() as u16),
    ])
    .spacing(1)
    .areas(inner);

    let host = Line::from(vec![
        format!(" {}", app.host.name).bold(),
        format!("  {} {}", app.host.os, app.host.arch).fg(MUTED),
    ]);
    frame.render_widget(host, left);
    frame.render_widget(stats, right);
}

/// Stands in for a panel until its widget exists.
fn draw_placeholder(frame: &mut Frame, area: Rect, title: &str, color: Color) {
    let block = panel(title, color);
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let row = inner.centered_vertically(Constraint::Length(1));
    frame.render_widget(Line::from("coming soon").fg(MUTED).centered(), row);
}

fn draw_footer(frame: &mut Frame, area: Rect, app: &App) {
    let mut keys = vec![Span::raw(" ")];
    let pause = if app.paused { "resume" } else { "pause" };
    for (key, action) in [("q", "quit"), ("p", pause), ("+/-", "speed")] {
        keys.push(key.fg(ACCENT).bold());
        keys.push(format!(" {action}   ").fg(MUTED));
    }
    frame.render_widget(Line::from(keys), area);

    let status = if app.paused {
        Span::styled(" PAUSED ", Style::new().black().on_yellow().bold())
    } else {
        SPINNER[app.ticks % SPINNER.len()].fg(ACCENT)
    };
    let rate = format!(" every {} ", format_rate(app.tick_rate())).fg(MUTED);
    frame.render_widget(Line::from(vec![status, rate]).right_aligned(), area);
}

fn draw_too_small(frame: &mut Frame, area: Rect) {
    let text = vec![
        Line::from("terminal too small").bold(),
        Line::from(format!(
            "{}x{}, need {MIN_WIDTH}x{MIN_HEIGHT}",
            area.width, area.height
        ))
        .fg(MUTED),
    ];
    let area = area.centered_vertically(Constraint::Length(2));
    frame.render_widget(Paragraph::new(text).alignment(Alignment::Center), area);
}

fn format_uptime(seconds: u64) -> String {
    let (days, hours, minutes) = (seconds / 86_400, seconds / 3_600 % 24, seconds / 60 % 60);
    if days > 0 {
        format!("{days}d {hours:02}:{minutes:02}")
    } else {
        format!("{hours:02}:{minutes:02}")
    }
}

fn format_rate(rate: Duration) -> String {
    if rate < Duration::from_secs(1) {
        format!("{}ms", rate.as_millis())
    } else {
        format!("{}s", rate.as_secs())
    }
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use super::*;
    use crate::system::{Host, Snapshot};

    fn render(width: u16, height: u16, paused: bool) -> String {
        let host = Host {
            name: "box".into(),
            os: "TestOS 1.0".into(),
            arch: "x86_64".into(),
        };
        let snapshot = Snapshot {
            uptime: Some(93_780),
            load: Some([0.5, 1.25, 2.0]),
        };
        let mut app = App::with(host, snapshot);
        app.paused = paused;
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| draw(frame, &app)).unwrap();
        terminal.backend().to_string()
    }

    #[test]
    fn shows_header_panels_and_footer() {
        let screen = render(80, 24, false);
        for text in [
            "box",
            "TestOS 1.0 x86_64",
            "0.50 1.25 2.00",
            "1d 02:03",
            " cpu ",
            " memory ",
            " network ",
            " processes ",
            "every 1s",
        ] {
            assert!(screen.contains(text), "missing {text:?} in\n{screen}");
        }
        assert!(!screen.contains("PAUSED"));
    }

    #[test]
    fn shows_when_paused() {
        let screen = render(MIN_WIDTH, MIN_HEIGHT, true);
        assert!(screen.contains("PAUSED"));
        assert!(screen.contains("resume"));
    }

    #[test]
    fn survives_tiny_terminals() {
        assert!(render(30, 8, false).contains("30x8, need 60x16"));
        render(1, 1, false);
    }

    #[test]
    fn formats_uptime() {
        assert_eq!(format_uptime(59), "00:00");
        assert_eq!(format_uptime(3_660), "01:01");
        assert_eq!(format_uptime(90_000), "1d 01:00");
    }
}
