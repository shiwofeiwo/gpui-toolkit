use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

pub const HISTORY_LIMIT: usize = 100;
const MAX_TEXT_BYTES: usize = 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipItem {
    pub text: String,
    pub at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StoredClip {
    text: String,
    at_ms: i64,
}

/// Insert `text` at the front of the history.
///
/// Consecutive duplicates are ignored. An older copy of the same text moves
/// to the front. Empty and oversized values are ignored. Returns whether the
/// list changed.
pub fn record_clip(items: &mut Vec<ClipItem>, text: &str, at_ms: i64, limit: usize) -> bool {
    if text.trim().is_empty() || text.len() > MAX_TEXT_BYTES {
        return false;
    }
    if items.first().is_some_and(|item| item.text == text) {
        return false;
    }
    items.retain(|item| item.text != text);
    items.insert(
        0,
        ClipItem {
            text: text.to_string(),
            at_ms,
        },
    );
    if items.len() > limit {
        items.truncate(limit);
    }
    true
}

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

enum Command {
    SetText { text: String, ack: Sender<()> },
    Clear { ack: Sender<()> },
}

struct Shared {
    items: Mutex<Vec<ClipItem>>,
    generation: Mutex<u64>,
    path: PathBuf,
}

#[derive(Clone)]
pub struct ClipboardService {
    shared: Arc<Shared>,
    commands: Sender<Command>,
}

impl ClipboardService {
    pub fn start(path: PathBuf) -> Self {
        let items = load_history(&path);
        let shared = Arc::new(Shared {
            items: Mutex::new(items),
            generation: Mutex::new(0),
            path,
        });
        let (tx, rx) = mpsc::channel();
        let worker = Arc::clone(&shared);
        thread::Builder::new()
            .name("clipboard".into())
            .spawn(move || watch_loop(worker, rx))
            .expect("spawn clipboard watcher");
        Self {
            shared,
            commands: tx,
        }
    }

    pub fn snapshot(&self) -> Vec<ClipItem> {
        self.shared
            .items
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .clone()
    }

    pub fn generation(&self) -> u64 {
        *self
            .shared
            .generation
            .lock()
            .unwrap_or_else(|err| err.into_inner())
    }

    /// Replace the system clipboard, then wait until the watcher has applied it.
    pub fn set_text(&self, text: &str) {
        let (ack_tx, ack_rx) = mpsc::channel();
        if self
            .commands
            .send(Command::SetText {
                text: text.to_string(),
                ack: ack_tx,
            })
            .is_err()
        {
            return;
        }
        let _ = ack_rx.recv_timeout(Duration::from_millis(400));
    }

    pub fn clear(&self) {
        let (ack_tx, ack_rx) = mpsc::channel();
        if self.commands.send(Command::Clear { ack: ack_tx }).is_err() {
            return;
        }
        let _ = ack_rx.recv_timeout(Duration::from_millis(400));
    }
}

fn watch_loop(shared: Arc<Shared>, commands: Receiver<Command>) {
    let mut clipboard = arboard::Clipboard::new().ok();
    let mut last_seen = String::new();
    loop {
        while let Ok(command) = commands.try_recv() {
            match command {
                Command::SetText { text, ack } => {
                    if clipboard.is_none() {
                        clipboard = arboard::Clipboard::new().ok();
                    }
                    if let Some(board) = clipboard.as_mut() {
                        if board.set_text(text.clone()).is_ok() {
                            last_seen = text;
                        }
                    }
                    let _ = ack.send(());
                }
                Command::Clear { ack } => {
                    {
                        let mut items = shared.items.lock().unwrap_or_else(|err| err.into_inner());
                        items.clear();
                        save_history(&shared.path, &items);
                    }
                    bump(&shared);
                    last_seen.clear();
                    let _ = ack.send(());
                }
            }
        }

        if clipboard.is_none() {
            clipboard = arboard::Clipboard::new().ok();
        }
        if let Some(board) = clipboard.as_mut() {
            if let Ok(text) = board.get_text() {
                if text != last_seen {
                    last_seen = text.clone();
                    let mut items = shared.items.lock().unwrap_or_else(|err| err.into_inner());
                    if record_clip(&mut items, &text, now_ms(), HISTORY_LIMIT) {
                        save_history(&shared.path, &items);
                        drop(items);
                        bump(&shared);
                    }
                }
            }
        }

        thread::sleep(Duration::from_millis(350));
    }
}

fn bump(shared: &Shared) {
    let mut generation = shared
        .generation
        .lock()
        .unwrap_or_else(|err| err.into_inner());
    *generation = generation.wrapping_add(1);
}

fn load_history(path: &Path) -> Vec<ClipItem> {
    let Ok(text) = fs::read_to_string(path) else {
        return Vec::new();
    };
    let Ok(stored) = serde_json::from_str::<Vec<StoredClip>>(&text) else {
        return Vec::new();
    };
    stored
        .into_iter()
        .filter(|item| !item.text.is_empty())
        .take(HISTORY_LIMIT)
        .map(|item| ClipItem {
            text: item.text,
            at_ms: item.at_ms,
        })
        .collect()
}

fn save_history(path: &Path, items: &[ClipItem]) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let stored: Vec<StoredClip> = items
        .iter()
        .map(|item| StoredClip {
            text: item.text.clone(),
            at_ms: item.at_ms,
        })
        .collect();
    if let Ok(json) = serde_json::to_string_pretty(&stored) {
        let _ = fs::write(path, json);
    }
}

/// Type Ctrl+V, or Command+V on macOS, into the previously focused application.
pub fn paste_into_previous_app() {
    thread::spawn(|| {
        thread::sleep(Duration::from_millis(120));
        if let Err(err) = send_paste() {
            eprintln!("paste shortcut failed: {err}");
        }
    });
}

fn send_paste() -> Result<(), String> {
    use enigo::{Direction, Enigo, Key, Keyboard, Settings};
    let mut enigo = Enigo::new(&Settings::default()).map_err(|err| err.to_string())?;
    let modifier = if cfg!(target_os = "macos") {
        Key::Meta
    } else {
        Key::Control
    };
    enigo
        .key(modifier, Direction::Press)
        .map_err(|err| err.to_string())?;
    enigo
        .key(Key::Unicode('v'), Direction::Click)
        .map_err(|err| err.to_string())?;
    enigo
        .key(modifier, Direction::Release)
        .map_err(|err| err.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_dedups_and_promotes() {
        let mut items = Vec::new();
        assert!(record_clip(&mut items, "a", 1, 10));
        assert!(!record_clip(&mut items, "a", 2, 10));
        assert!(!record_clip(&mut items, "   ", 3, 10));
        assert!(record_clip(&mut items, "b", 4, 10));
        assert_eq!(items[0].text, "b");
        assert!(record_clip(&mut items, "a", 5, 10));
        assert_eq!(
            items
                .iter()
                .map(|item| item.text.as_str())
                .collect::<Vec<_>>(),
            vec!["a", "b"]
        );
    }

    #[test]
    fn history_respects_the_limit() {
        let mut items = Vec::new();
        for index in 0..5 {
            record_clip(&mut items, &index.to_string(), index, 3);
        }
        assert_eq!(items.len(), 3);
        assert_eq!(items[0].text, "4");
    }
}
