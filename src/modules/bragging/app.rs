use std::{fs::File, rc::Rc};

use anyhow::Result;
use gpui::{
    actions, div, prelude::*, px, size, ActivationPolicy, App, Bounds, Context, Entity,
    FontWeight, Hsla, KeyBinding, QuitMode, Render, Subscription, TitlebarOptions, Window,
    WindowBounds, WindowKind, WindowOptions,
};
use gpui_platform::application;

use super::config::Config;
use super::input::{self, LineInput};
use super::store::NoteStore;
use super::theme::{is_dark, palette};
use crate::pkg::log;

actions!(bragging, [NextLine, SaveAndClose, Snooze]);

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
    lines: Vec<Entity<LineInput>>,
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
            _subscriptions: Vec::new(),
            status: None,
            closing: false,
            finished: false,
        };
        view.push_line(0, None, dark, cx);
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
        });
        self._subscriptions.push(subscription);
    }

    fn push_line(
        &mut self,
        index: usize,
        placeholder: Option<&'static str>,
        dark: bool,
        cx: &mut Context<Self>,
    ) -> Entity<LineInput> {
        let placeholder = placeholder.unwrap_or(if index == 0 {
            "Type your first accomplishment…"
        } else {
            "Next accomplishment…"
        });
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
                cx,
            )
        });
        self.add_line_subscription(&line, cx);
        self.lines.insert(index.min(self.lines.len()), line.clone());
        line
    }

    fn collect_entries(&self, cx: &Context<Self>) -> Vec<String> {
        self.lines
            .iter()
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

        let insert_at = index + 1;
        let line = self.push_line(insert_at, None, is_dark(window.appearance()), cx);
        let handle = line.read(cx).focus_handle();
        window.focus(&handle, cx);
        self.status = None;
        cx.notify();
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
        log::info(format!(
            "closed empty; snoozing for {}",
            self.runtime.config.snooze_label()
        ));

        cx.spawn(async move |_weak, cx| {
            cx.background_executor().timer(delay).await;
            cx.update(|cx| {
                let already_filled = runtime.store.has_content().unwrap_or(false);
                if already_filled {
                    log::info("accomplishments already filled in today's note; exiting");
                    cx.quit();
                    return;
                }
                log::info("snooze elapsed; showing prompt again");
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
        let target_label = self.runtime.store.target.label();
        let path_text = self.runtime.store.note_path().display().to_string();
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
            let number_color = if focused { pal.accent } else { pal.muted };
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
                        .text_color(number_color)
                        .child(format!("{}.", index + 1)),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .flex_1()
                        .min_w(px(0.))
                        .h(px(38.))
                        .px(px(12.))
                        .bg(pal.input_bg)
                        .border_1()
                        .border_color(border_color)
                        .rounded(px(7.))
                        .text_color(pal.fg)
                        .child(line.clone()),
                );
            rows.push(row);
        }

        let items = div()
            .id("items")
            .flex()
            .flex_col()
            .gap(px(8.))
            .flex_1()
            .min_h(px(0.))
            .overflow_y_scroll()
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
            .p(px(24.))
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
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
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
                                    .child(target_label),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(pal.muted)
                            .child(path_text),
                    ),
            )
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
        kind: WindowKind::Normal,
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
