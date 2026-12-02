use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::input::{Escape, Input, InputEvent, InputState, MoveDown, MoveUp};
use gpui_kit::component::label::Label;
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::{ActiveTheme, Icon, Sizable, StyledExt};
use gpui_kit::prelude::*;
use gpui_kit::{
    div, px, size, App, Bounds, ClickEvent, Context, Entity, Focusable as _, InteractiveElement,
    IntoElement, KeyBinding, ParentElement, Render, SharedString, StatefulInteractiveElement,
    Styled, Window, WindowBounds, WindowDecorations, WindowKind, WindowOptions,
};

use crate::clipboard::paste_into_previous_app;
use crate::convert::{panel_results, Conversion};
use crate::hotkey;
use crate::plugin::{Hit, HitAction, HitIcon, HostSnapshot};
use crate::AppState;

gpui_kit::actions!(launcher, [QuitApp]);

const GROUP_ORDER: &[&str] = &["Tools", "Convert", "Clipboard"];

struct LauncherSession {
    window: gpui_kit::AnyWindowHandle,
    view: Entity<Launcher>,
}

impl gpui_kit::Global for LauncherSession {}

pub struct Launcher {
    search: Entity<InputState>,
    tools: Entity<InputState>,
    mode: Mode,
    hits: Vec<Hit>,
    results: Vec<Conversion>,
    selected: usize,
    notice: Option<String>,
    _subscriptions: Vec<gpui_kit::Subscription>,
}

enum Mode {
    Search,
    Tools,
}

impl Launcher {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search =
            cx.new(|cx| InputState::new(window, cx).placeholder("Search tools and clipboard…"));
        let tools = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("JSON, JWT, timestamp, or /pattern/ then a blank line and the text")
        });

        let search_sub =
            cx.subscribe_in(&search, window, |this, _, event, window, cx| match event {
                InputEvent::Change => {
                    this.selected = 0;
                    this.refresh_search(cx);
                }
                InputEvent::PressEnter { secondary, .. } => {
                    this.activate_selected(*secondary, window, cx);
                }
                _ => {}
            });
        let tools_sub = cx.subscribe_in(&tools, window, |this, _, event, window, cx| match event {
            InputEvent::Change => {
                this.selected = 0;
                this.refresh_tools(cx);
            }
            InputEvent::PressEnter { secondary, .. } => {
                this.activate_selected(*secondary, window, cx);
            }
            _ => {}
        });

        cx.defer_in(window, |this, window, cx| {
            this.refresh_search(cx);
            this.focus_active(window, cx);
        });

        Self {
            search,
            tools,
            mode: Mode::Search,
            hits: Vec::new(),
            results: Vec::new(),
            selected: 0,
            notice: None,
            _subscriptions: vec![search_sub, tools_sub],
        }
    }

    fn focus_active(&self, window: &mut Window, cx: &mut Context<Self>) {
        let handle = match self.mode {
            Mode::Search => self.search.focus_handle(cx),
            Mode::Tools => self.tools.focus_handle(cx),
        };
        window.focus(&handle, cx);
    }

    fn refresh_search(&mut self, cx: &mut Context<Self>) {
        let query = self.search.read(cx).value().to_string();
        let snapshot = {
            let state = cx.global::<AppState>();
            HostSnapshot {
                query,
                paste_on_select: state.paste_on_select,
                clips: state.clipboard.snapshot(),
            }
        };
        self.hits = cx.global::<AppState>().plugins.search(&snapshot);
        self.hits.sort_by_key(|hit| group_rank(hit.group));
        if self.selected >= self.hits.len() {
            self.selected = 0;
        }
        cx.notify();
    }

    fn refresh_tools(&mut self, cx: &mut Context<Self>) {
        let value = self.tools.read(cx).value().to_string();
        self.results = panel_results(&value);
        if self.selected >= self.results.len() {
            self.selected = 0;
        }
        cx.notify();
    }

    fn entry_count(&self) -> usize {
        match self.mode {
            Mode::Search => self.hits.len(),
            Mode::Tools => self.results.len(),
        }
    }

    fn nudge(&mut self, delta: isize, cx: &mut Context<Self>) {
        let count = self.entry_count();
        if count == 0 {
            return;
        }
        let next = self.selected as isize + delta;
        self.selected = if next < 0 {
            count - 1
        } else if next >= count as isize {
            0
        } else {
            next as usize
        };
        cx.notify();
    }

    fn on_escape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.mode, Mode::Tools) {
            self.mode = Mode::Search;
            self.selected = 0;
            self.notice = None;
            self.refresh_search(cx);
            self.focus_active(window, cx);
            return;
        }
        close_launcher(window, cx);
    }

    fn activate_selected(&mut self, secondary: bool, window: &mut Window, cx: &mut Context<Self>) {
        match self.mode {
            Mode::Search => {
                let Some(hit) = self.hits.get(self.selected).cloned() else {
                    return;
                };
                self.run_hit(hit, secondary, window, cx);
            }
            Mode::Tools => {
                let Some(result) = self.results.get(self.selected).cloned() else {
                    return;
                };
                self.copy_result(result.text, secondary, window, cx);
            }
        }
    }

    fn run_hit(&mut self, hit: Hit, secondary: bool, window: &mut Window, cx: &mut Context<Self>) {
        match hit.action {
            HitAction::OpenTextTools { seed } => {
                self.mode = Mode::Tools;
                self.selected = 0;
                self.notice = None;
                self.tools.update(cx, |state, cx| {
                    state.set_value(seed.clone(), window, cx);
                    state.focus(window, cx);
                });
                self.refresh_tools(cx);
            }
            HitAction::Copy { text, paste } => {
                let paste = paste && !secondary;
                self.finish_copy(text, paste, secondary, window, cx);
            }
            HitAction::ClearClipboard => {
                cx.global::<AppState>().clipboard.clear();
                self.notice = Some("Clipboard history cleared".into());
                self.refresh_search(cx);
            }
            HitAction::Quit => cx.quit(),
        }
    }

    fn copy_result(
        &mut self,
        text: String,
        secondary: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let paste = cx.global::<AppState>().paste_on_select && !secondary;
        self.finish_copy(text, paste, secondary, window, cx);
    }

    /// `stay` keeps the window open (Ctrl/Cmd+Enter and the Copy button).
    fn finish_copy(
        &mut self,
        text: String,
        paste: bool,
        stay: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if text.is_empty() {
            self.notice = Some("Nothing to copy".into());
            cx.notify();
            return;
        }
        if let Err(err) = cx.global::<AppState>().clipboard.set_text(&text) {
            self.notice = Some(format!("Could not copy: {err}"));
            cx.notify();
            return;
        }
        if paste {
            close_launcher(window, cx);
            paste_into_previous_app();
            return;
        }
        if stay {
            self.notice = Some("Copied".into());
            cx.notify();
            return;
        }
        close_launcher(window, cx);
    }
}

impl Render for Launcher {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (hotkey, warning) = {
            let state = cx.global::<AppState>();
            (state.hotkey_display.clone(), state.hotkey_warning.clone())
        };
        let notice = self.notice.clone();
        let selected = self.selected;
        let tools_mode = matches!(self.mode, Mode::Tools);

        let header = if tools_mode {
            div()
                .h_flex()
                .gap_2()
                .px_2()
                .border_b_1()
                .border_color(cx.theme().border)
                .child(
                    Button::new("back")
                        .ghost()
                        .small()
                        .icon(IconName::ArrowLeft)
                        .label("Text tools")
                        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                            this.on_escape(window, cx);
                        })),
                )
                .child(
                    div()
                        .flex_1()
                        .child(Input::new(&self.tools).appearance(false).cleanable(true)),
                )
        } else {
            div()
                .h_flex()
                .gap_2()
                .px_3()
                .border_b_1()
                .border_color(cx.theme().border)
                .child(
                    Icon::new(IconName::Search)
                        .small()
                        .text_color(cx.theme().muted_foreground),
                )
                .child(
                    div()
                        .flex_1()
                        .child(Input::new(&self.search).appearance(false).cleanable(true)),
                )
        };

        let body = if tools_mode {
            render_tools(self, selected, cx)
        } else {
            render_hits(self, selected, cx)
        };

        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .border_1()
            .border_color(cx.theme().border)
            .rounded(px(12.))
            .overflow_hidden()
            .occlude()
            .on_action(cx.listener(|_this, _: &QuitApp, _window, cx| {
                cx.quit();
            }))
            .capture_action(cx.listener(|this, _: &MoveUp, _window, cx| {
                this.nudge(-1, cx);
                cx.stop_propagation();
            }))
            .capture_action(cx.listener(|this, _: &MoveDown, _window, cx| {
                this.nudge(1, cx);
                cx.stop_propagation();
            }))
            .capture_action(cx.listener(|this, _: &Escape, window, cx| {
                this.on_escape(window, cx);
                cx.stop_propagation();
            }))
            .child(header)
            .child(body)
            .child(footer(
                cx,
                &hotkey,
                warning.as_deref(),
                notice.as_deref(),
                tools_mode,
            ))
    }
}

fn render_hits(
    launcher: &mut Launcher,
    selected: usize,
    cx: &mut Context<Launcher>,
) -> gpui_kit::AnyElement {
    if launcher.hits.is_empty() {
        return empty("No matches", cx).into_any_element();
    }

    let hits = launcher.hits.clone();
    let mut rows = Vec::new();
    let mut last_group: Option<&str> = None;
    for (index, hit) in hits.iter().enumerate() {
        if last_group != Some(hit.group) {
            last_group = Some(hit.group);
            rows.push(group_label(hit.group, cx).into_any_element());
        }
        let title = hit.title.clone();
        let subtitle = hit.subtitle.clone();
        let icon = icon_for(hit.icon);
        let id = hit.id.clone();
        let copy_text = match &hit.action {
            HitAction::Copy { text, .. } => Some(text.clone()),
            _ => None,
        };
        let selected_row = index == selected;
        let subtitle_color = if selected_row {
            cx.theme().accent_foreground.opacity(0.85)
        } else {
            cx.theme().muted_foreground
        };
        let mut row = div()
            .id(SharedString::from(id.clone()))
            .w_full()
            .h_flex()
            .gap_2()
            .px_3()
            .py_1p5()
            .rounded(cx.theme().radius)
            .cursor_pointer()
            .when(selected_row, |row| {
                row.bg(cx.theme().accent)
                    .text_color(cx.theme().accent_foreground)
            })
            .when(!selected_row, |row| {
                row.hover(|style| style.bg(cx.theme().muted))
            })
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                if let Some(hit) = this.hits.iter().find(|hit| hit.id == id).cloned() {
                    this.run_hit(hit, false, window, cx);
                }
            }))
            .child(Icon::new(icon).small())
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w(px(0.))
                    .overflow_hidden()
                    .child(Label::new(title))
                    .child(Label::new(subtitle).text_sm().text_color(subtitle_color)),
            );
        if let Some(text) = copy_text {
            row = row.child(copy_button(
                SharedString::from(format!("copy-{index}")),
                text,
                cx,
            ));
        }
        rows.push(row.into_any_element());
    }
    scrolling(rows)
}

fn render_tools(
    launcher: &mut Launcher,
    selected: usize,
    cx: &mut Context<Launcher>,
) -> gpui_kit::AnyElement {
    let results = launcher.results.clone();
    let rows = results
        .iter()
        .enumerate()
        .map(|(index, result)| {
            tool_card(
                index,
                result.id,
                result.title.clone(),
                result.detail.clone(),
                result.text.clone(),
                index == selected,
                cx,
            )
        })
        .collect();
    scrolling(rows)
}

fn tool_card(
    index: usize,
    id: &'static str,
    title: String,
    detail: String,
    text: String,
    selected: bool,
    cx: &mut Context<Launcher>,
) -> gpui_kit::AnyElement {
    let can_copy = !text.is_empty();
    div()
        .id(SharedString::from(format!("result-{id}-{index}")))
        .w_full()
        .flex()
        .flex_col()
        .gap_1()
        .px_3()
        .py_2()
        .rounded(cx.theme().radius)
        .cursor_pointer()
        .when(selected, |row| row.bg(cx.theme().accent.opacity(0.16)))
        .when(!selected, |row| {
            row.hover(|style| style.bg(cx.theme().muted))
        })
        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
            if let Some(position) = this.results.iter().position(|item| item.id == id) {
                this.selected = position;
                this.activate_selected(false, window, cx);
            }
        }))
        .child(
            div()
                .h_flex()
                .justify_between()
                .child(Label::new(title))
                .when(can_copy, |row| {
                    row.child(copy_button(
                        SharedString::from(format!("tool-copy-{index}")),
                        text.clone(),
                        cx,
                    ))
                }),
        )
        .child(
            div()
                .text_sm()
                .font_family("monospace")
                .text_color(cx.theme().muted_foreground)
                .child(detail),
        )
        .into_any_element()
}

fn copy_button(id: SharedString, text: String, cx: &mut Context<Launcher>) -> impl IntoElement {
    Button::new(id)
        .ghost()
        .small()
        .label("Copy")
        .icon(IconName::Copy)
        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
            this.finish_copy(text.clone(), false, true, window, cx);
        }))
}

fn scrolling(rows: Vec<gpui_kit::AnyElement>) -> gpui_kit::AnyElement {
    div()
        .flex_1()
        .min_h(px(0.))
        .overflow_y_scrollbar()
        .p_2()
        .flex()
        .flex_col()
        .gap_1()
        .children(rows)
        .into_any_element()
}

fn group_label(title: &str, cx: &gpui_kit::App) -> impl IntoElement {
    div().px_3().pt_2().pb_1().child(
        Label::new(title.to_string())
            .text_xs()
            .text_color(cx.theme().muted_foreground),
    )
}

fn empty(message: &str, cx: &gpui_kit::App) -> impl IntoElement {
    div()
        .flex_1()
        .items_center()
        .justify_center()
        .child(Label::new(message.to_string()).text_color(cx.theme().muted_foreground))
}

fn footer(
    cx: &gpui_kit::App,
    hotkey: &str,
    warning: Option<&str>,
    notice: Option<&str>,
    tools_mode: bool,
) -> impl IntoElement {
    let hint = if let Some(warning) = warning {
        warning.to_string()
    } else if let Some(notice) = notice {
        notice.to_string()
    } else if tools_mode {
        format!("{hotkey} summons  ·  ↑↓ move  ·  enter copy and paste  ·  esc back")
    } else {
        format!(
            "{hotkey} summons  ·  ↑↓ move  ·  enter run  ·  {} copy  ·  esc close",
            if cfg!(target_os = "macos") {
                "cmd+enter"
            } else {
                "ctrl+enter"
            }
        )
    };
    div()
        .px_3()
        .py_2()
        .border_t_1()
        .border_color(cx.theme().border)
        .text_xs()
        .text_color(cx.theme().muted_foreground)
        .child(hint)
}

fn icon_for(icon: HitIcon) -> IconName {
    match icon {
        HitIcon::Search => IconName::Search,
        HitIcon::Clipboard => IconName::Clipboard,
        HitIcon::Braces => IconName::Braces,
        HitIcon::Hash => IconName::Hash,
        HitIcon::Clock => IconName::Clock,
        HitIcon::Regex => IconName::Regex,
        HitIcon::Trash => IconName::Trash,
        HitIcon::Quit => IconName::Power,
    }
}

fn group_rank(group: &str) -> usize {
    GROUP_ORDER
        .iter()
        .position(|name| *name == group)
        .unwrap_or(GROUP_ORDER.len())
}

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("ctrl-q", QuitApp, None),
        #[cfg(target_os = "macos")]
        KeyBinding::new("cmd-q", QuitApp, None),
    ]);
}

pub fn open_launcher(cx: &mut App) {
    let options = launcher_options(cx);
    match gpui_kit::open_window(options, cx, |window, cx| {
        cx.new(|cx| Launcher::new(window, cx))
    }) {
        Ok((window, view)) => cx.set_global(LauncherSession { window, view }),
        Err(err) => eprintln!("failed to open the launcher: {err:#}"),
    }
}

fn launcher_options(cx: &App) -> WindowOptions {
    let bounds = Bounds::centered(None, size(px(680.), px(640.)), cx);
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: None,
        focus: true,
        show: true,
        kind: WindowKind::PopUp,
        is_movable: true,
        is_resizable: false,
        is_minimizable: false,
        window_background: gpui_kit::WindowBackgroundAppearance::Opaque,
        window_decorations: Some(WindowDecorations::Client),
        app_id: Some("gpui-toolkit".into()),
        ..Default::default()
    }
}

pub fn watch_hotkey(cx: &mut App) {
    cx.spawn(async move |cx| loop {
        cx.background_executor()
            .timer(Duration::from_millis(40))
            .await;
        if hotkey::take_press() {
            cx.update(toggle_launcher);
        }
    })
    .detach();
}

pub fn watch_clipboard(cx: &mut App) {
    let generation = cx.global::<AppState>().clipboard.generation();
    cx.spawn(async move |cx| {
        let mut seen = generation;
        loop {
            cx.background_executor()
                .timer(Duration::from_millis(400))
                .await;
            cx.update(|cx| {
                let current = cx.global::<AppState>().clipboard.generation();
                if current == seen {
                    return;
                }
                seen = current;
                let view = cx
                    .try_global::<LauncherSession>()
                    .map(|session| session.view.clone());
                if let Some(view) = view {
                    view.update(cx, |launcher, cx| {
                        if matches!(launcher.mode, Mode::Search) {
                            launcher.refresh_search(cx);
                        }
                    });
                }
            });
        }
    })
    .detach();
}

fn toggle_launcher(cx: &mut App) {
    let open = cx
        .try_global::<LauncherSession>()
        .map(|session| session.window);
    if let Some(window) = open {
        if window
            .update(cx, |_, window, _| window.remove_window())
            .is_ok()
        {
            cx.remove_global::<LauncherSession>();
            return;
        }
    }
    open_launcher(cx);
}

fn close_launcher(window: &mut Window, cx: &mut Context<Launcher>) {
    window.remove_window();
    cx.remove_global::<LauncherSession>();
}
