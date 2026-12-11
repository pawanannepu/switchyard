//! The scrubber: the last line filter every log line passes through
//! (spec 0005, AC-6, *Scrubber patterns*), and the secret registry it masks
//! exact values from.

use std::borrow::Cow;
use std::collections::{BTreeMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, OnceLock, RwLock};

use aho_corasick::{AhoCorasick, MatchKind};
use regex::{Captures, Regex, RegexBuilder};

/// A formatted event longer than this (in bytes, without its final newline)
/// is cut to it after scrubbing.
pub const EVENT_LIMIT: usize = 16384;

/// Registered values shorter than this are ignored.
const MIN_SECRET_BYTES: usize = 8;
/// The registry keeps at most this many values, dropping the oldest.
const MAX_SECRETS: usize = 1024;
/// Room for the lazy private key body (`.{0,8192}?`), which compiles large.
const REGEX_SIZE_LIMIT: usize = 64 << 20;

/// How many masks of each kind a scrub (or a bundle build) made. Never values.
pub type MaskCounts = BTreeMap<&'static str, u32>;

/// The result of [`scrub`]: the masked text, and how many masks of each kind.
#[derive(Debug)]
pub struct Scrubbed<'a> {
    /// The text with every match replaced. Borrowed when nothing matched.
    pub text: Cow<'a, str>,
    /// Masks made, per kind (`secret`, `github_token`, …).
    pub counts: MaskCounts,
}

/// Decides whether a regex match is really a secret (the checks the `regex`
/// crate can't express, having no look behind).
type Keep = fn(&str, &Captures<'_>) -> bool;

struct Pattern {
    kind: &'static str,
    src: &'static str,
    /// Compiled the first time the prefilter says a line may hold this kind,
    /// so a clean log never pays for a regex (and startup stays fast).
    re: OnceLock<Option<Regex>>,
    template: &'static str,
    keep: Keep,
}

impl Pattern {
    fn regex(&self) -> Option<&Regex> {
        self.re
            .get_or_init(|| {
                RegexBuilder::new(self.src)
                    .size_limit(REGEX_SIZE_LIMIT)
                    .build()
                    .ok()
            })
            .as_ref()
    }
}

struct Patterns {
    list: Vec<Pattern>,
    /// Every literal some pattern needs, ASCII case insensitive, so a clean
    /// line costs one scan and runs no regex.
    prefilter: Option<AhoCorasick>,
    /// For each prefilter literal, the pattern it gates.
    gates: Vec<usize>,
}

/// The literals each pattern's match must contain, by kind (a superset test).
const LITERALS: &[(&str, &[&str])] = &[
    ("private_key", &["PRIVATE KEY-----"]),
    ("anthropic_key", &["sk-ant-"]),
    ("openai_key", &["sk-"]),
    ("google_api_key", &["AIza"]),
    (
        "github_token",
        &["ghp_", "gho_", "ghu_", "ghs_", "ghr_", "github_pat_"],
    ),
    ("aws_access_key", &["AKIA", "ASIA"]),
    (
        "slack_token",
        &["xoxa-", "xoxb-", "xoxp-", "xoxr-", "xoxs-"],
    ),
    ("jwt", &["eyJ"]),
    ("bearer", &["bearer"]),
    ("url_userinfo", &["://"]),
    (
        "secret_assignment",
        &[
            "token",
            "secret",
            "password",
            "passwd",
            "api",
            "private",
            "access",
            "credential",
        ],
    ),
];

/// The built in patterns, in table order (spec 0005, *Scrubber patterns*).
const TABLE: &[(&str, &str, &str, Keep)] = &[
    (
        "private_key",
        r"(?s)-----BEGIN [A-Z ]*PRIVATE KEY-----.{0,8192}?(-----END [A-Z ]*PRIVATE KEY-----|\z)",
        "[redacted:private_key]",
        always,
    ),
    (
        "anthropic_key",
        r"\bsk-ant-[A-Za-z0-9_\-]{20,}",
        "[redacted:anthropic_key]",
        always,
    ),
    (
        "openai_key",
        r"\bsk-(proj-|svcacct-)?[A-Za-z0-9_\-]{20,}",
        "[redacted:openai_key]",
        always,
    ),
    (
        "google_api_key",
        r"\bAIza[0-9A-Za-z_\-]{35}",
        "[redacted:google_api_key]",
        always,
    ),
    (
        "github_token",
        r"\b(gh[pousr]_[A-Za-z0-9]{36,}|github_pat_[A-Za-z0-9_]{22,})",
        "[redacted:github_token]",
        always,
    ),
    (
        "aws_access_key",
        r"\b(AKIA|ASIA)[0-9A-Z]{16}\b",
        "[redacted:aws_access_key]",
        always,
    ),
    (
        "slack_token",
        r"\bxox[abprs]-[A-Za-z0-9\-]{10,}",
        "[redacted:slack_token]",
        always,
    ),
    (
        "jwt",
        r"\beyJ[A-Za-z0-9_\-]{8,}\.[A-Za-z0-9_\-]{8,}\.[A-Za-z0-9_\-]{8,}",
        "[redacted:jwt]",
        always,
    ),
    (
        "bearer",
        r"(?i)\b(bearer)\s+[A-Za-z0-9._~+/=\-]{16,}",
        "${1} [redacted:bearer]",
        always,
    ),
    (
        "url_userinfo",
        r"(?i)\b([a-z][a-z0-9+.\-]*://)[^/\s:@]+(:[^/\s@]+)?@",
        "${1}[redacted:url_userinfo]@",
        keep_userinfo,
    ),
    (
        "secret_assignment",
        r#"(?i)(["']?)\b((?:--)?[A-Z0-9_\-]*(?:TOKEN|SECRET|PASSWORD|PASSWD|API[_\-]?KEY|PRIVATE[_\-]KEY|ACCESS[_\-]KEY|CREDENTIAL)[A-Z0-9_\-]*)(["']?)(\s*[=:]\s*)("(?:[^"\\]|\\.)*"|'[^']*'|[^\s"',;]+)"#,
        "${1}${2}${3}${4}[redacted:secret_assignment]",
        keep_assignment,
    ),
];

fn always(_: &str, _: &Captures<'_>) -> bool {
    true
}

/// `ssh://git@host` stays: a user only form shorter than 8 characters is kept.
fn keep_userinfo(_: &str, caps: &Captures<'_>) -> bool {
    if caps.get(2).is_some() {
        return true;
    }
    let (Some(all), Some(scheme)) = (caps.get(0), caps.get(1)) else {
        return false;
    };
    // The user is everything between the scheme and the final `@`.
    all.len() - scheme.len() > 8
}

/// `max_tokens=4096` stays: counters and digit only values aren't secrets.
fn keep_assignment(_: &str, caps: &Captures<'_>) -> bool {
    let name = caps
        .get(2)
        .map(|m| m.as_str().to_ascii_uppercase())
        .unwrap_or_default();
    if ["_TOKENS", "_TOKEN_COUNT", "TOKENS", "_COUNT"]
        .iter()
        .any(|end| name.ends_with(end))
    {
        return false;
    }
    let value = caps.get(5).map_or("", |m| m.as_str());
    let bare = value.trim_matches(|c| c == '"' || c == '\'');
    !(!bare.is_empty() && bare.bytes().all(|b| b.is_ascii_digit()))
}

static PATTERNS: LazyLock<Patterns> = LazyLock::new(|| {
    // Each pattern is a constant with a unit test, so a failed compile can't
    // ship; one that failed anyway is skipped and the rest keep working.
    let list: Vec<Pattern> = TABLE
        .iter()
        .map(|&(kind, src, template, keep)| Pattern {
            kind,
            src,
            re: OnceLock::new(),
            template,
            keep,
        })
        .collect();
    let mut needles = Vec::new();
    let mut gates = Vec::new();
    for (index, pattern) in list.iter().enumerate() {
        let literals = LITERALS
            .iter()
            .find(|(kind, _)| *kind == pattern.kind)
            .map_or(&[][..], |(_, l)| *l);
        for literal in literals {
            needles.push(*literal);
            gates.push(index);
        }
    }
    let prefilter = AhoCorasick::builder()
        .ascii_case_insensitive(true)
        .build(&needles)
        .ok();
    Patterns {
        list,
        prefilter,
        gates,
    }
});

/// One match found, before overlaps are resolved.
struct Found {
    start: usize,
    end: usize,
    /// 0 for the registry, then table order.
    priority: usize,
    kind: &'static str,
    replacement: Cow<'static, str>,
}

/// Build the prefilter and the registry now, so the first log line isn't
/// slowed by it. `init` calls this; the regexes still compile on first need.
#[cfg(feature = "init")]
pub fn warm() {
    LazyLock::force(&PATTERNS);
    let _ = secrets().snapshot();
}

/// Mask every registered secret and every built in pattern in `text`, in one
/// pass: the leftmost match wins (the registry, then table order, when two
/// start at the same byte), and a match overlapping a kept one is dropped.
/// Nothing written is matched again, and each secret is counted once.
pub fn scrub(text: &str) -> Scrubbed<'_> {
    let registry = secrets().snapshot();
    let patterns = &*PATTERNS;
    let mut hits = [false; 16];
    if let Some(prefilter) = &patterns.prefilter {
        for m in prefilter.find_overlapping_iter(text) {
            if let Some(&index) = patterns.gates.get(m.pattern().as_usize())
                && let Some(hit) = hits.get_mut(index)
            {
                *hit = true;
            }
        }
    }
    let registry_hit = registry
        .automaton
        .as_ref()
        .is_some_and(|ac| ac.is_match(text));
    if !registry_hit && !hits.iter().any(|h| *h) {
        return Scrubbed {
            text: Cow::Borrowed(text),
            counts: MaskCounts::new(),
        };
    }

    let mut found = Vec::new();
    if let Some(ac) = registry.automaton.as_ref().filter(|_| registry_hit) {
        for m in ac.find_iter(text) {
            found.push(Found {
                start: m.start(),
                end: m.end(),
                priority: 0,
                kind: "secret",
                replacement: Cow::Borrowed("[redacted:secret]"),
            });
        }
    }
    for (index, pattern) in patterns.list.iter().enumerate() {
        if !hits.get(index).copied().unwrap_or(false) {
            continue;
        }
        let Some(re) = pattern.regex() else { continue };
        for caps in re.captures_iter(text) {
            let Some(all) = caps.get(0) else { continue };
            if !(pattern.keep)(text, &caps) {
                continue;
            }
            let mut replacement = String::new();
            caps.expand(pattern.template, &mut replacement);
            found.push(Found {
                start: all.start(),
                end: all.end(),
                priority: index + 1,
                kind: pattern.kind,
                replacement: Cow::Owned(replacement),
            });
        }
    }
    found.sort_by_key(|f| (f.start, f.priority));

    let mut out = String::with_capacity(text.len());
    let mut counts = MaskCounts::new();
    let mut at = 0;
    for f in found {
        if f.start < at {
            continue;
        }
        out.push_str(text.get(at..f.start).unwrap_or_default());
        out.push_str(&f.replacement);
        *counts.entry(f.kind).or_default() += 1;
        at = f.end;
    }
    if counts.is_empty() {
        return Scrubbed {
            text: Cow::Borrowed(text),
            counts,
        };
    }
    out.push_str(text.get(at..).unwrap_or_default());
    Scrubbed {
        text: Cow::Owned(out),
        counts,
    }
}

/// Cut `text` to at most `limit` bytes on a UTF-8 boundary, adding
/// ` [truncated <n> bytes]` (where `n` is the bytes removed) when it was cut.
pub fn truncate_marked(text: &str, limit: usize) -> Cow<'_, str> {
    if text.len() <= limit {
        return Cow::Borrowed(text);
    }
    let cut = text.floor_char_boundary(limit);
    let kept = text.get(..cut).unwrap_or_default();
    Cow::Owned(format!("{kept} [truncated {} bytes]", text.len() - cut))
}

/// Apply the 16 KiB event cap (AC-6): an event longer than [`EVENT_LIMIT`]
/// is cut on a UTF-8 boundary, marked, and keeps its final newline.
pub fn cap_event(event: &str) -> Cow<'_, str> {
    let (body, newline) = match event.strip_suffix('\n') {
        Some(body) => (body, "\n"),
        None => (event, ""),
    };
    match truncate_marked(body, EVENT_LIMIT) {
        Cow::Borrowed(_) => Cow::Borrowed(event),
        Cow::Owned(mut cut) => {
            cut.push_str(newline);
            Cow::Owned(cut)
        }
    }
}

/// The secret name rule (spec 0005): does an environment variable with this
/// name hold a secret, so its value is registered?
pub fn is_secret_name(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    // `_AUTHORIZATION` contains `AUTHOR`, so it's checked before that exclusion.
    if upper.ends_with("_AUTHORIZATION") {
        return true;
    }
    if upper.contains("AUTHOR") || upper == "SSH_AUTH_SOCK" {
        return false;
    }
    const PARTS: &[&str] = &[
        "TOKEN",
        "SECRET",
        "PASSWORD",
        "PASSWD",
        "API_KEY",
        "APIKEY",
        "PRIVATE_KEY",
        "ACCESS_KEY",
        "CREDENTIAL",
    ];
    PARTS.iter().any(|p| upper.contains(p))
        || upper == "AUTH"
        || upper.starts_with("AUTH_")
        || upper.ends_with("_AUTH")
}

/// The exact values [`scrub`] masks as `[redacted:secret]`, wherever they
/// show up later. Get it with [`secrets`].
pub struct SecretRegistry {
    inner: RwLock<Arc<Registry>>,
    warned_full: AtomicBool,
}

#[derive(Default)]
struct Registry {
    /// Registered values, oldest first.
    order: VecDeque<String>,
    known: HashSet<String>,
    automaton: Option<AhoCorasick>,
}

impl SecretRegistry {
    fn new() -> Self {
        Self {
            inner: RwLock::new(Arc::new(Registry::default())),
            warned_full: AtomicBool::new(false),
        }
    }

    fn snapshot(&self) -> Arc<Registry> {
        Arc::clone(&self.inner.read().unwrap_or_else(|e| e.into_inner()))
    }

    /// Mask `value` in every later log line and bundle. Values shorter than
    /// 8 bytes are ignored, duplicates are kept once, and a full registry
    /// (1024 values) drops its oldest. A value is never removed otherwise.
    pub fn register(&self, value: &str) {
        if value.len() < MIN_SECRET_BYTES {
            return;
        }
        let dropped = {
            let mut guard = self.inner.write().unwrap_or_else(|e| e.into_inner());
            if guard.known.contains(value) {
                return;
            }
            let mut next = Registry {
                order: guard.order.clone(),
                known: guard.known.clone(),
                automaton: None,
            };
            let mut dropped = false;
            while next.order.len() >= MAX_SECRETS {
                if let Some(old) = next.order.pop_front() {
                    next.known.remove(&old);
                    dropped = true;
                }
            }
            next.order.push_back(value.to_owned());
            next.known.insert(value.to_owned());
            next.automaton = build_automaton(&next.order);
            *guard = Arc::new(next);
            dropped
        };
        if dropped && !self.warned_full.swap(true, Ordering::Relaxed) {
            tracing::warn!(
                limit = MAX_SECRETS,
                "secret registry full, dropping the oldest values"
            );
        }
    }

    /// How many values are registered.
    pub fn len(&self) -> usize {
        self.snapshot().order.len()
    }

    /// Whether no value is registered.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl std::fmt::Debug for SecretRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SecretRegistry")
            .field("count", &self.len())
            .finish()
    }
}

/// One leftmost longest automaton over each value and its `Debug` escaped form.
fn build_automaton(values: &VecDeque<String>) -> Option<AhoCorasick> {
    let mut needles: Vec<String> = Vec::with_capacity(values.len() * 2);
    for v in values {
        needles.push(v.clone());
        let debug = format!("{v:?}");
        let escaped = debug
            .strip_prefix('"')
            .and_then(|d| d.strip_suffix('"'))
            .unwrap_or(&debug);
        if escaped != v {
            needles.push(escaped.to_owned());
        }
    }
    AhoCorasick::builder()
        .match_kind(MatchKind::LeftmostLongest)
        .build(&needles)
        .ok()
}

/// The process wide secret registry.
pub fn secrets() -> &'static SecretRegistry {
    static REGISTRY: LazyLock<SecretRegistry> = LazyLock::new(SecretRegistry::new);
    &REGISTRY
}

#[cfg(test)]
mod tests {
    use super::*;

    fn masked(text: &str) -> String {
        scrub(text).text.into_owned()
    }

    fn ghp() -> String {
        format!("ghp_{}", "a1B2".repeat(9))
    }

    #[test]
    fn every_pattern_should_compile() {
        assert_eq!(PATTERNS.list.len(), TABLE.len());
        for pattern in &PATTERNS.list {
            assert!(
                pattern.regex().is_some(),
                "{} does not compile",
                pattern.kind
            );
        }
        assert!(PATTERNS.prefilter.is_some() && PATTERNS.list.len() <= 16);
        // Every pattern is gated by at least one literal.
        for index in 0..PATTERNS.list.len() {
            assert!(
                PATTERNS.gates.contains(&index),
                "pattern {index} has no literal"
            );
        }
    }

    #[test]
    fn clean_text_should_be_borrowed_and_uncounted() {
        let s = scrub("run ended run_id=01J status=done");
        assert!(matches!(s.text, Cow::Borrowed(_)) && s.counts.is_empty());
    }

    #[test]
    fn private_key_should_be_masked_and_near_miss_kept() {
        let text = "x -----BEGIN RSA PRIVATE KEY-----\nMIIabc\n-----END RSA PRIVATE KEY----- y";
        assert_eq!(masked(text), "x [redacted:private_key] y");
        assert_eq!(
            masked("-----BEGIN PUBLIC KEY-----"),
            "-----BEGIN PUBLIC KEY-----"
        );
    }

    #[test]
    fn stray_private_key_header_should_mask_at_most_8_kib_after_it() {
        // With no END line, the key runs to the end of the event, if that is
        // within 8 KiB; text past that is never swallowed.
        let short = format!("a -----BEGIN PRIVATE KEY-----{}", "z".repeat(5_000));
        assert_eq!(masked(&short), "a [redacted:private_key]");
        let long = format!("-----BEGIN PRIVATE KEY-----{}", "z".repeat(20_000));
        assert!(masked(&long).len() >= 20_000);
    }

    #[test]
    fn anthropic_key_should_be_masked_and_near_miss_kept() {
        assert_eq!(
            masked(&format!("k sk-ant-{}", "a".repeat(24))),
            "k [redacted:anthropic_key]"
        );
        assert_eq!(masked("sk-ant-short"), "sk-ant-short");
    }

    #[test]
    fn openai_key_should_be_masked_and_near_miss_kept() {
        assert_eq!(
            masked(&format!("sk-proj-{}", "b".repeat(24))),
            "[redacted:openai_key]"
        );
        assert_eq!(
            masked("risk-assessment-for-payments-2026"),
            "risk-assessment-for-payments-2026"
        );
    }

    #[test]
    fn google_api_key_should_be_masked_and_near_miss_kept() {
        assert_eq!(
            masked(&format!("AIza{}", "c".repeat(35))),
            "[redacted:google_api_key]"
        );
        assert_eq!(masked("AIzaShort"), "AIzaShort");
    }

    #[test]
    fn github_token_should_be_masked_and_near_miss_kept() {
        assert_eq!(
            masked(&format!("using {}", ghp())),
            "using [redacted:github_token]"
        );
        assert_eq!(
            masked(&format!("github_pat_{}", "d".repeat(22))),
            "[redacted:github_token]"
        );
        assert_eq!(masked("ghp_short"), "ghp_short");
    }

    #[test]
    fn aws_access_key_should_be_masked_and_near_miss_kept() {
        assert_eq!(masked("AKIAABCDEFGHIJKLMNOP"), "[redacted:aws_access_key]");
        assert_eq!(masked("AKIAabcdefghijklmnop"), "AKIAabcdefghijklmnop");
    }

    #[test]
    fn slack_token_should_be_masked_and_near_miss_kept() {
        assert_eq!(masked("xoxb-1234567890-abc"), "[redacted:slack_token]");
        assert_eq!(masked("xoxb-12"), "xoxb-12");
    }

    #[test]
    fn jwt_should_be_masked_and_near_miss_kept() {
        assert_eq!(
            masked("eyJhbGciOiJI.eyJzdWIiOiIx.SflKxwRJSMeKK"),
            "[redacted:jwt]"
        );
        assert_eq!(masked("eyJabc.def"), "eyJabc.def");
    }

    #[test]
    fn bearer_should_be_masked_and_near_miss_kept() {
        assert_eq!(
            masked("Authorization: Bearer abcdefghijklmnop1234"),
            "Authorization: Bearer [redacted:bearer]"
        );
        assert_eq!(masked("bearer of news"), "bearer of news");
    }

    #[test]
    fn url_userinfo_should_be_masked_and_git_user_kept() {
        assert_eq!(
            masked("https://u:p@host/x"),
            "https://[redacted:url_userinfo]@host/x"
        );
        assert_eq!(
            masked("https://abcdefgh12345678@github.com"),
            "https://[redacted:url_userinfo]@github.com"
        );
        assert_eq!(masked("ssh://git@github.com"), "ssh://git@github.com");
    }

    #[test]
    fn secret_assignment_should_be_masked_and_counters_kept() {
        assert_eq!(
            masked(r#""password": "x""#),
            r#""password": [redacted:secret_assignment]"#
        );
        assert_eq!(
            masked("--api-key=x"),
            "--api-key=[redacted:secret_assignment]"
        );
        assert_eq!(masked("max_tokens=4096"), "max_tokens=4096");
        assert_eq!(masked("token=4096"), "token=4096");
        assert_eq!(masked("GIT_AUTHOR_NAME=x"), "GIT_AUTHOR_NAME=x");
    }

    #[test]
    fn assigned_token_should_be_masked_once_and_counted_once() {
        let line = format!("GITHUB_TOKEN={}", ghp());
        let s = scrub(&line);
        assert_eq!(s.text, "GITHUB_TOKEN=[redacted:secret_assignment]");
        assert_eq!(s.counts.values().sum::<u32>(), 1);
    }

    #[test]
    fn registered_value_should_be_masked_and_short_one_ignored() {
        let registry = secrets();
        registry.register("8bytes!!");
        registry.register("7bytes!");
        assert_eq!(
            masked("a 8bytes!! b 7bytes!"),
            "a [redacted:secret] b 7bytes!"
        );
    }

    #[test]
    fn registered_value_should_be_masked_in_its_debug_form_too() {
        secrets().register("quote\"inside-val");
        assert_eq!(
            masked(r#"value="quote\"inside-val""#),
            r#"value="[redacted:secret]""#
        );
    }

    #[test]
    fn registry_debug_should_print_only_the_count() {
        secrets().register("registry-debug-value");
        let debug = format!("{:?}", secrets());
        assert!(debug.contains("count") && !debug.contains("registry-debug-value"));
    }

    #[test]
    fn big_event_should_be_cut_to_16_kib_on_a_char_boundary() {
        let event = format!("{}\n", "é".repeat(20 * 1024));
        let out = cap_event(&event);
        let marker_at = out.find(" [truncated ").unwrap();
        assert_eq!(marker_at, EVENT_LIMIT);
        assert!(out.ends_with(" bytes]\n"));
        assert_eq!(
            out,
            format!(
                "{} [truncated {} bytes]\n",
                "é".repeat(EVENT_LIMIT / 2),
                event.len() - 1 - EVENT_LIMIT
            )
        );
    }

    #[test]
    fn secret_name_rule_should_match_secrets_and_skip_author_and_ssh_sock() {
        let yes = [
            "GITHUB_TOKEN",
            "AWS_SECRET_ACCESS_KEY",
            "AUTH",
            "AUTH_X",
            "NPM_AUTH",
            "X_AUTHORIZATION",
            "OPENAI_API_KEY",
        ];
        let no = ["GIT_AUTHOR_NAME", "SSH_AUTH_SOCK", "PATH", "AUTHORITY"];
        assert!(yes.iter().all(|n| is_secret_name(n)));
        assert!(no.iter().all(|n| !is_secret_name(n)));
    }
}
