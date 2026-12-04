use crate::config::{load_title_cache, update_title_cache_entries};
use crate::models::{AppConfig, BookEntry, LogLevel, WorkerEvent};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};
use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::Notify;

pub fn build_http_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(60))
        .connect_timeout(Duration::from_secs(15))
        .build()
        .map_err(|e| format!("HTTP 클라이언트 생성 실패: {e}"))
}

pub async fn verify_api_key(client: &reqwest::Client, api_key: &str) -> Result<(), String> {
    let url = format!(
        "https://generativelanguage.googleapis.com/v1beta/models?key={}&pageSize=1",
        urlencoding::encode(api_key)
    );
    let resp = client
        .get(&url)
        .timeout(Duration::from_secs(25))
        .send()
        .await
        .map_err(|e| format!("네트워크 오류: {e}"))?;

    if resp.status().is_success() {
        let body: Value = resp
            .json()
            .await
            .map_err(|e| format!("응답 파싱 오류: {e}"))?;
        let has_model = body
            .get("models")
            .and_then(|m| m.as_array())
            .map(|a| !a.is_empty())
            .unwrap_or(false);
        if has_model {
            Ok(())
        } else {
            Err("사용 가능한 모델 목록이 비어 있습니다.".to_string())
        }
    } else {
        let status = resp.status();
        let err_text = resp.text().await.unwrap_or_default();
        Err(format!("HTTP {status}: {err_text}"))
    }
}

fn safety_settings_block_none() -> Value {
    json!([
        { "category": "HARM_CATEGORY_HATE_SPEECH", "threshold": "BLOCK_NONE" },
        { "category": "HARM_CATEGORY_HARASSMENT", "threshold": "BLOCK_NONE" },
        { "category": "HARM_CATEGORY_SEXUALLY_EXPLICIT", "threshold": "BLOCK_NONE" },
        { "category": "HARM_CATEGORY_DANGEROUS_CONTENT", "threshold": "BLOCK_NONE" },
        { "category": "HARM_CATEGORY_CIVIC_INTEGRITY", "threshold": "BLOCK_NONE" }
    ])
}

fn build_batch_prompt(items: &[(String, String)]) -> String {
    let input_map: serde_json::Map<String, Value> = items
        .iter()
        .map(|(asin, title)| (asin.clone(), Value::String(title.clone())))
        .collect();
    let input_json = serde_json::to_string_pretty(&Value::Object(input_map))
        .unwrap_or_else(|_| "{}".to_string());

    format!(
        r#"[System Role]
You are a strict book-title translation machine. Do NOT converse or explain.

[Task Rules]
1. Given a JSON object mapping ASIN -> Japanese/English original book title, produce a JSON object mapping the exact same ASIN keys to Korean titles.
2. If an official Korean release title exists for the Japanese novel/comic, use the official Korean title. Otherwise, translate it naturally into Korean.
3. Keep volume numbers (e.g. "8" -> "8권" or preserve numbering naturally) and omit redundant publisher/imprint noise only if natural, or translate cleanly.
4. Return ONLY a valid JSON object with the exact ASIN keys and non-empty Korean title string values.

[Examples]
Input:
{{
  "B01EXAMPLE1": "やがて君になる 8",
  "B01EXAMPLE2": "安達としまむら",
  "B01EXAMPLE3": "ささやくように恋を唄う"
}}
Output:
{{
  "B01EXAMPLE1": "이윽고 네가 된다 8권",
  "B01EXAMPLE2": "아다치와 시마무라",
  "B01EXAMPLE3": "속삭이듯 사랑을 노래하다"
}}

[Input]
{input_json}"#
    )
}

pub fn parse_batch_json_response(raw_text: &str, expected_asins: &[String]) -> Result<HashMap<String, String>, String> {
    let trimmed = raw_text.trim();
    if trimmed.is_empty() {
        return Err("빈 응답입니다.".to_string());
    }

    // 1. Try direct JSON parse
    let parsed_val: Option<Value> = serde_json::from_str::<Value>(trimmed)
        .ok()
        .or_else(|| {
            // 2. Strip markdown code fences ```json ... ```
            let stripped = trimmed
                .trim_start_matches("```json")
                .trim_start_matches("```JSON")
                .trim_start_matches("```")
                .trim_end_matches("```")
                .trim();
            serde_json::from_str::<Value>(stripped).ok()
        })
        .or_else(|| {
            // 3. Extract outermost {...}
            let start = trimmed.find('{')?;
            let end = trimmed.rfind('}')?;
            if start < end {
                serde_json::from_str::<Value>(&trimmed[start..=end]).ok()
            } else {
                None
            }
        });

    let Some(Value::Object(obj)) = parsed_val else {
        return Err("JSON 객체 응답을 파싱할 수 없습니다.".to_string());
    };

    let expected_set: HashSet<&str> = expected_asins.iter().map(|s| s.as_str()).collect();
    let mut out = HashMap::new();
    for (k, v) in obj {
        if !expected_set.contains(k.as_str()) {
            continue;
        }
        if let Some(s) = v.as_str() {
            let clean = s.trim().trim_start_matches("@@@").trim();
            if !clean.is_empty() {
                out.insert(k, clean.to_string());
            }
        }
    }

    if out.is_empty() {
        Err("유효한 번역 결과가 포함되지 않았습니다.".to_string())
    } else {
        Ok(out)
    }
}

#[derive(Debug)]
enum CallErr {
    RateLimited(String),
    Transient(String),
    Fatal(String),
}

async fn call_gemini_json(
    client: &reqwest::Client,
    api_key: &str,
    model: &str,
    prompt: &str,
) -> Result<String, CallErr> {
    let url = format!(
        "https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent?key={}",
        urlencoding::encode(api_key)
    );

    let body = json!({
        "contents": [
            {
                "role": "user",
                "parts": [{ "text": prompt }]
            }
        ],
        "generationConfig": {
            "temperature": 0.0,
            "responseMimeType": "application/json"
        },
        "safetySettings": safety_settings_block_none()
    });

    let resp = client
        .post(&url)
        .json(&body)
        .send()
        .await
        .map_err(|e| CallErr::Transient(format!("네트워크 오류: {e}")))?;

    let status = resp.status();
    let resp_text = resp
        .text()
        .await
        .map_err(|e| CallErr::Transient(format!("응답 읽기 실패: {e}")))?;

    if !status.is_success() {
        let code = status.as_u16();
        let lower = resp_text.to_ascii_lowercase();
        if code == 429 || lower.contains("resource_exhausted") || lower.contains("quota") {
            return Err(CallErr::RateLimited(format!("HTTP {code}: {resp_text}")));
        }
        if code == 400 || code == 401 || code == 403 {
            return Err(CallErr::Fatal(format!("HTTP {code}: {resp_text}")));
        }
        return Err(CallErr::Transient(format!("HTTP {code}: {resp_text}")));
    }

    let val: Value = serde_json::from_str(&resp_text)
        .map_err(|e| CallErr::Transient(format!("응답 JSON 파싱 실패: {e}")))?;

    let text = val
        .get("candidates")
        .and_then(|c| c.as_array())
        .and_then(|arr| arr.first())
        .and_then(|cand| cand.get("content"))
        .and_then(|cnt| cnt.get("parts"))
        .and_then(|parts| parts.as_array())
        .and_then(|parts| {
            let joined: String = parts
                .iter()
                .filter_map(|p| p.get("text").and_then(|t| t.as_str()))
                .collect::<Vec<_>>()
                .join("");
            if joined.is_empty() { None } else { Some(joined) }
        });

    text.ok_or_else(|| CallErr::Transient("API 응답에 텍스트가 비어 있습니다.".to_string()))
}

pub async fn translate_titles_batch(
    client: &reqwest::Client,
    api_keys: &[String],
    models: &[String],
    items: &[(String, String)],
    tx: &UnboundedSender<WorkerEvent>,
    cancel: &AtomicBool,
    exhausted_slots: &mut HashSet<(String, String)>,
    key_cursor: &mut usize,
) -> Result<HashMap<String, String>, String> {
    if api_keys.is_empty() {
        return Err("등록된 Gemini API 키가 없습니다.".to_string());
    }
    if models.is_empty() {
        return Err("사용 가능한 모델이 없습니다.".to_string());
    }
    if items.is_empty() {
        return Ok(HashMap::new());
    }

    let prompt = build_batch_prompt(items);
    let expected_asins: Vec<String> = items.iter().map(|(a, _)| a.clone()).collect();

    let mut last_err = "모든 API 키 및 모델 시도 실패".to_string();

    for model in models {
        for offset in 0..api_keys.len() {
            if cancel.load(Ordering::Relaxed) {
                return Err("작업이 취소되었습니다.".to_string());
            }
            let idx = (*key_cursor + offset) % api_keys.len();
            let key = &api_keys[idx];
            if exhausted_slots.contains(&(key.clone(), model.clone())) {
                continue;
            }

            let _ = tx.send(WorkerEvent::Log(
                LogLevel::Info,
                format!(
                    "배치 제목 번역 요청 중 ({}권 · 모델: {} · 키 #{})...",
                    items.len(),
                    model,
                    idx + 1
                ),
            ));

            match call_gemini_json(client, key, model, &prompt).await {
                Ok(raw_text) => {
                    *key_cursor = (idx + 1) % api_keys.len();
                    match parse_batch_json_response(&raw_text, &expected_asins) {
                        Ok(map) => return Ok(map),
                        Err(e) => {
                            last_err = format!("응답 파싱 오류 ({model}): {e}");
                            let _ = tx.send(WorkerEvent::Log(LogLevel::Warning, last_err.clone()));
                        }
                    }
                }
                Err(CallErr::RateLimited(e)) => {
                    exhausted_slots.insert((key.clone(), model.clone()));
                    last_err = format!("[한도 초과] 키 #{} / {model} 할당량 소진. 다음 키/모델로 전환...", idx + 1);
                    let _ = tx.send(WorkerEvent::Log(LogLevel::Warning, format!("{last_err} ({e})")));
                }
                Err(CallErr::Fatal(e)) => {
                    exhausted_slots.insert((key.clone(), model.clone()));
                    last_err = format!("[API 키/요청 오류] 키 #{} / {model}: {e}", idx + 1);
                    let _ = tx.send(WorkerEvent::Log(LogLevel::Error, last_err.clone()));
                }
                Err(CallErr::Transient(e)) => {
                    last_err = format!("[일시 오류] {model}: {e}");
                    let _ = tx.send(WorkerEvent::Log(LogLevel::Warning, last_err.clone()));
                }
            }
        }
    }

    Err(last_err)
}

pub async fn run_auto_translator(
    shared_config: Arc<RwLock<AppConfig>>,
    books_snapshot: Vec<BookEntry>,
    tx: UnboundedSender<WorkerEvent>,
    cancel: Arc<AtomicBool>,
    notify: Arc<Notify>,
    scraper_done: Arc<AtomicBool>,
) {
    let client = match build_http_client() {
        Ok(c) => c,
        Err(e) => {
            let _ = tx.send(WorkerEvent::Log(LogLevel::Error, e));
            let _ = tx.send(WorkerEvent::AutoTranslatorIdle);
            return;
        }
    };

    let mut failed_counts: HashMap<String, usize> = HashMap::new();
    let mut exhausted_slots: HashSet<(String, String)> = HashSet::new();
    let mut key_cursor = 0usize;
    let mut last_call_at: Option<Instant> = None;

    let _ = tx.send(WorkerEvent::Log(
        LogLevel::Info,
        "배치 자동 번역 서비스 대기 중...".to_string(),
    ));

    loop {
        if cancel.load(Ordering::Relaxed) {
            break;
        }

        let cfg = shared_config
            .read()
            .map(|g| g.clone())
            .unwrap_or_default();

        if !cfg.auto_translate || cfg.api_keys.is_empty() {
            tokio::select! {
                _ = notify.notified() => {}
                _ = tokio::time::sleep(Duration::from_secs(2)) => {}
            }
            continue;
        }

        // Gather pending books from latest cache
        let cache = load_title_cache();
        let mut pending: Vec<(String, String)> = Vec::new();
        for book in &books_snapshot {
            if failed_counts.get(&book.asin).copied().unwrap_or(0) >= 3 {
                continue;
            }
            if let Some(entry) = cache.get(&book.asin) {
                let orig = entry.original.as_deref().unwrap_or("").trim();
                let trans = entry.translated.as_deref().unwrap_or("").trim();
                if !orig.is_empty() && (!entry.is_translated || trans.is_empty()) {
                    pending.push((book.asin.clone(), orig.to_string()));
                }
            }
        }

        if pending.is_empty() {
            if scraper_done.load(Ordering::Relaxed) {
                let _ = tx.send(WorkerEvent::AutoTranslatorIdle);
                break;
            }
            tokio::select! {
                _ = notify.notified() => {}
                _ = tokio::time::sleep(Duration::from_secs(2)) => {}
            }
            continue;
        }

        // Short debounce while Amazon scraper is still running so titles group into bigger batches
        if !scraper_done.load(Ordering::Relaxed) && pending.len() < cfg.batch_size {
            tokio::time::sleep(Duration::from_millis(1600)).await;
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            // Re-collect after debounce
            let refreshed_cache = load_title_cache();
            pending.clear();
            for book in &books_snapshot {
                if failed_counts.get(&book.asin).copied().unwrap_or(0) >= 3 {
                    continue;
                }
                if let Some(entry) = refreshed_cache.get(&book.asin) {
                    let orig = entry.original.as_deref().unwrap_or("").trim();
                    let trans = entry.translated.as_deref().unwrap_or("").trim();
                    if !orig.is_empty() && (!entry.is_translated || trans.is_empty()) {
                        pending.push((book.asin.clone(), orig.to_string()));
                    }
                }
            }
            if pending.is_empty() {
                continue;
            }
        }

        // Respect mild API call spacing (3.5s)
        if let Some(prev) = last_call_at {
            let elapsed = prev.elapsed();
            if elapsed < Duration::from_millis(3500) {
                let wait = Duration::from_millis(3500) - elapsed;
                tokio::time::sleep(wait).await;
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
            }
        }

        let chunk: Vec<(String, String)> = pending
            .into_iter()
            .take(cfg.batch_size.clamp(5, 40))
            .collect();
        last_call_at = Some(Instant::now());

        let models = cfg.active_models();
        let active_model_count = models.len().max(1);

        match translate_titles_batch(
            &client,
            &cfg.api_keys,
            &models,
            &chunk,
            &tx,
            &cancel,
            &mut exhausted_slots,
            &mut key_cursor,
        )
        .await
        {
            Ok(translated_map) => {
                let mut ok_count = 0usize;
                let _ = update_title_cache_entries(|c| {
                    for (asin, _) in &chunk {
                        if let Some(ko_title) = translated_map.get(asin) {
                            let entry = c.entry(asin.clone()).or_default();
                            entry.translated = Some(ko_title.clone());
                            entry.is_translated = true;
                        }
                    }
                });

                for (asin, orig) in &chunk {
                    if let Some(ko_title) = translated_map.get(asin) {
                        ok_count += 1;
                        failed_counts.remove(asin);
                        let _ = tx.send(WorkerEvent::BookTitleUpdated {
                            asin: asin.clone(),
                            original_title: Some(orig.clone()),
                            translated_title: Some(ko_title.clone()),
                            is_translated: true,
                        });
                    } else {
                        let cnt = failed_counts.entry(asin.clone()).or_insert(0);
                        *cnt += 1;
                    }
                }

                let _ = tx.send(WorkerEvent::Log(
                    LogLevel::Success,
                    format!("[배치 번역 완료] {}/{}권 반영됨", ok_count, chunk.len()),
                ));
            }
            Err(e) => {
                let _ = tx.send(WorkerEvent::Log(
                    LogLevel::Warning,
                    format!("[배치 번역 실패] {e} (10초 대기 후 재시도)"),
                ));
                for (asin, _) in &chunk {
                    let cnt = failed_counts.entry(asin.clone()).or_insert(0);
                    *cnt += 1;
                }
                // If every (key, model) slot was exhausted, reset after cooldown
                if exhausted_slots.len() >= cfg.api_keys.len() * active_model_count {
                    exhausted_slots.clear();
                }
                tokio::time::sleep(Duration::from_secs(10)).await;
            }
        }
    }
}

pub async fn retranslate_single_title(
    config: AppConfig,
    asin: String,
    query_title: String,
    tx: UnboundedSender<WorkerEvent>,
) {
    let _ = tx.send(WorkerEvent::Log(
        LogLevel::Info,
        format!("재번역 요청: {query_title}"),
    ));

    let client = match build_http_client() {
        Ok(c) => c,
        Err(e) => {
            let _ = tx.send(WorkerEvent::RetranslateFinished {
                asin,
                result: Err(e),
            });
            return;
        }
    };

    let cancel = AtomicBool::new(false);
    let mut exhausted = HashSet::new();
    let mut cursor = 0usize;
    let items = vec![(asin.clone(), query_title)];

    let models = config.active_models();

    match translate_titles_batch(
        &client,
        &config.api_keys,
        &models,
        &items,
        &tx,
        &cancel,
        &mut exhausted,
        &mut cursor,
    )
    .await
    {
        Ok(map) => {
            if let Some(new_title) = map.get(&asin).cloned() {
                let _ = update_title_cache_entries(|c| {
                    let e = c.entry(asin.clone()).or_default();
                    e.translated = Some(new_title.clone());
                    e.is_translated = true;
                });
                let _ = tx.send(WorkerEvent::Log(
                    LogLevel::Success,
                    format!("재번역 완료: {new_title}"),
                ));
                let _ = tx.send(WorkerEvent::RetranslateFinished {
                    asin,
                    result: Ok(new_title),
                });
            } else {
                let _ = tx.send(WorkerEvent::RetranslateFinished {
                    asin,
                    result: Err("번역 결과가 비어 있습니다.".to_string()),
                });
            }
        }
        Err(e) => {
            let _ = tx.send(WorkerEvent::RetranslateFinished {
                asin,
                result: Err(e),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_batch_json_clean_and_fenced() {
        let expected = vec!["B001".to_string(), "B002".to_string()];
        let fenced = "```json\n{\n  \"B001\": \"테스트 1권\",\n  \"B002\": \"@@@테스트 2권\",\n  \"UNKNOWN\": \"ignored\"\n}\n```";
        let res = parse_batch_json_response(fenced, &expected).unwrap();
        assert_eq!(res.get("B001").map(String::as_str), Some("테스트 1권"));
        assert_eq!(res.get("B002").map(String::as_str), Some("테스트 2권"));
        assert!(!res.contains_key("UNKNOWN"));
    }

    #[test]
    fn test_parse_batch_json_partial_and_prose_wrapped() {
        let expected = vec!["A1".to_string(), "A2".to_string()];
        let wrapped = "Here is the result:\n{\"A1\": \"제목 하나\", \"A2\": \"   \"}\nDone.";
        let res = parse_batch_json_response(wrapped, &expected).unwrap();
        assert_eq!(res.len(), 1);
        assert_eq!(res.get("A1").map(String::as_str), Some("제목 하나"));
    }
}
