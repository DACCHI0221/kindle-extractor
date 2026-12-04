use crate::config::{load_title_cache, update_title_cache_entries};
use crate::models::{BookEntry, LogLevel, WorkerEvent};
use rand::seq::SliceRandom;
use rand::Rng;
use regex::Regex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;
use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::Notify;

static RE_PRODUCT_TITLE: OnceLock<Regex> = OnceLock::new();
static RE_EXTRA_LARGE: OnceLock<Regex> = OnceLock::new();
static RE_STRIP_TAGS: OnceLock<Regex> = OnceLock::new();

fn re_product_title() -> &'static Regex {
    RE_PRODUCT_TITLE.get_or_init(|| {
        Regex::new(r#"(?is)<span[^>]*\bid\s*=\s*["']productTitle["'][^>]*>(.*?)</span>"#).unwrap()
    })
}

fn re_extra_large() -> &'static Regex {
    RE_EXTRA_LARGE.get_or_init(|| {
        Regex::new(r#"(?is)<span[^>]*\bclass\s*=\s*["'][^"']*a-size-extra-large[^"']*["'][^>]*>(.*?)</span>"#).unwrap()
    })
}

fn re_strip_tags() -> &'static Regex {
    RE_STRIP_TAGS.get_or_init(|| Regex::new(r"(?is)<[^>]+>").unwrap())
}

const USER_AGENTS: &[&str] = &[
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36",
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/125.0.0.0 Safari/537.36",
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36 Edg/126.0.0.0",
    "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/125.0.0.0 Safari/537.36",
    "Mozilla/5.0 (Macintosh; Intel Mac OS X 14_5) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.5 Safari/605.1.15",
];

pub fn decode_html_entities(input: &str) -> String {
    let mut s = input
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&nbsp;", " ");

    // Decode numeric decimal entities &#1234; and hex entities &#x1F600;
    let re_dec = Regex::new(r"&#(\d+);").unwrap();
    s = re_dec
        .replace_all(&s, |caps: &regex::Captures| {
            caps.get(1)
                .and_then(|m| m.as_str().parse::<u32>().ok())
                .and_then(char::from_u32)
                .map(|c| c.to_string())
                .unwrap_or_else(|| caps[0].to_string())
        })
        .to_string();

    let re_hex = Regex::new(r"(?i)&#x([0-9a-f]+);").unwrap();
    s = re_hex
        .replace_all(&s, |caps: &regex::Captures| {
            caps.get(1)
                .and_then(|m| u32::from_str_radix(m.as_str(), 16).ok())
                .and_then(char::from_u32)
                .map(|c| c.to_string())
                .unwrap_or_else(|| caps[0].to_string())
        })
        .to_string();

    s
}

pub fn parse_amazon_title_html(html: &str) -> Option<String> {
    let raw = re_product_title()
        .captures(html)
        .or_else(|| re_extra_large().captures(html))
        .and_then(|c| c.get(1))
        .map(|m| m.as_str())?;

    let no_tags = re_strip_tags().replace_all(raw, " ");
    let decoded = decode_html_entities(&no_tags);
    let collapsed = decoded.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed = collapsed.trim().to_string();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed)
    }
}

async fn interruptible_sleep(dur: Duration, cancel: &AtomicBool) -> bool {
    let step = Duration::from_millis(100);
    let mut elapsed = Duration::ZERO;
    while elapsed < dur {
        if cancel.load(Ordering::Relaxed) {
            return false;
        }
        let chunk = (dur - elapsed).min(step);
        tokio::time::sleep(chunk).await;
        elapsed += chunk;
    }
    !cancel.load(Ordering::Relaxed)
}

pub async fn run_amazon_title_scraper(
    books: Vec<BookEntry>,
    tx: UnboundedSender<WorkerEvent>,
    cancel: Arc<AtomicBool>,
    translate_notify: Arc<Notify>,
) {
    let targets: Vec<BookEntry> = books
        .into_iter()
        .filter(|b| b.original_title.as_deref().unwrap_or("").trim().is_empty())
        .collect();

    if targets.is_empty() {
        let _ = tx.send(WorkerEvent::AmazonScrapeFinished);
        return;
    }

    let _ = tx.send(WorkerEvent::Log(
        LogLevel::Info,
        format!("원제 탐색 시작 (대상: {}권)...", targets.len()),
    ));

    let client = match reqwest::Client::builder()
        .timeout(Duration::from_secs(12))
        .connect_timeout(Duration::from_secs(8))
        .build()
    {
        Ok(c) => c,
        Err(e) => {
            let _ = tx.send(WorkerEvent::Log(
                LogLevel::Error,
                format!("HTTP 클라이언트 생성 실패: {e}"),
            ));
            let _ = tx.send(WorkerEvent::AmazonScrapeFinished);
            return;
        }
    };

    let cache = load_title_cache();

    for book in targets {
        if cancel.load(Ordering::Relaxed) {
            break;
        }

        let asin = book.asin.clone();
        if let Some(entry) = cache.get(&asin) {
            if let Some(orig) = &entry.original {
                if !orig.trim().is_empty() {
                    let _ = tx.send(WorkerEvent::BookTitleUpdated {
                        asin: asin.clone(),
                        original_title: Some(orig.clone()),
                        translated_title: entry.translated.clone(),
                        is_translated: entry.is_translated,
                    });
                    translate_notify.notify_one();
                    continue;
                }
            }
        }

        let jitter_ms = rand::thread_rng().gen_range(1000..=2600);
        if !interruptible_sleep(Duration::from_millis(jitter_ms), &cancel).await {
            break;
        }

        let ua = USER_AGENTS
            .choose(&mut rand::thread_rng())
            .copied()
            .unwrap_or(USER_AGENTS[0]);
        let url = format!("https://www.amazon.co.jp/dp/{asin}");

        match client
            .get(&url)
            .header("User-Agent", ua)
            .header("Accept-Language", "ja-JP,ja;q=0.9,en-US;q=0.8,en;q=0.7")
            .send()
            .await
        {
            Ok(resp) => {
                if resp.status().as_u16() == 503 {
                    let _ = tx.send(WorkerEvent::Log(
                        LogLevel::Warning,
                        format!("[주의] Amazon 접속 일시 차단됨 (503, {asin}). 잠시 대기합니다..."),
                    ));
                    if !interruptible_sleep(Duration::from_secs(5), &cancel).await {
                        break;
                    }
                    continue;
                }
                if resp.status().is_success() {
                    if let Ok(body) = resp.text().await {
                        if let Some(title) = parse_amazon_title_html(&body) {
                            let _ = update_title_cache_entries(|c| {
                                let e = c.entry(asin.clone()).or_default();
                                e.original = Some(title.clone());
                            });
                            let latest_cache = load_title_cache();
                            let trans = latest_cache.get(&asin).and_then(|e| e.translated.clone());
                            let is_trans = latest_cache
                                .get(&asin)
                                .map(|e| e.is_translated)
                                .unwrap_or(false);
                            let _ = tx.send(WorkerEvent::BookTitleUpdated {
                                asin: asin.clone(),
                                original_title: Some(title.clone()),
                                translated_title: trans,
                                is_translated: is_trans,
                            });
                            let _ = tx.send(WorkerEvent::Log(
                                LogLevel::Info,
                                format!("[원제 발견] {title} ({asin})"),
                            ));
                            translate_notify.notify_one();
                        }
                    }
                }
            }
            Err(_) => {
                // Skip silently on transient request errors
            }
        }

        if !interruptible_sleep(Duration::from_millis(1400), &cancel).await {
            break;
        }
    }

    let _ = tx.send(WorkerEvent::Log(
        LogLevel::Info,
        "원제 탐색 단계 완료.".to_string(),
    ));
    let _ = tx.send(WorkerEvent::AmazonScrapeFinished);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_amazon_title_html() {
        let html = r#"
        <html><body>
        <h1 id="title"><span id="productTitle" class="a-size-extra-large">
            やがて君になる&#12288;8 &amp; 特典版
        </span></h1>
        </body></html>
        "#;
        assert_eq!(
            parse_amazon_title_html(html).as_deref(),
            Some("やがて君になる 8 & 特典版")
        );
    }

    #[test]
    fn test_parse_amazon_title_fallback_span() {
        let html = r#"<span class="a-size-extra-large">安達としまむら&#xFF11;</span>"#;
        assert_eq!(
            parse_amazon_title_html(html).as_deref(),
            Some("安達としまむら１")
        );
    }
}
