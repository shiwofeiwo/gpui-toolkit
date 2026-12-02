//! Keyboard-first desktop tool host.
//!
//! The host owns the summon hotkey, the search window, and a plugin list.
//! Plugins contribute search hits. They do not draw their own windows.

mod clipboard;
mod config;
mod convert;
mod hotkey;
mod plugin;
mod ui;

pub use clipboard::{record_clip, ClipItem};
pub use convert::{conversions, panel_results, Conversion};
pub use hotkey::{parse_hotkey, ParsedHotkey, DEFAULT_HOTKEY};
pub use plugin::{builtin_plugins, Hit, HitAction, HitIcon, HostSnapshot, Plugin, PluginHost};

use clipboard::ClipboardService;
use config::Config;
use gpui_kit::App;

/// Process-wide state the window reads while it is open.
struct AppState {
    plugins: PluginHost,
    clipboard: ClipboardService,
    paste_on_select: bool,
    hotkey_display: String,
    /// Shown in the footer when the global hotkey could not be registered.
    hotkey_warning: Option<String>,
}

impl gpui_kit::Global for AppState {}

/// Keeps the OS hotkey registration alive for the process lifetime.
struct HotkeyKeep(#[allow(dead_code)] global_hotkey::GlobalHotKeyManager);

impl gpui_kit::Global for HotkeyKeep {}

pub fn run() {
    let loaded = Config::load();
    let hotkey = match parse_hotkey(&loaded.config.hotkey) {
        Ok(hotkey) => hotkey,
        Err(err) => {
            eprintln!(
                "hotkey {:?} is invalid ({err}); using {DEFAULT_HOTKEY}",
                loaded.config.hotkey
            );
            parse_hotkey(DEFAULT_HOTKEY).expect("built-in hotkey")
        }
    };
    let clipboard = ClipboardService::start(loaded.clipboard_path.clone());
    let plugins = builtin_plugins();

    println!("gpui-toolkit");
    println!("  summon: {}", hotkey.display);
    println!("  config: {}", loaded.config_path.display());
    println!("  clipboard: {}", loaded.clipboard_path.display());
    println!("  Escape hides the window. Ctrl+Q (Cmd+Q on macOS) quits.");

    let paste_on_select = loaded.config.paste_on_select;
    let hotkey_display = hotkey.display.clone();

    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .with_quit_mode(gpui_kit::QuitMode::Explicit)
        .run(move |cx: &mut App| {
            gpui_kit::init(cx);

            let mut hotkey_warning = hotkey::platform_note().map(str::to_string);
            match hotkey::register(&hotkey) {
                Ok(manager) => cx.set_global(HotkeyKeep(manager)),
                Err(err) => {
                    eprintln!("global hotkey: {err}");
                    let message = format!("Global hotkey unavailable: {err}");
                    hotkey_warning = Some(match hotkey_warning.take() {
                        Some(note) => format!("{message} {note}"),
                        None => message,
                    });
                }
            }

            cx.set_global(AppState {
                plugins,
                clipboard,
                paste_on_select,
                hotkey_display,
                hotkey_warning,
            });
            ui::bind_keys(cx);
            ui::open_launcher(cx);
            ui::watch_hotkey(cx);
            ui::watch_clipboard(cx);
        });
}
