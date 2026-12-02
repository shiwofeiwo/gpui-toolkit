use crate::clipboard::{now_ms, ClipItem};
use crate::convert::{ago, conversions, preview, Conversion};

/// What the launcher should do when a hit is chosen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HitAction {
    /// Open the text-tools panel, seeded with this text.
    OpenTextTools {
        seed: String,
    },
    /// Copy `text`. `paste` also types the platform paste shortcut.
    Copy {
        text: String,
        paste: bool,
    },
    ClearClipboard,
    Quit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HitIcon {
    Search,
    Clipboard,
    Braces,
    Hash,
    Clock,
    Regex,
    Trash,
    Quit,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    pub id: String,
    pub group: &'static str,
    pub title: String,
    pub subtitle: String,
    pub icon: HitIcon,
    pub action: HitAction,
}

/// Read-only view of host state passed into plugins.
pub struct HostSnapshot {
    pub query: String,
    pub paste_on_select: bool,
    pub clips: Vec<ClipItem>,
}

pub trait Plugin: Send + Sync {
    fn id(&self) -> &'static str;
    fn search(&self, host: &HostSnapshot) -> Vec<Hit>;
}

pub struct PluginHost {
    plugins: Vec<Box<dyn Plugin>>,
}

impl PluginHost {
    pub fn new(plugins: Vec<Box<dyn Plugin>>) -> Self {
        Self { plugins }
    }

    pub fn search(&self, host: &HostSnapshot) -> Vec<Hit> {
        let mut hits = Vec::new();
        for plugin in &self.plugins {
            hits.extend(plugin.search(host));
        }
        if query_matches(&host.query, &["quit", "exit"]) {
            hits.insert(
                0,
                Hit {
                    id: "quit".into(),
                    group: "Tools",
                    title: "Quit gpui-toolkit".into(),
                    subtitle: "Stop the host process".into(),
                    icon: HitIcon::Quit,
                    action: HitAction::Quit,
                },
            );
        }
        hits
    }
}

pub fn builtin_plugins() -> PluginHost {
    PluginHost::new(vec![Box::new(TextToolsPlugin), Box::new(ClipboardPlugin)])
}

struct TextToolsPlugin;

const TEXT_KEYWORDS: &[&str] = &[
    "text",
    "convert",
    "json",
    "jwt",
    "hash",
    "md5",
    "sha",
    "time",
    "timestamp",
    "regex",
    "format",
    "minify",
];

impl Plugin for TextToolsPlugin {
    fn id(&self) -> &'static str {
        "text-tools"
    }

    fn search(&self, host: &HostSnapshot) -> Vec<Hit> {
        let query = host.query.trim();
        let found = launcher_conversions(query);
        let mut hits = Vec::new();
        if query.is_empty() || query_matches(query, TEXT_KEYWORDS) || !found.is_empty() {
            hits.push(Hit {
                id: "text-tools".into(),
                group: "Tools",
                title: "Text tools".into(),
                subtitle: "JSON, JWT, time, regex, MD5, SHA-256".into(),
                icon: HitIcon::Braces,
                action: HitAction::OpenTextTools {
                    seed: if query_matches(query, TEXT_KEYWORDS) && found.is_empty() {
                        String::new()
                    } else {
                        query.to_string()
                    },
                },
            });
        }
        hits.extend(
            found
                .into_iter()
                .map(|item| conversion_hit(item, host.paste_on_select)),
        );
        hits
    }
}

fn launcher_conversions(query: &str) -> Vec<Conversion> {
    if query.is_empty() {
        return Vec::new();
    }
    let all = conversions(query);
    let interesting = all
        .iter()
        .any(|item| item.id != "md5" && item.id != "sha256");
    let token = !query.chars().any(char::is_whitespace) && query.chars().count() >= 16;
    if interesting || token || query_matches(query, &["hash", "md5", "sha"]) {
        all
    } else {
        Vec::new()
    }
}

fn conversion_hit(item: Conversion, paste: bool) -> Hit {
    Hit {
        id: format!("convert:{}", item.id),
        group: "Convert",
        title: item.title,
        subtitle: item.detail,
        icon: icon_for_conversion(item.id),
        action: HitAction::Copy {
            text: item.text,
            paste,
        },
    }
}

fn icon_for_conversion(id: &str) -> HitIcon {
    match id {
        "json-pretty" | "json-mini" | "json-error" | "jwt" => HitIcon::Braces,
        "time-local" | "time-utc" | "unix-seconds" | "unix-millis" => HitIcon::Clock,
        "regex" => HitIcon::Regex,
        _ => HitIcon::Hash,
    }
}

struct ClipboardPlugin;

impl Plugin for ClipboardPlugin {
    fn id(&self) -> &'static str {
        "clipboard"
    }

    fn search(&self, host: &HostSnapshot) -> Vec<Hit> {
        let query = host.query.trim().to_ascii_lowercase();
        let mut hits = Vec::new();
        if !host.clips.is_empty() && query_matches(&host.query, &["clear"]) {
            hits.push(Hit {
                id: "clipboard-clear".into(),
                group: "Clipboard",
                title: "Clear clipboard history".into(),
                subtitle: "Forget saved clips. Does not clear the system clipboard.".into(),
                icon: HitIcon::Trash,
                action: HitAction::ClearClipboard,
            });
        }

        let now = now_ms();
        let matched = host
            .clips
            .iter()
            .filter(|item| query.is_empty() || item.text.to_ascii_lowercase().contains(&query));
        for (index, item) in matched.take(12).enumerate() {
            hits.push(Hit {
                id: format!("clip:{index}:{}", item.at_ms),
                group: "Clipboard",
                title: preview(&item.text),
                subtitle: ago(item.at_ms, now),
                icon: HitIcon::Clipboard,
                action: HitAction::Copy {
                    text: item.text.clone(),
                    paste: host.paste_on_select,
                },
            });
        }
        hits
    }
}

fn query_matches(query: &str, keywords: &[&str]) -> bool {
    let query = query.trim().to_ascii_lowercase();
    if query.is_empty() {
        return false;
    }
    keywords
        .iter()
        .any(|keyword| keyword.starts_with(&query) || query.starts_with(keyword))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn host(query: &str, clips: &[&str]) -> HostSnapshot {
        HostSnapshot {
            query: query.into(),
            paste_on_select: true,
            clips: clips
                .iter()
                .enumerate()
                .map(|(index, text)| ClipItem {
                    text: (*text).to_string(),
                    at_ms: index as i64,
                })
                .collect(),
        }
    }

    #[test]
    fn empty_query_lists_tools_and_clips() {
        let hits = builtin_plugins().search(&host("", &["alpha", "beta"]));
        assert!(hits.iter().any(|hit| hit.id == "text-tools"));
        assert!(hits
            .iter()
            .any(|hit| hit.group == "Clipboard" && hit.title.contains("alpha")));
    }

    #[test]
    fn json_query_offers_format_and_the_panel() {
        let hits = builtin_plugins().search(&host(r#"{"a":1}"#, &[]));
        assert!(hits.iter().any(|hit| hit.id == "text-tools"));
        assert!(hits.iter().any(|hit| hit.id == "convert:json-pretty"));
        let pretty = hits
            .iter()
            .find(|hit| hit.id == "convert:json-pretty")
            .unwrap();
        match &pretty.action {
            HitAction::Copy { text, paste: true } => assert!(text.contains('\n')),
            other => panic!("unexpected action {other:?}"),
        }
    }

    #[test]
    fn clipboard_filter_is_case_insensitive() {
        let hits = builtin_plugins().search(&host("World", &["hello world", "other"]));
        let clips: Vec<_> = hits.iter().filter(|hit| hit.group == "Clipboard").collect();
        assert_eq!(clips.len(), 1);
        assert!(clips[0].title.to_ascii_lowercase().contains("hello"));
    }
}
