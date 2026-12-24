use std::{
    fs::File,
    rc::Rc,
    time::{Duration, Instant},
};

use anyhow::Result;
use gpui::{
    actions, div, prelude::*, px, size, ActivationPolicy, App, Bounds, Context, Entity,
    FontWeight, Hsla, KeyBinding, QuitMode, Render, ScrollHandle, Subscription, TitlebarOptions, Window,
    WindowBounds, WindowKind, WindowOptions,
};
use gpui_platform::application;

use super::config::Config;
use super::input::{self, LineInput};
use super::store::NoteStore;
use super::theme::{is_dark, palette};
use super::wake;
use crate::pkg::log;

actions!(bragging, [NextLine, SaveAndClose, Snooze]);

/// Rows of text the first input shows before it would overflow.
const INPUT_ROWS: usize = 3;

pub struct Runtime {
    pub config: Config,
    pub store: NoteStore,
    _lock: File,
}

impl Runtime {
    pub fn new(config: Config, store: NoteStore, lock: File) -> Self {
        Self {
            config,
            store,
            _lock: lock,
        }
    }
}

#[derive(Clone)]
enum Status {
    Info(String),
    Error(String),
}

pub struct BraggingView {
    runtime: Rc<Runtime>,
    /// The first input is where new items are typed; the rest are the items, in note order.
    lines: Vec<Entity<LineInput>>,
    items_scroll: ScrollHandle,
    /// The items as last written to the note, to write only real changes.
    synced: Vec<String>,
    _subscriptions: Vec<Subscription>,
    status: Option<Status>,
    closing: bool,
    finished: bool,
}

impl BraggingView {
    fn new(runtime: Rc<Runtime>, dark: bool, cx: &mut Context<Self>) -> Self {
        let mut view = Self {
            runtime,
            lines: Vec::new(),
            items_scroll: ScrollHandle::new(),
            synced: Vec::new(),
            _subscriptions: Vec::new(),
            status: None,
            closing: false,
            finished: false,
        };
        // An empty input always comes first; what the note already has sits below it.
        view.push_line(0, dark, cx);
        for entry in view.runtime.store.entries() {
            view.push_item(entry, dark, cx);
        }
        view.synced = view.item_entries(cx);
        view
    }

    fn add_line_subscription(
        &mut self,
        line: &Entity<LineInput>,
        cx: &mut Context<Self>,
    ) {
        let subscription = cx.observe(line, |this, _, cx| {
            if this.status.is_some() {
                this.status = None;
                cx.notify();
            }
            this.sync_items(cx);
        });
        self._subscriptions.push(subscription);
    }

    fn push_line(
        &mut self,
        index: usize,
        dark: bool,
        cx: &mut Context<Self>,
    ) -> Entity<LineInput> {
        let placeholder = if index == 0 {
            "Type an accomplishment…"
        } else {
            ""
        };
        let colors = palette(dark);
        let placeholder_color: Hsla = colors.placeholder.into();
        let cursor_color: Hsla = colors.cursor.into();
        let selection_color: Hsla = colors.selection.into();

        let line = cx.new(|cx| {
            LineInput::new(
                placeholder,
                placeholder_color,
                cursor_color,
                selection_color,
                if index == 0 { INPUT_ROWS } else { 1 },
                cx,
            )
        });
        self.add_line_subscription(&line, cx);
        self.lines.insert(index.min(self.lines.len()), line.clone());
        line
    }

    fn push_item(&mut self, entry: String, dark: bool, cx: &mut Context<Self>) {
        let line = self.push_line(self.lines.len(), dark, cx);
        line.update(cx, |line, cx| line.set_content(entry, cx));
    }

    fn item_entries(&self, cx: &Context<Self>) -> Vec<String> {
        self.lines[1..]
            .iter()
            .map(|line| line.read(cx).content().trim().to_string())
            .filter(|entry| !entry.is_empty())
            .collect()
    }

    /// Writes the items to the note as soon as they differ from what it holds.
    fn sync_items(&mut self, cx: &mut Context<Self>) {
        let entries = self.item_entries(cx);
        if entries == self.synced {
            return;
        }
        match self.runtime.store.save_entries(&entries) {
            Ok(_) => self.synced = entries,
            Err(err) => {
                log::error(format!("save failed: {err:#}"));
                self.status = Some(Status::Error(format!("Couldn't save: {err}")));
            }
        }
        cx.notify();
    }

    /// Entries in note order: the items, then whatever is still typed in the first input.
    fn collect_entries(&self, cx: &Context<Self>) -> Vec<String> {
        let (input, items) = self.lines.split_at(1);
        items
            .iter()
            .chain(input)
            .map(|line| line.read(cx).content().trim().to_string())
            .filter(|entry| !entry.is_empty())
            .collect()
    }

    fn focused_line_index(&self, window: &Window, cx: &Context<Self>) -> Option<usize> {
        self.lines.iter().position(|line| {
            line.read(cx).focus_handle().is_focused(window)
        })
    }

    fn focus_line(&self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(line) = self.lines.get(index) {
            let handle = line.read(cx).focus_handle();
            window.focus(&handle, cx);
        }
        cx.notify();
    }

    pub fn focus_first(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.focus_line(0, window, cx);
    }

    fn next_line(&mut self, _: &NextLine, window: &mut Window, cx: &mut Context<Self>) {
        let Some(index) = self.focused_line_index(window, cx) else {
            return;
        };
        let content = self.lines[index].read(cx).content().trim().to_string();
        if content.is_empty() {
            return;
        }

        // Enter moves what was typed to the end of the list; the cursor stays in the first input.
        if index == 0 {
            self.push_item(content, is_dark(window.appearance()), cx);
            self.lines[0].update(cx, |line, cx| line.set_content("", cx));
            self.items_scroll.scroll_to_bottom();
            self.sync_items(cx);
        }
        self.status = None;
        self.focus_line(0, window, cx);
    }

    fn save_and_close(
        &mut self,
        _: &SaveAndClose,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let entries = self.collect_entries(cx);
        if entries.is_empty() {
            self.status = Some(Status::Info(
                "Add at least one accomplishment before saving.".to_string(),
            ));
            cx.notify();
            return;
        }

        match self.runtime.store.save_entries(&entries) {
            Ok(path) => {
                log::info(format!(
                    "saved {} item(s) to {}",
                    entries.len(),
                    path.display()
                ));
                self.finished = true;
                self.closing = true;
                window.remove_window();
                cx.defer(|cx| cx.quit());
            }
            Err(err) => {
                log::error(format!("save failed: {err:#}"));
                self.status = Some(Status::Error(format!("Couldn't save: {err}")));
                cx.notify();
            }
        }
    }

    fn snooze_action(
        &mut self,
        _: &Snooze,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.handle_close(cx) {
            window.remove_window();
        }
    }

    fn schedule_snooze(&mut self, cx: &mut Context<Self>) {
        self.closing = true;
        let runtime = self.runtime.clone();
        let delay = self.runtime.config.snooze;
        let state_dir = super::state_dir();
        let wake_revision = wake::revision(&state_dir);
        log::info(format!(
            "closed empty; snoozing for {}",
            self.runtime.config.snooze_label()
        ));

        cx.spawn(async move |_weak, cx| {
            let deadline = Instant::now() + delay;
            let poll_every = Duration::from_millis(200);
            let woken = loop {
                let remaining = deadline.saturating_duration_since(Instant::now());
                if remaining.is_zero() {
                    break false;
                }
                cx.background_executor().timer(remaining.min(poll_every)).await;
                if wake::revision(&state_dir) != wake_revision {
                    break true;
                }
            };
            cx.update(|cx| {
                if woken {
                    log::info("show requested; showing prompt again");
                } else {
                    let already_filled = runtime.store.has_content().unwrap_or(false);
                    if already_filled {
                        log::info("accomplishments already filled in today's note; exiting");
                        cx.quit();
                        return;
                    }
                    log::info("snooze elapsed; showing prompt again");
                }
                if let Err(err) = open_prompt_window(runtime.clone(), cx) {
                    log::error(format!("could not reopen prompt: {err:#}"));
                    cx.quit();
                }
            });
        })
        .detach();
    }

    fn handle_close(&mut self, cx: &mut Context<Self>) -> bool {
        if self.finished || self.closing {
            return true;
        }

        let entries = self.collect_entries(cx);
        if !entries.is_empty() {
            match self.runtime.store.save_entries(&entries) {
                Ok(path) => {
                    log::info(format!(
                        "saved {} item(s) to {}",
                        entries.len(),
                        path.display()
                    ));
                    self.finished = true;
                    self.closing = true;
                    cx.defer(|cx| cx.quit());
                    return true;
                }
                Err(err) => {
                    log::error(format!("save failed: {err:#}"));
                    self.status = Some(Status::Error(format!("Couldn't save: {err}")));
                    cx.notify();
                    return false;
                }
            }
        }

        if self.runtime.store.has_content().unwrap_or(false) {
            log::info("accomplishments already filled in today's note; exiting");
            self.finished = true;
            self.closing = true;
            cx.defer(|cx| cx.quit());
            return true;
        }

        self.schedule_snooze(cx);
        true
    }
}

impl Render for BraggingView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dark = is_dark(window.appearance());
        let pal = palette(dark);
        let path_text = format!(
            "{} · created from template if missing",
            self.runtime.store.relative_note_path().display()
        );
        let prompt_text = self.runtime.config.prompt_text.clone();
        let snooze_label = self.runtime.config.snooze_label();
        let hint = if cfg!(target_os = "macos") {
            format!("↵ new item · ⌘↵ save & close · close empty snoozes {snooze_label}")
        } else {
            format!("↵ new item · Ctrl↵ save & close · close empty snoozes {snooze_label}")
        };

        let mut rows = Vec::with_capacity(self.lines.len());
        for (index, line) in self.lines.iter().enumerate() {
            let focused = line.read(cx).focus_handle().is_focused(window);
            let border_color = if focused { pal.accent } else { pal.border };
            let ring_color = if focused { pal.focus_ring } else { pal.surface };
            let row = div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(10.))
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .w(px(22.))
                        .text_size(px(14.))
                        .text_color(pal.muted)
                        .child(if index == 0 {
                            String::new()
                        } else {
                            format!("{index}.")
                        }),
                )
                .child(
                    // The outer box is the focus ring around the input.
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .p(px(3.))
                        .rounded(px(10.))
                        .bg(ring_color)
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .py(px(8.))
                                .px(px(12.))
                                .overflow_hidden()
                                .bg(pal.surface)
                                .border_1()
                                .border_color(border_color)
                                .rounded(px(7.))
                                .text_color(pal.fg)
                                .child(line.clone()),
                        ),
                );
            rows.push(row);
        }

        let input_row = rows.remove(0);
        let items = div()
            .id("items")
            .flex()
            .flex_col()
            .gap(px(2.))
            .flex_1()
            .min_h(px(0.))
            .overflow_y_scroll()
            .track_scroll(&self.items_scroll)
            .children(rows);

        let status_view = div().text_size(px(12.)).text_color(pal.fg);
        let status_view = match &self.status {
            Some(Status::Error(message)) => status_view
                .text_color(pal.error)
                .child(message.clone()),
            Some(Status::Info(message)) => status_view
                .text_color(pal.muted)
                .child(message.clone()),
            None => status_view,
        };

        div()
            .flex()
            .flex_col()
            .size_full()
            .bg(pal.surface)
            .text_color(pal.fg)
            .px(px(32.))
            .pt(px(24.))
            .pb(px(22.))
            .gap(px(14.))
            .on_action(cx.listener(Self::next_line))
            .on_action(cx.listener(Self::save_and_close))
            .on_action(cx.listener(Self::snooze_action))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(
                        div()
                            .text_size(px(18.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(prompt_text),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(pal.muted)
                            .child(path_text),
                    ),
            )
            .child(input_row)
            .child(items)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(12.))
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(pal.muted)
                            .child(hint),
                    )
                    .child(status_view),
            )
    }
}

pub fn run(runtime: Rc<Runtime>) -> Result<()> {
    let rt = runtime.clone();
    application()
        .with_quit_mode(QuitMode::Explicit)
        .run(move |cx: &mut App| {
            cx.set_activation_policy(ActivationPolicy::Accessory);
            register_key_bindings(cx);
            log::info(format!(
                "showing prompt for {} -> {}",
                rt.store.target.label(),
                rt.store.note_path().display()
            ));
            if let Err(err) = open_prompt_window(rt.clone(), cx) {
                log::error(format!("failed to open prompt: {err:#}"));
                cx.quit();
            }
        });
    Ok(())
}

fn register_key_bindings(cx: &mut App) {
    let mut bindings = vec![
        KeyBinding::new("backspace", input::Backspace, None),
        KeyBinding::new("delete", input::Delete, None),
        KeyBinding::new("left", input::Left, None),
        KeyBinding::new("right", input::Right, None),
        KeyBinding::new("shift-left", input::SelectLeft, None),
        KeyBinding::new("shift-right", input::SelectRight, None),
        KeyBinding::new("home", input::Home, None),
        KeyBinding::new("end", input::End, None),
        KeyBinding::new("ctrl-w", input::DeleteWordLeft, Some("LineInput")),
        KeyBinding::new("ctrl-u", input::DeleteToStart, Some("LineInput")),
        KeyBinding::new("ctrl-k", input::DeleteToEnd, Some("LineInput")),
        KeyBinding::new("ctrl-e", input::End, Some("LineInput")),
        KeyBinding::new("ctrl-b", input::Left, Some("LineInput")),
        KeyBinding::new("ctrl-f", input::Right, Some("LineInput")),
        KeyBinding::new("ctrl-h", input::Backspace, Some("LineInput")),
        KeyBinding::new("ctrl-d", input::Delete, Some("LineInput")),
        // On other platforms secondary-a already binds Ctrl+A to Select All.
        #[cfg(target_os = "macos")]
        KeyBinding::new("ctrl-a", input::Home, Some("LineInput")),
        KeyBinding::new("ctrl-cmd-space", input::ShowCharacterPalette, None),
        KeyBinding::new("enter", NextLine, None),
        KeyBinding::new("escape", Snooze, None),
        KeyBinding::new("ctrl-enter", SaveAndClose, None),
        KeyBinding::new("cmd-enter", SaveAndClose, None),
    ];
    for (keystroke, action) in [
        ("secondary-enter", Box::new(SaveAndClose) as Box<dyn gpui::Action>),
        ("secondary-a", Box::new(input::SelectAll) as Box<dyn gpui::Action>),
        ("secondary-v", Box::new(input::Paste) as Box<dyn gpui::Action>),
        ("secondary-c", Box::new(input::Copy) as Box<dyn gpui::Action>),
        ("secondary-x", Box::new(input::Cut) as Box<dyn gpui::Action>),
    ] {
        match KeyBinding::load(keystroke, action, None, false, None, cx) {
            Ok(binding) => bindings.push(binding),
            Err(err) => log::warn(format!("could not bind {keystroke}: {err}")),
        }
    }
    cx.bind_keys(bindings);
}

#[cfg(target_os = "macos")]
fn pin_prompt(window: &Window) -> Result<()> {
    use objc2_app_kit::{NSModalPanelWindowLevel, NSView, NSWindowCollectionBehavior as Behavior};
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    let handle = HasWindowHandle::window_handle(window)?;
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
        anyhow::bail!("expected an AppKit window");
    };
    // SAFETY: GPUI supplies a live NSView on the main thread. Only borrow it
    // during this window update, while the GPUI handle is valid.
    let view = unsafe { handle.ns_view.cast::<NSView>().as_ref() };
    let panel = view
        .window()
        .ok_or_else(|| anyhow::anyhow!("detached prompt view"))?;
    panel.setHidesOnDeactivate(false);
    panel.setCanHide(false);
    panel.setCollectionBehavior(
        Behavior::CanJoinAllSpaces | Behavior::FullScreenAuxiliary | Behavior::Stationary,
    );
    panel.setLevel(NSModalPanelWindowLevel);
    Ok(())
}

fn open_prompt_window(runtime: Rc<Runtime>, cx: &mut App) -> Result<()> {
    if let Err(err) = runtime.store.ensure_note() {
        log::warn(format!("could not create daily note: {err:#}"));
    }

    let title = format!("Accomplishments — {}", runtime.store.target.label());
    let bounds = Bounds::centered(None, size(px(620.), px(440.)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some(title.into()),
            appears_transparent: false,
            traffic_light_position: None,
        }),
        focus: true,
        show: true,
        // Keep the daily prompt visible above normal application windows while
        // preserving normal keyboard focus for entering accomplishments.
        kind: WindowKind::Floating,
        is_resizable: false,
        is_minimizable: false,
        window_min_size: Some(size(px(460.), px(320.))),
        ..Default::default()
    };

    let runtime_for_view = runtime.clone();
    let opening = cx.open_window(options, move |window, cx| {
        let dark = is_dark(window.appearance());
        let view = cx.new(|cx| BraggingView::new(runtime_for_view, dark, cx));
        let weak = view.downgrade();
        window.on_window_should_close(cx, move |_window, cx| match weak.upgrade() {
            Some(view) => view.update(cx, |view, cx| view.handle_close(cx)),
            None => true,
        });
        view
    });

    cx.spawn(async move |cx| match opening.await {
        Ok(window) => {
            let result = cx.update(|cx| {
                window.update(cx, |view, window, cx| {
                    #[cfg(target_os = "macos")]
                    if let Err(err) = pin_prompt(window) {
                        log::warn(format!("could not pin prompt: {err:#}"));
                    }
                    cx.activate(true);
                    window.activate_window();
                    view.focus_first(window, cx);
                })
            });
            if let Err(err) = result {
                log::error(format!("could not focus prompt: {err:#}"));
                cx.update(|cx| cx.quit());
            }
        }
        Err(err) => {
            log::error(format!("could not open window: {err:#}"));
            cx.update(|cx| cx.quit());
        }
    })
    .detach();

    Ok(())
}
