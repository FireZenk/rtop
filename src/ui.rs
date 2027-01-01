//! Draws the whole screen from the current [`App`] state.

use std::time::Duration;

use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Padding, Paragraph};

use crate::app::App;
use crate::history::History;
use crate::system::Usage;

const MIN_WIDTH: u16 = 60;
const MIN_HEIGHT: u16 = 16;

const ACCENT: Color = Color::Cyan;
const MUTED: Color = Color::DarkGray;
/// Narrowest and widest a core gauge gets before the grid changes its number of columns.
const MIN_GAUGE_WIDTH: u16 = 11;
const MAX_GAUGE_WIDTH: u16 = 48;
const GAUGE_SPACING: u16 = 2;
/// The history chart is left out when the gauges leave it less than this.
const MIN_CHART_WIDTH: u16 = 20;
const AXIS_WIDTH: u16 = 5;
/// Height of the memory panel with one line per gauge; it never gets less.
const MIN_MEMORY_HEIGHT: u16 = 4;

/// Braille dots of the left and right half of a cell, bottom to top.
const BRAILLE_DOTS: [[u32; 4]; 2] = [[0x40, 0x04, 0x02, 0x01], [0x80, 0x20, 0x10, 0x08]];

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
    let memory_height = (left.height / 2).max(MIN_MEMORY_HEIGHT);
    let [memory, network] =
        Layout::vertical([Constraint::Length(memory_height), Constraint::Fill(1)]).areas(left);

    draw_header(frame, header, app);
    draw_cpu(frame, cpu, app);
    draw_memory(frame, memory, app);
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
        return draw_notice(frame, inner, "not available");
    }

    let chart_width = chart_width(cores.len(), inner);
    let [chart, gauges] =
        Layout::horizontal([Constraint::Length(chart_width), Constraint::Fill(1)])
            .spacing(if chart_width > 0 { GAUGE_SPACING } else { 0 })
            .areas(inner);
    if chart_width > 0 {
        draw_history(frame, chart, &app.cpu_history);
    }
    draw_cores(frame, gauges, cores);
}

/// Width of the history chart: half the panel, or whatever the gauges for `count` cores can
/// spare. Zero when that is too little to be worth it.
fn chart_width(count: usize, area: Rect) -> u16 {
    let columns = count.div_ceil(area.height.max(1) as usize);
    let gauges = columns * (MIN_GAUGE_WIDTH + GAUGE_SPACING) as usize;
    let spare = (area.width as usize).saturating_sub(gauges) as u16;
    match spare.min((area.width - area.width.min(GAUGE_SPACING)) / 2) {
        width if width < MIN_CHART_WIDTH => 0,
        width => width,
    }
}

/// Draws percentages as a filled area, two samples per column, with the latest at the right edge.
fn draw_history(frame: &mut Frame, area: Rect, history: &History) {
    let [axis, plot] =
        Layout::horizontal([Constraint::Length(AXIS_WIDTH), Constraint::Fill(1)]).areas(area);
    for (label, y) in [("100%", axis.top()), ("  0%", axis.bottom() - 1)] {
        let row = Rect {
            y,
            height: 1,
            ..axis
        };
        frame.render_widget(label.fg(MUTED), row);
    }

    let (width, height) = (plot.width as usize, plot.height as usize);
    let rows = plot.rows().rev().enumerate().map(|(row, area)| {
        let dots: String = (0..width)
            .rev()
            .map(|column| {
                let level = |age| history.ago(age).map_or(0, |usage| dots_high(usage, height));
                area_cell([level(column * 2 + 1), level(column * 2)], row)
            })
            .collect();
        // Each row takes the color of the usage it stands for.
        let usage = (row as f32 + 0.5) / height as f32 * 100.0;
        (dots.fg(usage_color(usage)), area)
    });
    for (dots, area) in rows {
        frame.render_widget(dots, area);
    }
}

/// Height in dots of a percentage in a chart of `height` rows. An idle CPU still gets one dot, to
/// tell it from the time before there were samples.
fn dots_high(usage: f32, height: usize) -> usize {
    let dots = (height * 4) as f32;
    (usage.clamp(0.0, 100.0) / 100.0 * dots).round().max(1.0) as usize
}

/// The cell of a filled area chart at `row`, counted from the bottom, for the two heights in dots
/// that share it.
fn area_cell(levels: [usize; 2], row: usize) -> char {
    let mut dots = 0;
    for (level, column) in levels.into_iter().zip(BRAILLE_DOTS) {
        let filled = level.saturating_sub(row * 4).min(4);
        dots |= column[..filled].iter().sum::<u32>();
    }
    match dots {
        0 => ' ',
        dots => char::from_u32(0x2800 + dots).unwrap_or(' '),
    }
}

fn draw_cores(frame: &mut Frame, area: Rect, cores: &[f32]) {
    let (columns, rows) = gauge_grid(cores.len(), area);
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
        .split(area);
    let cell = |slot: usize| Rect {
        y: area.y + (slot % rows) as u16,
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

fn draw_memory(frame: &mut Frame, area: Rect, app: &App) {
    let block = panel("memory", Color::Magenta).padding(Padding::horizontal(1));
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let Some(memory) = app.snapshot.memory else {
        return draw_notice(frame, inner, "not available");
    };

    // With room to spare each gauge gets a second line for the amounts, then a gap.
    let (height, gap) = match inner.height {
        ..4 => (1, 0),
        4 => (2, 0),
        _ => (2, 1),
    };
    let [ram, swap] = Layout::vertical([Constraint::Length(height); 2])
        .spacing(gap)
        .areas(inner);
    draw_usage(frame, ram, "ram", memory.ram);
    draw_usage(frame, swap, "swap", memory.swap);
}

/// Draws a gauge for an amount of memory: in one line, or in two with the amounts above the bar.
fn draw_usage(frame: &mut Frame, area: Rect, label: &str, usage: Usage) {
    let percent = usage.percent();
    let color = usage_color(percent);
    let share = match usage.total {
        0 => " none".fg(MUTED),
        _ => format!(" {percent:>3.0}%").into(),
    };

    if area.height < 2 {
        let label = format!("{label:<4} ");
        let bar_width = (area.width as usize).saturating_sub(label.len() + share.width());
        let (filled, track) = gauge_bar(percent, bar_width);
        let gauge = vec![label.fg(MUTED), filled.fg(color), track.fg(MUTED), share];
        frame.render_widget(Line::from(gauge), area);
        return;
    }

    let [text, bar] = Layout::vertical([Constraint::Length(1); 2]).areas(area);
    let mut amounts = vec![format!("{label:<4} ").fg(MUTED)];
    if usage.total > 0 {
        amounts.push(format_usage(usage).into());
    }
    frame.render_widget(Line::from(amounts), text);
    frame.render_widget(Line::from(share).right_aligned(), text);
    let (filled, track) = gauge_bar(percent, bar.width as usize);
    frame.render_widget(Line::from(vec![filled.fg(color), track.fg(MUTED)]), bar);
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
    draw_notice(frame, inner, "coming soon");
}

/// Fills a panel that has nothing to show with a line saying why.
fn draw_notice(frame: &mut Frame, area: Rect, text: &str) {
    let row = area.centered_vertically(Constraint::Length(1));
    frame.render_widget(Line::from(text).fg(MUTED).centered(), row);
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

/// Used and total amounts, both in the unit that suits the total.
fn format_usage(usage: Usage) -> String {
    const UNITS: [&str; 3] = ["MiB", "GiB", "TiB"];
    let mut scale = f64::from(1 << 20);
    let mut unit = 0;
    while usage.total as f64 >= scale * 1024.0 && unit + 1 < UNITS.len() {
        scale *= 1024.0;
        unit += 1;
    }
    let [used, total] = [usage.used, usage.total].map(|bytes| bytes as f64 / scale);
    format!("{used:.1} / {total:.1} {}", UNITS[unit])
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
    use crate::system::{Host, Memory, Sampler, Snapshot};

    const GIB: u64 = 1 << 30;

    fn render(width: u16, height: u16, paused: bool) -> String {
        render_cores(width, height, paused, vec![0.0, 25.0, 62.5, 100.0])
    }

    fn render_cores(width: u16, height: u16, paused: bool, cores: Vec<f32>) -> String {
        let snapshot = Snapshot {
            uptime: Some(93_780),
            load: Some([0.5, 1.25, 2.0]),
            cpu: (!cores.is_empty()).then_some(47.0),
            cores,
            memory: Some(memory(2 * GIB)),
        };
        render_snapshot(width, height, paused, snapshot)
    }

    fn render_memory(width: u16, height: u16, memory: Option<Memory>) -> String {
        let snapshot = Snapshot {
            cores: vec![0.0],
            memory,
            ..Snapshot::default()
        };
        render_snapshot(width, height, false, snapshot)
    }

    /// 12 of 16 GiB of RAM in use, and a quarter of the swap.
    fn memory(swap_total: u64) -> Memory {
        Memory {
            ram: Usage {
                used: 12 * GIB,
                total: 16 * GIB,
            },
            swap: Usage {
                used: swap_total / 4,
                total: swap_total,
            },
        }
    }

    fn render_snapshot(width: u16, height: u16, paused: bool, snapshot: Snapshot) -> String {
        let host = Host {
            name: "box".into(),
            os: "TestOS 1.0".into(),
            arch: "x86_64".into(),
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
    fn shows_memory_and_swap_amounts() {
        let screen = render_memory(80, 24, Some(memory(2 * GIB)));
        for text in [
            "ram  12.0 / 16.0 GiB",
            " 75% │",
            "swap 0.5 / 2.0 GiB",
            " 25% │",
        ] {
            assert!(screen.contains(text), "missing {text:?} in\n{screen}");
        }
    }

    #[test]
    fn small_terminals_get_one_line_per_memory_gauge() {
        let screen = render_memory(MIN_WIDTH, MIN_HEIGHT, Some(memory(2 * GIB)));
        assert!(screen.contains("ram  ━━━"), "{screen}");
        assert!(screen.contains("swap ━"), "{screen}");
        assert!(!screen.contains("GiB"), "{screen}");
    }

    #[test]
    fn says_when_there_is_no_swap_or_memory_reading() {
        for (width, height) in [(MIN_WIDTH, MIN_HEIGHT), (80, 24)] {
            let screen = render_memory(width, height, Some(memory(0)));
            assert!(screen.contains(" none │"), "{screen}");
            let screen = render_memory(width, height, None);
            assert!(screen.contains("not available"), "{screen}");
        }
    }

    #[test]
    fn charts_the_cpu_history() {
        let screen = render(80, 24, false);
        // One sample so far: a single column of dots, 47% of the way up.
        assert!(screen.contains("│ 100% "), "{screen}");
        assert!(screen.contains("│   0% "), "{screen}");
        assert_eq!(screen.matches('⢸').count(), 2, "{screen}");
        assert_eq!(screen.matches('⢠').count(), 0, "{screen}");
        assert_eq!(screen.matches('⢰').count(), 1, "{screen}");
    }

    #[test]
    fn chart_only_takes_what_the_gauges_can_spare() {
        let area = |width, height| Rect::new(0, 0, width, height);
        assert_eq!(chart_width(4, area(76, 6)), 37);
        assert_eq!(chart_width(24, area(76, 6)), 24);
        assert_eq!(chart_width(12, area(56, 3)), 0);
        assert_eq!(chart_width(1024, area(56, 3)), 0);
    }

    #[test]
    fn chart_height_follows_usage() {
        assert_eq!(dots_high(0.0, 5), 1);
        assert_eq!(dots_high(50.0, 5), 10);
        assert_eq!(dots_high(100.0, 5), 20);
        assert_eq!(dots_high(140.0, 5), 20);
    }

    #[test]
    fn area_fills_from_the_bottom() {
        assert_eq!(area_cell([4, 4], 0), '⣿');
        assert_eq!(area_cell([1, 2], 0), '⣠');
        assert_eq!(area_cell([5, 9], 1), '⣸');
        assert_eq!(area_cell([4, 4], 1), ' ');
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
    fn formats_usage_in_the_unit_of_the_total() {
        let format = |used, total| format_usage(Usage { used, total });
        assert_eq!(format(0, 512 << 20), "0.0 / 512.0 MiB");
        assert_eq!(format(512 << 20, GIB), "0.5 / 1.0 GiB");
        assert_eq!(format(GIB, 1024 * GIB), "0.0 / 1.0 TiB");
        assert_eq!(format(0, 2048 * 1024 * GIB), "0.0 / 2048.0 TiB");
    }

    #[test]
    fn formats_uptime() {
        assert_eq!(format_uptime(59), "00:00");
        assert_eq!(format_uptime(3_660), "01:01");
        assert_eq!(format_uptime(90_000), "1d 01:00");
    }
}
