//! Read `~/.local/share/tokrate/current.json` and match a vertical-tab pane
//! to a live burn-rate. Warp does not parse agent logs itself.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

use serde::Deserialize;

use crate::terminal::CLIAgent;

const STALE_SECS: u64 = 20;

#[derive(Debug, Clone, PartialEq)]
pub struct TokrateHit {
    pub live: bool,
    pub tok_per_min: f64,
    pub agent: String,
}

#[derive(Debug, Deserialize)]
struct TokrateFile {
    #[allow(dead_code)]
    updated_at: Option<String>,
    panes: Vec<TokratePane>,
}

#[derive(Debug, Clone, Deserialize)]
struct TokratePane {
    agent: String,
    cwd: Option<String>,
    tok_per_min: f64,
    live: bool,
}

struct Cache {
    mtime: Option<SystemTime>,
    panes: Vec<TokratePane>,
}

static CACHE: Mutex<Cache> = Mutex::new(Cache {
    mtime: None,
    panes: Vec::new(),
});

fn current_json_path() -> PathBuf {
    let home = std::env::var_os("HOME").unwrap_or_default();
    PathBuf::from(home).join(".local/share/tokrate/current.json")
}

fn load_panes() -> Vec<TokratePane> {
    let path = current_json_path();
    let meta = fs::metadata(&path).ok();
    let mtime = meta.and_then(|m| m.modified().ok());
    let Ok(mut cache) = CACHE.lock() else {
        return Vec::new();
    };
    if cache.mtime == mtime && !cache.panes.is_empty() {
        return cache.panes.clone();
    }
    let Ok(raw) = fs::read_to_string(&path) else {
        return cache.panes.clone();
    };
    let Ok(file) = serde_json::from_str::<TokrateFile>(&raw) else {
        return cache.panes.clone();
    };
    if is_stale(&path) {
        // Keep last good snapshot rather than flash empty rows.
    }
    cache.mtime = mtime;
    cache.panes = file.panes;
    cache.panes.clone()
}

fn is_stale(path: &Path) -> bool {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.elapsed().ok())
        .is_some_and(|d| d.as_secs() > STALE_SECS)
}

pub fn hint_from_cli_agent(agent: &CLIAgent) -> Option<&'static str> {
    match agent {
        CLIAgent::Claude => Some("claude"),
        CLIAgent::Codex => Some("codex"),
        CLIAgent::Gemini => Some("gemini"),
        CLIAgent::Unknown => None,
        _ => None,
    }
}

pub fn hint_from_command(cmd: Option<&str>) -> Option<&'static str> {
    let first = cmd?.split_whitespace().next()?;
    let bin = first.rsplit('/').next().unwrap_or(first);
    match bin {
        "claude" => Some("claude"),
        "codex" => Some("codex"),
        "grok" => Some("grok"),
        "gemini" => Some("gemini"),
        _ => None,
    }
}

pub fn hint_from_title(title: &str) -> Option<&'static str> {
    let t = title.to_ascii_lowercase();
    if t.contains("claude") {
        Some("claude")
    } else if t.contains("codex") {
        Some("codex")
    } else if t.contains("grok") {
        Some("grok")
    } else if t.contains("gemini") {
        Some("gemini")
    } else {
        None
    }
}

fn is_ssh(cmd: Option<&str>) -> bool {
    cmd.is_some_and(|c| {
        let bin = c.split_whitespace().next().unwrap_or("");
        bin.rsplit('/').next() == Some("ssh")
    })
}

/// Expand a leading `~` using `home`, then strip a trailing slash.
/// Warp compact tabs display `$HOME` as `~` via `user_friendly_path`.
fn expand_user_path(cwd: &str, home: Option<&str>) -> String {
    let trimmed = cwd.trim_end_matches('/');
    let Some(home) = home.filter(|h| !h.is_empty()) else {
        return trimmed.to_string();
    };
    let home = home.trim_end_matches('/');
    if trimmed == "~" {
        return home.to_string();
    }
    if let Some(rest) = trimmed.strip_prefix("~/") {
        return format!("{home}/{rest}");
    }
    trimmed.to_string()
}

fn normalize_cwd(cwd: &str) -> String {
    expand_user_path(cwd, std::env::var("HOME").ok().as_deref())
}

fn cwd_matches(pane_cwd: &str, tab_cwd: &str) -> bool {
    let a = normalize_cwd(pane_cwd);
    let b = normalize_cwd(tab_cwd);
    a == b || a.ends_with(&b) || b.ends_with(&a)
}

pub fn lookup(tab_cwd: &str, agent_hint: Option<&str>, commandish: Option<&str>) -> Option<TokrateHit> {
    lookup_in(&load_panes(), tab_cwd, agent_hint, commandish)
}

fn lookup_in(
    panes: &[TokratePane],
    tab_cwd: &str,
    agent_hint: Option<&str>,
    commandish: Option<&str>,
) -> Option<TokrateHit> {
    if is_ssh(commandish) {
        return None;
    }
    let hint = agent_hint.or_else(|| hint_from_command(commandish))?;

    let mut matches: Vec<&TokratePane> = panes
        .iter()
        .filter(|p| p.cwd.as_deref().is_some_and(|c| cwd_matches(c, tab_cwd)))
        .filter(|p| p.agent == hint)
        .collect();

    // Warp compact tabs often show `~` or a renamed title. If cwd did not
    // join, a single pane for that agent is enough (two Claudes still
    // require cwd). Prefer the live one when several exist.
    if matches.is_empty() {
        let live: Vec<&TokratePane> = panes
            .iter()
            .filter(|p| p.agent == hint && p.live)
            .collect();
        if live.len() == 1 {
            matches = live;
        } else {
            let same_agent: Vec<&TokratePane> =
                panes.iter().filter(|p| p.agent == hint).collect();
            if same_agent.len() == 1 {
                matches = same_agent;
            }
        }
    }

    matches.sort_by(|a, b| {
        b.live
            .cmp(&a.live)
            .then(b.tok_per_min.partial_cmp(&a.tok_per_min).unwrap_or(std::cmp::Ordering::Equal))
    });

    matches.first().map(|p| TokrateHit {
        live: p.live,
        tok_per_min: p.tok_per_min,
        agent: p.agent.clone(),
    })
}

pub fn format_tok_per_min(n: f64) -> String {
    let v = n.abs();
    if v >= 1_000_000_000.0 {
        format!("{:.1}B/m", n / 1_000_000_000.0)
    } else if v >= 1_000_000.0 {
        format!("{:.1}M/m", n / 1_000_000.0)
    } else if v >= 1_000.0 {
        format!("{:.0}K/m", n / 1_000.0)
    } else {
        format!("{:.0}/m", n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pane(agent: &str, cwd: &str, live: bool, rate: f64) -> TokratePane {
        TokratePane {
            agent: agent.into(),
            cwd: Some(cwd.into()),
            tok_per_min: rate,
            live,
        }
    }

    #[test]
    fn matches_claude_at_cwd() {
        let panes = vec![
            pane("claude", "/Users/e/proj", true, 280_000.0),
            pane("grok", "/Users/e/proj", true, 10_000.0),
        ];
        let hit = lookup_in(&panes, "/Users/e/proj", Some("claude"), None).unwrap();
        assert!(hit.live);
        assert!((hit.tok_per_min - 280_000.0).abs() < 1.0);
    }

    #[test]
    fn ssh_is_never_decorated() {
        let panes = vec![pane("grok", "/Users/e/proj", true, 146_000.0)];
        assert!(lookup_in(&panes, "/Users/e/proj", None, Some("ssh host")).is_none());
    }

    #[test]
    fn grok_from_command_name() {
        let panes = vec![pane("grok", "/Users/e/proj", true, 146_000.0)];
        let hit = lookup_in(&panes, "/Users/e/proj", None, Some("grok")).unwrap();
        assert_eq!(hit.agent, "grok");
        assert!(lookup_in(&panes, "/Users/e/proj", None, Some("ls")).is_none());
    }

    #[test]
    fn format_rate_uses_k_and_m() {
        assert_eq!(format_tok_per_min(280_000.0), "280K/m");
        assert_eq!(format_tok_per_min(16_131.0), "16K/m");
        assert_eq!(format_tok_per_min(1_400_000.0), "1.4M/m");
    }

    #[test]
    fn title_claude_code_is_claude() {
        assert_eq!(hint_from_title("Claude Code"), Some("claude"));
        assert_eq!(hint_from_title("* Claude Code"), Some("claude"));
        assert_eq!(hint_from_title("zsh"), None);
    }

    #[test]
    fn unique_live_agent_matches_when_cwd_differs() {
        let panes = vec![
            pane("claude", "/Users/e", true, 16_131.0),
            pane("claude", "/other", false, 0.0),
        ];
        let hit = lookup_in(&panes, "/not/the/same", Some("claude"), None).unwrap();
        assert!(hit.live);
        assert!((hit.tok_per_min - 16_131.0).abs() < 1.0);
    }

    #[test]
    fn unique_idle_agent_matches_when_only_one_pane() {
        let panes = vec![pane("claude", "/Users/e", false, 0.0)];
        let hit = lookup_in(&panes, "~", Some("claude"), None).unwrap();
        assert!(!hit.live);
        assert_eq!(hit.agent, "claude");
    }

    #[test]
    fn two_live_agents_do_not_guess_cwd() {
        let panes = vec![
            pane("claude", "/a", true, 1.0),
            pane("claude", "/b", true, 2.0),
        ];
        assert!(lookup_in(&panes, "/c", Some("claude"), None).is_none());
    }

    #[test]
    fn tilde_tab_cwd_matches_home_pane() {
        assert_eq!(
            expand_user_path("~", Some("/Users/e")),
            "/Users/e"
        );
        assert_eq!(
            expand_user_path("~/proj", Some("/Users/e")),
            "/Users/e/proj"
        );
        assert_eq!(
            expand_user_path("/Users/e/proj", Some("/Users/e")),
            "/Users/e/proj"
        );
    }

    #[test]
    fn lookup_expands_tilde_tab_cwd() {
        let home = std::env::var("HOME").unwrap_or_else(|_| "/Users/e".into());
        let panes = vec![pane("claude", &home, true, 16_131.0)];
        let hit = lookup_in(&panes, "~", Some("claude"), None).unwrap();
        assert!(hit.live);
        assert!((hit.tok_per_min - 16_131.0).abs() < 1.0);
        let nested = format!("{home}/proj");
        let panes = vec![pane("claude", &nested, true, 1.0)];
        assert!(lookup_in(&panes, "~/proj", Some("claude"), None).is_some());
    }
}
