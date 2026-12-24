# cly-rust

Modular Rust CLI utilities built with GPUI, starting with the daily **Bragging** popup.

## Architecture

Follows the same modular rules as `cly`:

```text
src/
├── main.rs              # thin CLI entry (cly-rust binary)
├── bin/bragging.rs      # standalone binary used by the scheduler
├── cmd/mod.rs           # root command + module dispatch
├── modules/
│   ├── mod.rs           # module registry
│   └── bragging/        # self-contained module
│       ├── config.rs    # JSON config loading + defaults
│       ├── date.rs      # target date + moment-style formatting
│       ├── daily.rs     # Obsidian daily-notes config, template, note creation
│       ├── template.rs  # Templater subset (tp.date.now / tp.file.title)
│       ├── markdown.rs  # heading lookup, placeholder detection, append entries
│       ├── store.rs     # vault note read/write facade
│       ├── input.rs     # single-line GPUI text input
│       ├── theme.rs     # light/dark palette
│       └── app.rs       # GPUI popup + snooze loop
└── pkg/
    └── log.rs           # timestamped logging
```

Rules:
- Modules are self-contained; no cross-module imports. Shared helpers go in `src/pkg/`.
- New module: add `src/modules/<name>/`, export it in `src/modules/mod.rs`, register its `Command` in `src/cmd/mod.rs`.

## Bragging

At 18:00 a floating-window popup asks what you accomplished today and writes numbered entries under the configured heading in today's daily note.

### Behavior

- On macOS, the prompt stays above regular windows across Spaces, including full-screen apps. Switching apps leaves the prompt visible and lets the other app take keyboard focus.
- **First keystroke** goes straight into the first input — no click needed.
- **Enter** commits the current line and creates the next editable numbered line.
- All numbered lines stay editable.
- In any input, **Ctrl+A** (macOS) and **Ctrl+E** move to the start and end. **Ctrl+B/F** move left/right, **Ctrl+H/D** delete backward/forward, **Ctrl+W** deletes the previous whitespace-delimited word, and **Ctrl+U/K** delete to the start/end. Select all with **⌘A** on macOS or **Ctrl+A** elsewhere.
- **⌘Enter** (macOS) / **CtrlEnter** (Linux/Windows) saves and closes.
- **Esc** or closing the window with no entries snoozes and reopens after the configured snooze.
- Closing with typed entries saves them (cannot skip by closing).
- Source of truth is the daily note file: the popup checks the section in the file, not app state. If the section already has content, a snoozed/scheduled run exits silently.
- If the daily note does not exist, it is created from Obsidian's daily-notes config and template:
  - reads `<vault>/.obsidian/daily-notes.json` (`folder`, `format`, `template`)
  - renders the Templater subset used by daily templates (`tp.date.now(...)`, `tp.file.title`)
  - falls back to `<folder>/<formatted-date>.md` with the configured heading when no template exists.

### Config

`~/.config/bragging/config.json` (strict JSON):

```json
{
  "vault": "/Users/yuri/Obsidian",
  "heading": "## 🌤 Accomplishments (Bragging)",
  "snoozeMinutes": 10,
  "promptText": "What did you accomplish today?",
  "promptHour": 18
}
```

All fields have defaults except `vault` (defaults to `~/Obsidian`). `heading`, `snoozeMinutes`, `promptText`, and `promptHour` are optional. `snoozeSeconds` is accepted as an alternative to `snoozeMinutes`.

### Usage

```bash
# manual run (ignores time and existing content; lets you add more entries)
bragging

# scheduled run (only after promptHour and only when the section is still empty)
bragging --if-due

# options
bragging --config PATH --vault PATH --date YYYY-MM-DD --snooze-seconds N --prompt-hour N
bragging --print-target     # prints note path + filled/empty
bragging --save-text $'One\nTwo'  # headless write for tests/automation
```

### Scheduling with process-compose

```yaml
  bragging:
    command: "/Users/yuri/.local/bin/bragging --if-due"
    schedule:
      cron: "0 18 * * *"
      run_on_start: true
    max_concurrent: 1
```

`--if-due` guards the `run_on_start` tick so the popup only appears at/after the configured hour. Snoozing stays inside the running process; the 18:00 schedule only starts it.

## Update

`cly-rust update` (alias `cly-rust u`) pulls the local source checkout, increments the alpha version stored in `.local-version`, builds the release binaries, ad-hoc signs them on macOS, and installs `cly-rust` and `bragging` to `~/.local/bin`:

```bash
cly-rust u
cly-rust update --source ~/DotFiles/submodules/cly-rust --install-dir ~/.local/bin
```

Environment overrides: `CLY_RUST_SOURCE_DIR`, `CLY_RUST_INSTALL_DIR`.

## Build / Test

```bash
cargo test
cargo build
./target/debug/bragging --if-due
```

macOS: builds with `runtime_shaders` so the Metal shader toolchain is not required.
Linux: GPUI uses Wayland/X11 via `gpui_platform` features `wayland` and `x11`; install the system development packages for Wayland/X11, xkbcommon, Vulkan/EGL, and fontconfig. Wayland compositors may require user activation for focus-stealing popups.

The single-line input widget is adapted from GPUI's `input` example (Apache-2.0).
