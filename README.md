# gpui-toolkit

A small keyboard-first desktop tool host. Summon it, filter, run an action, dismiss.

It is a plugin host, not a full launcher. The core does three things:

1. A global hotkey opens a borderless popup.
2. One search box filters every contributed action.
3. Plugins add tools without changing the window loop.

v1 ships two plugins:

- **Clipboard history** — recent text you copied. Enter copies it back and, by default, pastes it into the app that was focused before the popup opened.
- **Text tools** — one field that formats or minifies JSON, decodes a JWT (without verifying the signature), converts unix timestamps and local dates, tests a regular expression, and shows MD5 and SHA-256. Each result copies in one keystroke.

The UI is [GPUI Kit](https://gpui-kit.com) 0.12 (buttons, inputs, labels, icons) on Zed's GPUI. This crate does not ship its own component library.

## Keyboard

| Key | Action |
| --- | --- |
| Type | Filter tools, conversions, and clipboard history |
| ↑ / ↓ | Move the selection |
| Enter | Run it. Copy actions also paste when `paste_on_select` is true |
| Ctrl+Enter (Cmd+Enter on macOS) | Copy and leave the window open |
| Escape | Close the popup. Inside Text tools, go back to search |
| Ctrl+Q (Cmd+Q on macOS) | Quit the process |

The process keeps running after Escape so the hotkey still works. Quit from the popup, or stop the terminal you launched it from.

## Hotkey

The default is **Ctrl+Alt+Space** on Windows and Linux, and **Ctrl+Option+Space** on macOS (`alt` is Option). It avoids Alt+Space, which opens the window menu on Windows.

Change it in the config file the app writes on first launch:

| Platform | Path |
| --- | --- |
| Windows | `%APPDATA%\gpui-toolkit\gpui-toolkit\config\config.toml` |
| macOS | `~/Library/Application Support/dev.gpui-toolkit.gpui-toolkit/config.toml` |
| Linux | `$XDG_CONFIG_HOME/gpui-toolkit/config.toml` or `~/.config/gpui-toolkit/config.toml` |

```toml
# Modifiers: ctrl, alt, shift, super.
#   alt is Option on macOS. super is the Windows key, or Command on macOS.
# Keys: space, enter, tab, escape, a-z, 0-9, f1-f12,
#       up, down, left, right, minus, equal, comma, period,
#       slash, backslash, semicolon, quote.
# At least one modifier is required.
hotkey = "ctrl+alt+space"

# Type Ctrl+V (Command+V on macOS) after copying a result.
paste_on_select = true
```

Restart the app after editing the file.

Clipboard history is a separate file (text only, 100 items, each up to 1 MB). The process prints the path on startup. Typical locations:

| Platform | Path |
| --- | --- |
| Windows | `%APPDATA%\gpui-toolkit\gpui-toolkit\data\clipboard.json` |
| macOS | `~/Library/Application Support/dev.gpui-toolkit.gpui-toolkit/clipboard.json` |
| Linux | `$XDG_DATA_HOME/gpui-toolkit/clipboard.json` or `~/.local/share/gpui-toolkit/clipboard.json` |

### Platform notes for the hotkey

Registration uses [`global-hotkey`](https://docs.rs/global-hotkey), created on the same thread as the GPUI event loop (the main thread). That matches what Windows and macOS require.

- **Windows.** `RegisterHotKey`. No administrator rights. The Win32 loop is the GPUI loop, and the hotkey manager is created inside it. Alt+Space is intentionally not the default.
- **macOS.** The hotkey is registered on the main thread. Simulated paste (Command+V) needs Accessibility permission: System Settings → Privacy & Security → Accessibility. The hotkey itself does not.
- **Linux (X11).** The registrar listens on X11. Install a normal desktop session and run the app from it.
- **Linux (Wayland).** This build cannot install a global hotkey. The window still opens when you launch the app. The footer says so when `WAYLAND_DISPLAY` or `XDG_SESSION_TYPE=wayland` is set.

Paste-back types a keystroke with [`enigo`](https://docs.rs/enigo) after the popup closes, so focus returns to the previous app. If that fails, the text is still on the clipboard.

## Text tools

Open **Text tools**, or paste a value into the main search box. Detected values become actions immediately.

| Input | Results |
| --- | --- |
| `{...}` or `[...]` | Format JSON, minify JSON |
| Three-part JWT (`header.payload.signature`) | Decoded header and payload. The signature is not checked |
| 10-digit or 13-digit unix time | Local time, UTC, seconds, milliseconds |
| `YYYY-MM-DD`, `YYYY-MM-DD HH:MM:SS`, or RFC3339 | Unix time and the other zone |
| Any non-empty text | MD5 and SHA-256 |

Regex needs a pattern and a subject in the same field, separated by a blank line or `:::`:

```text
/a(\d+)/i

xx A9 yy
```

```text
a(\d+) ::: xx A9 yy
```

Flags inside `/pattern/flags` are `i`, `m`, and `s`.

Hashes of ordinary search queries stay in the Text tools panel so clipboard filtering stays readable. They also show in the main list for a single token of 16+ characters, or when the query mentions hash, md5, or sha.

## Build

Install [Rust](https://rustup.rs) **1.92 or newer**. GPUI Kit 0.12's dependency graph requires it. Check the compiler you will actually use:

```bash
rustc --version
cargo --version
```

The first `cargo build` compiles GPUI and is slow. Later builds are incremental.

### Windows

Windows 10 or later is the minimum bar. Use the MSVC toolchain, not GNU:

```powershell
rustup default stable-x86_64-pc-windows-msvc
rustup show active-toolchain
```

The active toolchain must end in `pc-windows-msvc`.

Install:

- **Visual Studio 2022 Build Tools** or Community, with the **Desktop development with C++** workload. That includes MSVC, the Windows SDK, and `link.exe`. If Cargo says `link.exe` is missing, open a **Developer PowerShell for VS 2022** and build from there.
- **CMake** on `PATH` (`cmake --version`).
- A GPU driver. GPUI renders with DirectX. A remote session with no GPU will compile and then fail to open a window.

```powershell
cargo build --release
cargo run --release
```

The release binary is `target\release\gpui-toolkit.exe`.

### macOS

macOS 15 or later, plus Xcode Command Line Tools:

```bash
xcode-select --install
xcode-select -p
cargo run --release
```

GPUI Kit already enables `font-kit`, so text renders without extra feature flags. The binary is `target/release/gpui-toolkit`.

### Linux

Verified package set for Ubuntu 24.04, matching [GPUI Kit's install guide](https://gpui-kit.com/docs/installation):

```bash
sudo apt update
sudo apt install -y gcc g++ pkg-config libfontconfig1-dev libwayland-dev \
  libxkbcommon-dev libxkbcommon-x11-dev libx11-xcb-dev libssl-dev \
  libzstd-dev libvulkan-dev
```

Other distributions need the same libraries under their own package names. A window also needs a graphical X11 or Wayland session and a working Vulkan driver. `libvulkan1` alone is not a driver.

```bash
cargo run --release
```

Debug builds of GPUI are optimized via `[profile.dev.package]` in `Cargo.toml`, so `cargo run` is usable. `cargo run --release` is still the one to keep open.

## Run

```bash
cargo run --release
```

The popup opens immediately. Press Escape to hide it, then the hotkey to bring it back. The terminal prints the hotkey and the config path.

## Add a plugin

Plugins are Rust types compiled into the host. They return search hits. They do not draw windows. The trait lives in `src/plugin.rs`.

```rust
use gpui_toolkit::{Hit, HitAction, HitIcon, HostSnapshot, Plugin};

struct HelloPlugin;

impl Plugin for HelloPlugin {
    fn id(&self) -> &'static str {
        "hello"
    }

    fn search(&self, host: &HostSnapshot) -> Vec<Hit> {
        let query = host.query.trim().to_ascii_lowercase();
        if query.is_empty() || "hello".starts_with(&query) {
            vec![Hit {
                id: "hello".into(),
                group: "Tools",
                title: "Hello".into(),
                subtitle: "Copy a greeting".into(),
                icon: HitIcon::Search,
                action: HitAction::Copy {
                    text: "Hello from gpui-toolkit".into(),
                    paste: host.paste_on_select,
                },
            }]
        } else {
            Vec::new()
        }
    }
}
```

Register it in `builtin_plugins()` in `src/plugin.rs`:

```rust
pub fn builtin_plugins() -> PluginHost {
    PluginHost::new(vec![
        Box::new(TextToolsPlugin),
        Box::new(ClipboardPlugin),
        Box::new(HelloPlugin),
    ])
}
```

`HostSnapshot` includes the current query, whether paste-on-select is enabled, and the clipboard history. Group names used by the window are `Tools`, `Convert`, and `Clipboard`. Any other group is listed after those.

A hit action is one of:

- `HitAction::Copy { text, paste }` — put `text` on the clipboard. When `paste` is true, Enter also sends the platform paste shortcut and closes the popup.
- `HitAction::OpenTextTools { seed }` — open the built-in text panel.
- `HitAction::ClearClipboard` — drop saved history.
- `HitAction::Quit` — exit the process.

Conversion logic that does not touch the UI is in `src/convert.rs` and is covered by `cargo test`.

## Tests

```bash
cargo test
```

Unit tests cover hotkey parsing, clipboard de-duplication, JSON, JWT, time, regex, hashes, and the search wiring for both plugins. They do not open a window. Compiling them still builds GPUI, so the Linux packages above are required.

## Layout

```text
src/lib.rs        startup: config, hotkey, clipboard watcher, window
src/ui.rs         popup, search list, text-tools panel
src/plugin.rs     Plugin trait and the two built-in plugins
src/convert.rs    JSON, JWT, time, regex, hashes
src/clipboard.rs  history, persistence, paste shortcut
src/hotkey.rs     config string → global-hotkey binding
src/config.rs     config.toml location
```

## License

MIT. GPUI and GPUI Kit are Apache-2.0. Icons are Lucide, bundled by GPUI Kit.
