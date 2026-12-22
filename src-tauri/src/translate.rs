//! Translation of chat text with Google Translate.
//!
//! Messenger's own policy keeps its page from talking to other sites, so the
//! page hands text to `translate_text` and the request is made here. Only the
//! two public Google Translate endpoints are used: the JSON one first, the
//! mobile page when that one fails. Nothing is sent unless the user turned
//! translation on in Settings.

use std::collections::{HashMap, VecDeque};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;
use tauri::{AppHandle, Webview};

/// Target languages offered in Settings (Google Translate codes).
pub const LANGS: &[&str] = &[
    "en", "vi", "es", "fr", "de", "it", "pt", "ru", "ja", "ko", "zh-CN", "zh-TW", "th", "id", "ar",
    "hi", "tr", "nl", "pl", "uk",
];

/// A target language: one of [`LANGS`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Lang(&'static str);

impl Lang {
    pub fn parse(code: &str) -> Option<Self> {
        LANGS.iter().find(|known| **known == code).map(|c| Self(c))
    }

    pub fn code(self) -> &'static str {
        self.0
    }
}

impl Default for Lang {
    fn default() -> Self {
        Self(LANGS[0])
    }
}

impl Serialize for Lang {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.0)
    }
}

/// An unknown code reads as the default so one bad value never resets the
/// rest of the saved preferences.
impl<'de> Deserialize<'de> for Lang {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let code = String::deserialize(deserializer)?;
        Ok(Self::parse(&code).unwrap_or_default())
    }
}

const MAX_SEGMENTS: usize = 60;
const MAX_CHARS: usize = 5000;
/// The mobile page takes the text in the URL, which has to stay short.
const MAX_GET_CHARS: usize = 1500;

const ERR_RATE: &str = "Google Translate is limiting requests, try again later";
const ERR_NET: &str = "could not reach Google Translate";
const ERR_PARSE: &str = "unexpected answer from Google Translate";

enum Fail {
    Rate,
    Net,
    Parse,
}

impl Fail {
    fn message(&self) -> String {
        match self {
            Self::Rate => ERR_RATE,
            Self::Net => ERR_NET,
            Self::Parse => ERR_PARSE,
        }
        .to_string()
    }
}

static CLIENT: LazyLock<Result<reqwest::Client, String>> = LazyLock::new(|| {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .user_agent(
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 \
             (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36",
        )
        .build()
        .map_err(|_| ERR_NET.to_string())
});

fn client() -> Result<&'static reqwest::Client, String> {
    CLIENT.as_ref().map_err(Clone::clone)
}

/// Rejects what a chat page has no business sending.
fn check(texts: &[String]) -> Result<(), String> {
    if texts.is_empty() || texts.len() > MAX_SEGMENTS {
        return Err("nothing to translate".into());
    }
    let mut total = 0;
    for text in texts {
        let count = text.chars().count();
        if count == 0 || text.chars().any(|c| c.is_control() && c != '\n') {
            return Err("text not accepted".into());
        }
        total += count;
    }
    if total > MAX_CHARS {
        return Err("text is too long".into());
    }
    Ok(())
}

/// Text of the JSON answer: the first element holds one row per sentence,
/// whose first item is the translated sentence.
fn parse_json(data: &Value) -> Option<String> {
    let rows = data.get(0)?.as_array()?;
    let text: String = rows.iter().filter_map(|row| row.get(0)?.as_str()).collect();
    (!text.is_empty()).then_some(text)
}

/// Replaces character references in one pass, so "&amp;lt;" stays "&lt;".
fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('&') {
        out.push_str(&rest[..start]);
        rest = &rest[start..];
        let decoded = rest.find(';').filter(|end| *end <= 10).and_then(|end| {
            let name = &rest[1..end];
            let ch = match name {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                _ => name
                    .strip_prefix("#x")
                    .or_else(|| name.strip_prefix("#X"))
                    .and_then(|hex| u32::from_str_radix(hex, 16).ok())
                    .or_else(|| name.strip_prefix('#').and_then(|d| d.parse().ok()))
                    .and_then(char::from_u32),
            };
            ch.map(|c| (c, end))
        });
        match decoded {
            Some((c, end)) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// Text of the mobile page's result element; the class names are the ones
/// Google has used, tried in turn in case it renames one.
fn extract_html(html: &str) -> Option<String> {
    for class in ["result-container", "t0", "result-box"] {
        let marker = format!("class=\"{class}\"");
        let Some(at) = html.find(&marker) else {
            continue;
        };
        let after = &html[at + marker.len()..];
        let Some(open) = after.find('>') else {
            continue;
        };
        let inner = &after[open + 1..];
        let end = inner.find('<').unwrap_or(inner.len());
        let text = unescape(&inner[..end]);
        let text = text.trim();
        if !text.is_empty() {
            return Some(text.to_string());
        }
    }
    None
}

/// The JSON endpoints, each with the client name it expects. Google limits
/// one client name per address on its own, so a block on one does not mean
/// the others are blocked.
const JSON_ENDPOINTS: &[(&str, &str)] = &[
    (
        "https://translate.googleapis.com/translate_a/single",
        "dict-chrome-ex",
    ),
    ("https://translate.google.com/translate_a/single", "gtx"),
];

async fn via_json(
    client: &reqwest::Client,
    (url, name): (&str, &str),
    text: &str,
    to: &str,
) -> Result<String, Fail> {
    let response = client
        .post(url)
        .query(&[("client", name), ("sl", "auto"), ("tl", to), ("dt", "t")])
        .form(&[("q", text)])
        .send()
        .await
        .map_err(|_| Fail::Net)?;
    if response.status().as_u16() == 429 {
        return Err(Fail::Rate);
    }
    if !response.status().is_success() {
        return Err(Fail::Net);
    }
    let body = response.bytes().await.map_err(|_| Fail::Net)?;
    let data: Value = serde_json::from_slice(&body).map_err(|_| Fail::Parse)?;
    parse_json(&data).ok_or(Fail::Parse)
}

async fn via_page(client: &reqwest::Client, text: &str, to: &str) -> Result<String, Fail> {
    if text.chars().count() > MAX_GET_CHARS {
        return Err(Fail::Net);
    }
    let response = client
        .get("https://translate.google.com/m")
        .query(&[("tl", to), ("sl", "auto"), ("q", text)])
        .send()
        .await
        .map_err(|_| Fail::Net)?;
    if response.status().as_u16() == 429 {
        return Err(Fail::Rate);
    }
    if !response.status().is_success() {
        return Err(Fail::Net);
    }
    let html = response.text().await.map_err(|_| Fail::Net)?;
    extract_html(&html).ok_or(Fail::Parse)
}

/// Each JSON endpoint in turn, then the mobile page. When every one fails,
/// the answer is a rate limit if any of them said so.
async fn translate_one(client: &reqwest::Client, text: &str, to: &str) -> Result<String, Fail> {
    let mut limited = false;
    for endpoint in JSON_ENDPOINTS {
        match via_json(client, *endpoint, text, to).await {
            Ok(done) => return Ok(done),
            Err(Fail::Rate) => limited = true,
            Err(_) => {}
        }
    }
    match via_page(client, text, to).await {
        Err(_) if limited => Err(Fail::Rate),
        other => other,
    }
}

/// What was already translated, per target language, least recently used out
/// first. Kept in memory only, so chat text is not written anywhere; a text
/// shown again (a message translated, restored and translated again, or the
/// same one in another chat) does not go back to Google.
const CACHE_MAX: usize = 1000;

#[derive(Default)]
struct Cache {
    map: HashMap<(&'static str, String), String>,
    /// Keys from the least to the most recently used.
    order: VecDeque<(&'static str, String)>,
}

impl Cache {
    fn get(&mut self, to: &'static str, text: &str) -> Option<String> {
        let key = (to, text.to_string());
        let found = self.map.get(&key)?.clone();
        if let Some(at) = self.order.iter().position(|k| *k == key) {
            self.order.remove(at);
        }
        self.order.push_back(key);
        Some(found)
    }

    fn put(&mut self, to: &'static str, text: &str, translated: &str) {
        let key = (to, text.to_string());
        if self
            .map
            .insert(key.clone(), translated.to_string())
            .is_some()
        {
            if let Some(at) = self.order.iter().position(|k| *k == key) {
                self.order.remove(at);
            }
        }
        self.order.push_back(key);
        while self.order.len() > CACHE_MAX {
            if let Some(old) = self.order.pop_front() {
                self.map.remove(&old);
            }
        }
    }
}

static CACHE: LazyLock<Mutex<Cache>> = LazyLock::new(|| Mutex::new(Cache::default()));

fn cached(to: &'static str, text: &str) -> Option<String> {
    CACHE.lock().ok()?.get(to, text)
}

fn remember(to: &'static str, text: &str, translated: &str) {
    if let Ok(mut cache) = CACHE.lock() {
        cache.put(to, text, translated);
    }
}

enum Slot {
    Hit(String),
    Miss(
        String,
        tauri::async_runtime::JoinHandle<Result<String, Fail>>,
    ),
}

/// Every text, in order, translated to `to`; only what is not cached is asked
/// of Google, all of it at once.
async fn translate_all(texts: Vec<String>, to: &'static str) -> Result<Vec<String>, String> {
    let client = client()?.clone();
    let slots: Vec<Slot> = texts
        .into_iter()
        .map(|text| match cached(to, &text) {
            Some(done) => Slot::Hit(done),
            None => {
                let client = client.clone();
                let asked = text.clone();
                Slot::Miss(
                    text,
                    tauri::async_runtime::spawn(
                        async move { translate_one(&client, &asked, to).await },
                    ),
                )
            }
        })
        .collect();
    let mut out = Vec::with_capacity(slots.len());
    for slot in slots {
        match slot {
            Slot::Hit(done) => out.push(done),
            Slot::Miss(text, task) => match task.await {
                Ok(Ok(done)) => {
                    remember(to, &text, &done);
                    out.push(done);
                }
                Ok(Err(fail)) => return Err(fail.message()),
                Err(_) => return Err(ERR_NET.to_string()),
            },
        }
    }
    Ok(out)
}

/// Translates chat text for the Messenger page. The target language and the
/// on/off switch are the user's choices in Settings, not the page's.
#[tauri::command]
pub async fn translate_text(
    app: AppHandle,
    webview: Webview,
    texts: Vec<String>,
) -> Result<Vec<String>, String> {
    let current = webview.url().map_err(|_| "origin unavailable")?;
    if !crate::notifications::trusted(&current, webview.label())
        || !crate::panel::hosts_pages(webview.window().label())
    {
        return Err("origin not permitted".into());
    }
    let prefs = crate::prefs::current(&app);
    if !prefs.translate || prefs.redact_mode {
        return Err("translation is off".into());
    }
    check(&texts)?;
    translate_all(texts, prefs.translate_to.code())
        .await
        .inspect_err(|_| {
            crate::telemetry::record(
                crate::telemetry::Event::failure("action.failed").feature("translate"),
            );
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_answer_is_the_sentences_joined() {
        let data: Value = serde_json::from_str(
            r#"[[["Xin chào. ","Hello. ",null],["Bạn khỏe không?","How are you?",null]],null,"en"]"#,
        )
        .unwrap();
        assert_eq!(
            parse_json(&data).as_deref(),
            Some("Xin chào. Bạn khỏe không?")
        );
        assert_eq!(parse_json(&serde_json::json!({"a": 1})), None);
        assert_eq!(parse_json(&serde_json::json!([[]])), None);
    }

    #[test]
    fn page_answer_is_read_from_the_result_element_and_unescaped_once() {
        let html =
            r#"<div class="result-container">Tom &amp; Jerry &lt;3 &#39;hi&#x21;&amp;lt;</div>"#;
        assert_eq!(
            extract_html(html).as_deref(),
            Some("Tom & Jerry <3 'hi!&lt;")
        );
        assert_eq!(
            extract_html("<div class=\"t0\">  fallback </div>").as_deref(),
            Some("fallback")
        );
        assert_eq!(extract_html("<div>none</div>"), None);
        assert_eq!(unescape("AT&T &bogus; &#xZZ; &"), "AT&T &bogus; &#xZZ; &");
    }

    #[test]
    fn text_from_the_page_is_bounded() {
        let ok = vec!["hello\nworld".to_string()];
        assert!(check(&ok).is_ok());
        assert!(check(&[]).is_err());
        assert!(check(&["".to_string()]).is_err());
        assert!(check(&["a\u{0}b".to_string()]).is_err());
        assert!(check(&vec!["a".to_string(); MAX_SEGMENTS + 1]).is_err());
        assert!(check(&["a".repeat(MAX_CHARS + 1)]).is_err());
    }

    #[test]
    fn cache_is_per_language_and_drops_the_least_recently_used() {
        let mut cache = Cache::default();
        cache.put("vi", "hello", "xin chào");
        assert_eq!(cache.get("vi", "hello").as_deref(), Some("xin chào"));
        assert_eq!(
            cache.get("fr", "hello"),
            None,
            "another language is another entry"
        );
        for n in 0..CACHE_MAX {
            cache.put("vi", &format!("t{n}"), "x");
            if n == 0 {
                assert!(cache.get("vi", "hello").is_some(), "use keeps an entry");
            }
        }
        assert_eq!(cache.map.len(), CACHE_MAX);
        assert!(cache.get("vi", "hello").is_some());
        assert_eq!(cache.get("vi", "t0"), None, "the oldest unused one went");
        cache.put("vi", "hello", "chào");
        assert_eq!(cache.get("vi", "hello").as_deref(), Some("chào"));
        assert_eq!(cache.order.len(), cache.map.len());
    }

    #[test]
    fn languages_are_a_closed_list() {
        assert_eq!(Lang::parse("zh-CN").map(Lang::code), Some("zh-CN"));
        assert_eq!(Lang::parse("xx"), None);
        let lang: Lang = serde_json::from_str("\"nope\"").unwrap();
        assert_eq!(lang, Lang::default());
        assert_eq!(
            serde_json::to_string(&Lang::parse("vi").unwrap()).unwrap(),
            "\"vi\""
        );
    }
}
