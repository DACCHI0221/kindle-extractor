use crate::models::{default_model_items, AppConfig, TitleCache};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

const CONFIG_FILE_NAME: &str = "kindle_extractor_config.json";
const CACHE_FILE_NAME: &str = "book_titles_cache.json";

static CACHE_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

fn cache_mutex() -> &'static Mutex<()> {
    CACHE_LOCK.get_or_init(|| Mutex::new(()))
}

/// Resolves the portable root directory:
/// - If executable lives inside `<root>/app/kindle-extractor.exe`, returns `<root>`.
/// - If running via `cargo run` from `target/...`, uses CWD (or `<cwd>/dist` if appropriate? No, CWD).
pub fn resolve_portable_root() -> PathBuf {
    if let Ok(exe_path) = std::env::current_exe() {
        if let Some(exe_dir) = exe_path.parent() {
            let dir_name = exe_dir
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if dir_name == "app" {
                if let Some(root) = exe_dir.parent() {
                    return root.to_path_buf();
                }
            }
            let exe_str = exe_dir.to_string_lossy().to_ascii_lowercase();
            if exe_str.contains("target\\debug")
                || exe_str.contains("target/debug")
                || exe_str.contains("target\\release")
                || exe_str.contains("target/release")
            {
                if let Ok(cwd) = std::env::current_dir() {
                    return cwd;
                }
            }
            return exe_dir.to_path_buf();
        }
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

pub fn resolve_app_exe_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(resolve_portable_root)
}

pub fn config_file_path() -> PathBuf {
    resolve_portable_root().join(CONFIG_FILE_NAME)
}

pub fn title_cache_file_path() -> PathBuf {
    resolve_portable_root().join(CACHE_FILE_NAME)
}

pub fn target_folder_dir() -> PathBuf {
    resolve_portable_root().join("target_folder")
}

pub fn images_folder_dir() -> PathBuf {
    resolve_portable_root().join("images")
}

pub fn logs_dir() -> PathBuf {
    resolve_portable_root().join("logs")
}

/// Uses `<root>/dedrm_exe` as the primary DeDRM engine folder,
/// falling back to `<root>/dedrm exe` if only that folder already exists.
pub fn dedrm_dir() -> PathBuf {
    let root = resolve_portable_root();
    let primary = root.join("dedrm_exe");
    let legacy = root.join("dedrm exe");
    if primary.is_dir() {
        primary
    } else if legacy.is_dir() {
        legacy
    } else {
        primary
    }
}

pub fn ensure_runtime_dirs() {
    for dir in [
        target_folder_dir(),
        images_folder_dir(),
        logs_dir(),
        dedrm_dir(),
    ] {
        let _ = fs::create_dir_all(dir);
    }
}

pub fn sanitize_config(mut cfg: AppConfig) -> AppConfig {
    cfg.api_keys = cfg
        .api_keys
        .into_iter()
        .map(|k| k.trim().to_string())
        .filter(|k| !k.is_empty())
        .collect();
    // Deduplicate preserving order
    let mut seen_keys = std::collections::HashSet::new();
    cfg.api_keys.retain(|k| seen_keys.insert(k.clone()));
    cfg.verified_keys.retain(|k, _| cfg.api_keys.contains(k));

    for m in &mut cfg.model_items {
        m.id = m.id.trim().to_string();
        if m.label.trim().is_empty() {
            m.label = m.id.clone();
        }
    }
    cfg.model_items.retain(|m| !m.id.is_empty());
    let mut seen_models = std::collections::HashSet::new();
    cfg.model_items.retain(|m| seen_models.insert(m.id.clone()));
    if cfg.model_items.is_empty() {
        cfg.model_items = default_model_items();
    }

    cfg.batch_size = cfg.batch_size.clamp(5, 40);
    cfg.calibre.font_size_pct = cfg.calibre.font_size_pct.clamp(10, 500);
    cfg.calibre.line_spacing_pct = cfg.calibre.line_spacing_pct.clamp(10, 500);
    cfg.calibre.paragraph_spacing_pct = cfg.calibre.paragraph_spacing_pct.clamp(0, 500);

    let valid_formats = [
        "변환X", "epub", "pdf", "docx", "kepub", "txt", "azw3", "mobi",
    ];
    if !valid_formats.contains(&cfg.calibre.format.as_str()) {
        cfg.calibre.format = "변환X".to_string();
    }
    cfg
}

pub fn load_config() -> AppConfig {
    load_config_from(&config_file_path())
}

pub fn load_config_from(path: &Path) -> AppConfig {
    if let Ok(content) = fs::read_to_string(path) {
        if let Ok(cfg) = serde_json::from_str::<AppConfig>(&content) {
            return sanitize_config(cfg);
        }
    }
    AppConfig::default()
}

pub fn save_config(cfg: &AppConfig) -> Result<(), String> {
    save_config_to(&config_file_path(), cfg)
}

pub fn save_config_to(path: &Path, cfg: &AppConfig) -> Result<(), String> {
    atomic_write_json(path, cfg)
}

pub fn load_title_cache() -> TitleCache {
    load_title_cache_from(&title_cache_file_path())
}

pub fn load_title_cache_from(path: &Path) -> TitleCache {
    let _guard = cache_mutex().lock().unwrap_or_else(|e| e.into_inner());
    if let Ok(content) = fs::read_to_string(path) {
        if let Ok(cache) = serde_json::from_str::<TitleCache>(&content) {
            return cache;
        }
    }
    TitleCache::new()
}

pub fn update_title_cache_entries<F>(updater: F) -> Result<(), String>
where
    F: FnOnce(&mut TitleCache),
{
    update_title_cache_entries_at(&title_cache_file_path(), updater)
}

pub fn update_title_cache_entries_at<F>(path: &Path, updater: F) -> Result<(), String>
where
    F: FnOnce(&mut TitleCache),
{
    let _guard = cache_mutex().lock().unwrap_or_else(|e| e.into_inner());
    let mut cache: TitleCache = fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    updater(&mut cache);
    atomic_write_json(path, &cache)
}

fn atomic_write_json<T: serde::Serialize>(path: &Path, value: &T) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| format!("디렉터리 생성 실패: {e}"))?;
        }
    }
    let json = serde_json::to_string_pretty(value)
        .map_err(|e| format!("JSON 직렬화 실패: {e}"))?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, json.as_bytes()).map_err(|e| format!("임시 파일 쓰기 실패: {e}"))?;
    for attempt in 0..3 {
        if fs::rename(&tmp, path).is_ok() {
            return Ok(());
        }
        if attempt < 2 {
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
    }
    let res = fs::write(path, json.as_bytes());
    let _ = fs::remove_file(&tmp);
    res.map_err(|e| format!("파일 저장 실패: {e}"))
}

pub fn mask_username_for_log(msg: &str) -> String {
    if let Ok(username) = std::env::var("USERNAME") {
        let trimmed = username.trim();
        if !trimmed.is_empty() && msg.contains(trimmed) {
            let mask = if trimmed.is_ascii() {
                "english"
            } else {
                "korean"
            };
            return msg.replace(trimmed, mask);
        }
    }
    msg.to_string()
}

pub fn sanitize_log_line_for_file(msg: &str, in_private_key_block: &mut bool) -> String {
    let trimmed = msg.trim();
    if trimmed.contains("-----BEGIN RSA PRIVATE KEY-----") {
        *in_private_key_block = true;
        return "[REDACTED RSA PRIVATE KEY]".to_string();
    }
    if *in_private_key_block {
        if trimmed.contains("-----END RSA PRIVATE KEY-----") {
            *in_private_key_block = false;
        }
        return "[REDACTED PRIVATE KEY LINE]".to_string();
    }

    if trimmed.starts_with("Secret tokens:")
        || trimmed.starts_with("Working secret:")
        || trimmed.starts_with("Got blob:")
        || trimmed.contains("QURQVG9rZW5FbmNyeXB0aW9uS2V5")
    {
        if let Some((prefix, _)) = trimmed.split_once(':') {
            return format!("{prefix}: [REDACTED]");
        }
        return "[REDACTED KINDLE SECRET]".to_string();
    }

    let mut masked = mask_username_for_log(msg);
    if masked.contains("@kindle.com") {
        if let Some((prefix, _)) = masked.split_once(':') {
            masked = format!("{prefix}: [REDACTED]@kindle.com");
        }
    }
    masked
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::TitleCacheEntry;

    #[test]
    fn test_sanitize_config_clamps_and_dedups() {
        let mut cfg = AppConfig::default();
        cfg.api_keys = vec![
            " key1 ".to_string(),
            "".to_string(),
            "key1".to_string(),
            "key2".to_string(),
        ];
        cfg.verified_keys.insert("key1".to_string(), true);
        cfg.verified_keys.insert("stale".to_string(), false);
        cfg.model_items = vec![];
        cfg.batch_size = 999;
        cfg.calibre.font_size_pct = 1;
        cfg.calibre.format = "invalid".to_string();

        let clean = sanitize_config(cfg);
        assert_eq!(clean.api_keys, vec!["key1", "key2"]);
        assert_eq!(clean.verified_keys.get("key1").copied(), Some(true));
        assert!(!clean.verified_keys.contains_key("stale"));
        assert_eq!(clean.model_items, default_model_items());
        assert_eq!(clean.batch_size, 40);
        assert_eq!(clean.calibre.font_size_pct, 10);
        assert_eq!(clean.calibre.format, "변환X");
    }

    #[test]
    fn test_atomic_cache_roundtrip() {
        let dir = std::env::temp_dir().join(format!(
            "kindle_cfg_test_{}",
            std::process::id()
        ));
        let _ = fs::create_dir_all(&dir);
        let cache_path = dir.join("cache.json");
        let _ = fs::remove_file(&cache_path);

        update_title_cache_entries_at(&cache_path, |c| {
            c.insert(
                "B0TEST1234".to_string(),
                TitleCacheEntry {
                    original: Some("テスト".to_string()),
                    translated: Some("테스트".to_string()),
                    is_translated: true,
                },
            );
        })
        .unwrap();

        let loaded = load_title_cache_from(&cache_path);
        assert_eq!(loaded.get("B0TEST1234").unwrap().translated.as_deref(), Some("테스트"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_sanitize_log_line_redacts_secrets() {
        let mut in_key = false;
        assert_eq!(
            sanitize_log_line_for_file("-----BEGIN RSA PRIVATE KEY-----", &mut in_key),
            "[REDACTED RSA PRIVATE KEY]"
        );
        assert!(in_key);
        assert_eq!(
            sanitize_log_line_for_file("MIIEpAIBAAKCAQEA...", &mut in_key),
            "[REDACTED PRIVATE KEY LINE]"
        );
        assert_eq!(
            sanitize_log_line_for_file("-----END RSA PRIVATE KEY-----", &mut in_key),
            "[REDACTED PRIVATE KEY LINE]"
        );
        assert!(!in_key);
        assert_eq!(
            sanitize_log_line_for_file("Secret tokens: abc123", &mut in_key),
            "Secret tokens: [REDACTED]"
        );
        assert_eq!(
            sanitize_log_line_for_file("d56b699830 : user_123@kindle.com", &mut in_key),
            "d56b699830 : [REDACTED]@kindle.com"
        );
    }
}
