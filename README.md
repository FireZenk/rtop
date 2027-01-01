# rtop

> A tiny, good-looking system monitor for your terminal, written in Rust.

CPU, memory, network and processes on one screen, in a single small binary. Built with
[ratatui](https://ratatui.rs) and [sysinfo](https://github.com/GuillaumeGomez/sysinfo).

**Work in progress**: the app shell is in place and the panels are being filled in one by one.

## Features

- [x] App skeleton and event loop — a header with host, OS, load average and uptime, the panel layout, adjustable refresh rate and pause; sleeps between ticks instead of spinning, and always gives you your terminal back, even after a panic
- [x] Per-core CPU gauges — one bar per logical core, green to red as it gets busy, in a grid that adapts to the terminal size, with the total in the panel title
- [x] CPU history chart — total usage as a filled braille area next to the gauges, two samples per column and colored by height; steps aside when a small terminal needs the room for cores
- [x] Memory and swap gauges — used and total amounts over a bar for each, down to one line apiece on small terminals; says so when there is no swap
- [ ] Network rx/tx chart
- [ ] Sortable process table
- [ ] Sort, filter and kill keybindings with a help popup
- [ ] TOML config and color themes
- [ ] CI and prebuilt release binaries

## Keys

| Key | Action |
|---|---|
| q / Esc / Ctrl-C | Quit |
| p / Space | Pause or resume sampling |
| + / - | Refresh faster / slower (250 ms to 5 s) |

## Stack

- Rust (2024 edition, 1.95 or newer)
- [ratatui](https://ratatui.rs) with crossterm for the interface
- [sysinfo](https://github.com/GuillaumeGomez/sysinfo) for the readings

## Run locally

```bash
git clone https://github.com/FireZenk/rtop.git
cd rtop
cargo run --release
```

Needs a terminal of at least 60x16.

## Development

```bash
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

## License

[MIT](LICENSE) © Jorge Garrido
