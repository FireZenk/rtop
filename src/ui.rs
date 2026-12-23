//! Draws the whole screen from the current [`App`] state.

use std::time::Duration;

use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Padding, Paragraph};

use crate::app::App;

const MIN_WIDTH: u16 = 60;
const MIN_HEIGHT: u16 = 16;

const ACCENT: Color = Color::Cyan;
const MUTED: Color = Color::DarkGray;
/// Narrowest and widest a core gauge gets before the grid changes its number of columns.
const MIN_GAUGE_WIDTH: u16 = 11;
const MAX_GAUGE_WIDTH: u16 = 48;
const GAUGE_SPACING: u16 = 2;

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
    draw_cpu(frame, cpu, app);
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

fn draw_cpu(frame: &mut Frame, area: Rect, app: &App) {
    let cores = &app.snapshot.cores;
    let mut block = panel("cpu", Color::Green).padding(Padding::horizontal(1));
    if let Some(total) = app.snapshot.cpu {
        let title = vec![
            format!(" {} cores ", cores.len()).fg(MUTED),
            format!("{total:.0}% ").fg(usage_color(total)).bold(),
        ];
        block = block.title(Line::from(title).right_aligned());
    }
    let inner = block.inner(area);
    frame.render_widget(block, area);

    if cores.is_empty() {
        let row = inner.centered_vertically(Constraint::Length(1));
        frame.render_widget(Line::from("not available").fg(MUTED).centered(), row);
        return;
    }

    let (columns, rows) = gauge_grid(cores.len(), inner);
    let slots = columns * rows;
    // When some cores don't fit, the last slot says how many are missing.
    let shown = if cores.len() > slots {
        slots.saturating_sub(1)
    } else {
        cores.len()
    };
    let label_width = (cores.len() - 1).to_string().len();
    let cells = Layout::horizontal(vec![Constraint::Fill(1); columns])
        .spacing(GAUGE_SPACING)
        .split(inner);
    let cell = |slot: usize| Rect {
        y: inner.y + (slot % rows) as u16,
        height: 1,
        ..cells[slot / rows]
    };

    for (index, &usage) in cores.iter().enumerate().take(shown) {
        let area = cell(index);
        let label = format!("{index:>label_width$} ");
        let percent = format!(" {usage:>3.0}%");
        let bar_width = (area.width as usize).saturating_sub(label.len() + percent.len());
        let (filled, track) = gauge_bar(usage, bar_width);
        let gauge = Line::from(vec![
            label.fg(MUTED),
            filled.fg(usage_color(usage)),
            track.fg(MUTED),
            percent.into(),
        ]);
        frame.render_widget(gauge, area);
    }
    if shown < cores.len() {
        let more = format!("+{} more", cores.len() - shown);
        frame.render_widget(Line::from(more).fg(MUTED), cell(shown));
    }
}

/// Columns and rows for `count` gauges: as few columns as the height allows, without letting the
/// bars get too long to compare or too short to read.
fn gauge_grid(count: usize, area: Rect) -> (usize, usize) {
    let height = area.height.max(1) as usize;
    let most = ((area.width + GAUGE_SPACING) / (MIN_GAUGE_WIDTH + GAUGE_SPACING)).max(1) as usize;
    let comfortable = area.width.div_ceil(MAX_GAUGE_WIDTH + GAUGE_SPACING) as usize;
    let columns = count
        .div_ceil(height)
        .max(comfortable)
        .clamp(1, most.min(count.max(1)));
    (columns, count.div_ceil(columns).min(height))
}

/// The filled part of a bar and the empty track after it, in half-cell steps.
fn gauge_bar(usage: f32, width: usize) -> (String, String) {
    let halves = (usage.clamp(0.0, 100.0) / 100.0 * (width * 2) as f32).round() as usize;
    let mut filled = "━".repeat(halves / 2);
    if halves % 2 == 1 {
        filled.push('╸');
    }
    (filled, "─".repeat(width - halves.div_ceil(2)))
}

fn usage_color(usage: f32) -> Color {
    match usage {
        ..50.0 => Color::Green,
        ..80.0 => Color::Yellow,
        _ => Color::Red,
    }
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
    use crate::system::{Host, Sampler, Snapshot};

    fn render(width: u16, height: u16, paused: bool) -> String {
        render_cores(width, height, paused, vec![0.0, 25.0, 62.5, 100.0])
    }

    fn render_cores(width: u16, height: u16, paused: bool, cores: Vec<f32>) -> String {
        let host = Host {
            name: "box".into(),
            os: "TestOS 1.0".into(),
            arch: "x86_64".into(),
        };
        let snapshot = Snapshot {
            uptime: Some(93_780),
            load: Some([0.5, 1.25, 2.0]),
            cpu: (!cores.is_empty()).then_some(47.0),
            cores,
        };
        let mut app = App::with(host, Sampler::default(), snapshot);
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
    fn shows_a_gauge_per_core() {
        let screen = render(80, 24, false);
        for text in ["4 cores 47%", "0 ─", "─   0%", "━ 100%", " 25%"] {
            assert!(screen.contains(text), "missing {text:?} in\n{screen}");
        }
    }

    #[test]
    fn counts_the_cores_that_do_not_fit() {
        let screen = render_cores(MIN_WIDTH, MIN_HEIGHT, false, vec![50.0; 12]);
        assert!(screen.contains("11 ━"), "{screen}");
        assert!(!screen.contains("more"), "{screen}");

        let screen = render_cores(MIN_WIDTH, MIN_HEIGHT, false, vec![50.0; 128]);
        assert!(screen.contains("+117 more"), "{screen}");
    }

    #[test]
    fn says_when_there_are_no_cpu_readings() {
        assert!(render_cores(80, 24, false, vec![]).contains("not available"));
    }

    #[test]
    fn grid_prefers_few_columns() {
        let area = |width, height| Rect::new(0, 0, width, height);
        assert_eq!(gauge_grid(4, area(40, 6)), (1, 4));
        assert_eq!(gauge_grid(12, area(40, 6)), (2, 6));
        assert_eq!(gauge_grid(12, area(150, 20)), (3, 4));
        assert_eq!(gauge_grid(1, area(150, 20)), (1, 1));
    }

    #[test]
    fn bar_fills_in_half_cells() {
        let bar = |usage| {
            let (filled, track) = gauge_bar(usage, 4);
            filled + &track
        };
        assert_eq!(bar(0.0), "────");
        assert_eq!(bar(12.5), "╸───");
        assert_eq!(bar(50.0), "━━──");
        assert_eq!(bar(100.0), "━━━━");
        assert_eq!(bar(140.0), "━━━━");
    }

    #[test]
    fn formats_uptime() {
        assert_eq!(format_uptime(59), "00:00");
        assert_eq!(format_uptime(3_660), "01:01");
        assert_eq!(format_uptime(90_000), "1d 01:00");
    }
}
