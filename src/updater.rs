use crate::config::{dedrm_dir, resolve_app_exe_dir, resolve_portable_root};
use crate::kindle::detect::{exe_name_to_version_label, manage_supported_versions_in, version_sort_key};
use crate::models::{
    LogLevel, ModelItem, ReleaseInfo, RemoteEngineInfo, WorkerEvent, APP_VERSION, GITHUB_REPO,
    MODELS_PRIMARY_REPO, UPDATE_EXIT_CODE,
};
use futures_util::StreamExt;
use regex::Regex;
use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::time::Duration;
use tokio::sync::mpsc::UnboundedSender;

pub const EMBEDDED_CHANGELOG: &str = include_str!("../CHANGELOG.md");

static RE_ENGINE_EXE: OnceLock<Regex> = OnceLock::new();

fn re_engine_exe() -> &'static Regex {
    RE_ENGINE_EXE.get_or_init(|| Regex::new(r"(?i)^MS_KINDLE_\d+\.exe$").unwrap())
}

#[derive(Debug, Deserialize)]
struct GhRelease {
    tag_name: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    published_at: String,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

#[derive(Debug, Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
}

#[derive(Debug, Deserialize)]
struct GhContentItem {
    name: String,
    #[serde(rename = "type")]
    item_type: String,
    #[serde(default)]
    size: u64,
    #[serde(default)]
    download_url: Option<String>,
}

pub fn normalize_semver(raw: &str) -> Option<Version> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    let core = trimmed.split(['-', '+']).next().unwrap_or(trimmed);
    let mut parts: Vec<&str> = core.split('.').collect();
    while parts.len() < 3 {
        parts.push("0");
    }
    let normalized = parts[..3].join(".");
    Version::parse(&normalized).ok()
}

pub fn is_newer_version(candidate_tag: &str, current_version: &str) -> bool {
    match (
        normalize_semver(candidate_tag),
        normalize_semver(current_version),
    ) {
        (Some(cand), Some(curr)) => cand > curr,
        _ => false,
    }
}

pub async fn fetch_releases() -> Result<(bool, Vec<ReleaseInfo>), String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .connect_timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| format!("업데이트 클라이언트 생성 실패: {e}"))?;

    let url = format!("https://api.github.com/repos/{GITHUB_REPO}/releases?per_page=15");
    let resp = client
        .get(&url)
        .header("User-Agent", format!("kindle-extractor-rust/{APP_VERSION}"))
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| format!("GitHub 릴리즈 조회 실패: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("GitHub API 응답 오류: HTTP {}", resp.status()));
    }

    let gh_releases: Vec<GhRelease> = resp
        .json()
        .await
        .map_err(|e| format!("릴리즈 정보 파싱 실패: {e}"))?;

    let releases: Vec<ReleaseInfo> = gh_releases
        .into_iter()
        .filter(|r| !r.draft && !r.prerelease)
        .map(|r| {
            let exe_download_url = r
                .assets
                .iter()
                .find(|a| a.name.eq_ignore_ascii_case("kindle-extractor.exe"))
                .or_else(|| {
                    r.assets.iter().find(|a| {
                        let lower = a.name.to_ascii_lowercase();
                        lower.ends_with(".exe") && !is_engine_exe_name(&a.name)
                    })
                })
                .map(|a| a.browser_download_url.clone());

            let sha256_url = r
                .assets
                .iter()
                .find(|a| {
                    let lower = a.name.to_ascii_lowercase();
                    lower == "checksums.txt"
                        || lower.ends_with(".sha256")
                        || lower.contains("sha256")
                })
                .map(|a| a.browser_download_url.clone());

            let published_at = r.published_at.split('T').next().unwrap_or("").to_string();

            ReleaseInfo {
                tag_name: r.tag_name,
                name: r.name,
                body: r.body,
                published_at,
                html_url: r.html_url,
                exe_download_url,
                sha256_url,
            }
        })
        .collect();

    let latest_is_newer = releases
        .first()
        .map(|r| is_newer_version(&r.tag_name, APP_VERSION))
        .unwrap_or(false);

    Ok((latest_is_newer, releases))
}

pub fn staged_update_path() -> PathBuf {
    resolve_app_exe_dir().join("kindle-extractor.new.exe")
}

pub fn parse_sha256_from_checksum_text(text: &str) -> Option<String> {
    let line_count = text.lines().count();
    for line in text.lines() {
        let lower = line.to_ascii_lowercase();
        if lower.contains("kindle-extractor.exe") || line_count == 1 {
            for token in line.split_whitespace() {
                if token.len() == 64 && token.chars().all(|c| c.is_ascii_hexdigit()) {
                    return Some(token.to_ascii_lowercase());
                }
            }
        }
    }
    None
}

pub async fn download_update<F>(
    exe_url: &str,
    sha256_url: Option<&str>,
    mut on_progress: F,
) -> Result<PathBuf, String>
where
    F: FnMut(f32),
{
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(120))
        .connect_timeout(Duration::from_secs(15))
        .build()
        .map_err(|e| format!("다운로드 클라이언트 생성 실패: {e}"))?;

    let expected_sha256 = if let Some(chk_url) = sha256_url {
        match client
            .get(chk_url)
            .header("User-Agent", format!("kindle-extractor-rust/{APP_VERSION}"))
            .send()
            .await
        {
            Ok(resp) if resp.status().is_success() => {
                let text = resp.text().await.unwrap_or_default();
                parse_sha256_from_checksum_text(&text)
            }
            _ => None,
        }
    } else {
        None
    };

    let resp = client
        .get(exe_url)
        .header("User-Agent", format!("kindle-extractor-rust/{APP_VERSION}"))
        .send()
        .await
        .map_err(|e| format!("업데이트 다운로드 연결 실패: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("업데이트 다운로드 오류: HTTP {}", resp.status()));
    }

    let total_size = resp.content_length().unwrap_or(0);
    let target_path = staged_update_path();
    let tmp_path = target_path.with_extension("exe.part");

    if let Some(parent) = target_path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("업데이트 폴더 준비 실패: {e}"))?;
    }

    let mut file =
        fs::File::create(&tmp_path).map_err(|e| format!("임시 파일 생성 실패: {e}"))?;
    let mut hasher = Sha256::new();
    let mut downloaded: u64 = 0;

    let mut stream = resp.bytes_stream();
    while let Some(chunk_res) = stream.next().await {
        let chunk = chunk_res.map_err(|e| format!("다운로드 스트림 오류: {e}"))?;
        file.write_all(&chunk)
            .map_err(|e| format!("임시 파일 쓰기 실패: {e}"))?;
        hasher.update(&chunk);
        downloaded += chunk.len() as u64;
        if total_size > 0 {
            on_progress((downloaded as f32 / total_size as f32).clamp(0.0, 0.99));
        }
    }
    file.flush().map_err(|e| format!("파일 플러시 실패: {e}"))?;
    drop(file);

    if downloaded < 100_000 {
        let _ = fs::remove_file(&tmp_path);
        return Err("다운로드된 실행 파일 크기가 비정상적으로 작습니다.".to_string());
    }

    if let Some(expected) = expected_sha256 {
        let actual = hex::encode(hasher.finalize());
        if !actual.eq_ignore_ascii_case(&expected) {
            let _ = fs::remove_file(&tmp_path);
            return Err(format!(
                "SHA-256 무결성 검증 실패 (기대: {expected}, 실제: {actual})"
            ));
        }
    }

    if target_path.exists() {
        let _ = fs::remove_file(&target_path);
    }
    fs::rename(&tmp_path, &target_path).map_err(|e| format!("업데이트 파일 준비 실패: {e}"))?;
    on_progress(1.0);
    Ok(target_path)
}

pub(crate) fn build_bat_apply_update_raw_arg(bat_path: &Path) -> String {
    format!("/C \"\"{}\" --apply-update\"", bat_path.display())
}

pub fn apply_staged_update_and_exit() -> ! {
    let launched_by_bat = std::env::var("KINDLE_EXTRACTOR_LAUNCHER").as_deref() == Ok("1");
    if launched_by_bat {
        std::process::exit(UPDATE_EXIT_CODE);
    }

    let bat_path = resolve_portable_root().join("실행 파일.bat");
    if bat_path.is_file() {
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            let raw = build_bat_apply_update_raw_arg(&bat_path);
            let _ = Command::new("cmd").raw_arg(raw).spawn();
        }
        #[cfg(not(windows))]
        {
            let cmd_arg = format!("\"{}\" --apply-update", bat_path.display());
            let _ = Command::new("cmd").args(["/C", &cmd_arg]).spawn();
        }
    } else {
        #[cfg(windows)]
        if let Ok(current_exe) = std::env::current_exe() {
            let staged = staged_update_path();
            let _ = Command::new("powershell")
                .args([
                    "-NoProfile",
                    "-WindowStyle",
                    "Hidden",
                    "-Command",
                    "Start-Sleep -Seconds 1; Move-Item -Force $env:KE_NEW $env:KE_CUR; Start-Process -FilePath $env:KE_CUR",
                ])
                .env("KE_NEW", &staged)
                .env("KE_CUR", &current_exe)
                .spawn();
        }
    }
    std::process::exit(0);
}

pub fn restart_app_and_exit() -> ! {
    if let Ok(exe) = std::env::current_exe() {
        if Command::new(&exe)
            .env_remove("KINDLE_EXTRACTOR_LAUNCHER")
            .spawn()
            .is_ok()
        {
            std::process::exit(0);
        }
    }
    if std::env::var("KINDLE_EXTRACTOR_LAUNCHER").as_deref() == Ok("1") {
        std::process::exit(UPDATE_EXIT_CODE);
    }
    std::process::exit(0);
}

// --- Remote models.json sync ---

#[derive(Debug, Deserialize)]
struct RemoteModelItemV2 {
    id: String,
    #[serde(default)]
    label: String,
    #[serde(default = "default_true")]
    enabled: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Deserialize)]
struct RemoteModelsV2Json {
    #[serde(default)]
    models: Vec<RemoteModelItemV2>,
}

#[derive(Debug, Deserialize)]
struct RemoteModelsLegacyJson {
    #[serde(default)]
    models: Vec<String>,
}

fn sanitize_model_item(id: &str, label: &str, enabled: bool) -> Option<ModelItem> {
    let clean_id = id.trim().to_string();
    if clean_id.is_empty() {
        return None;
    }
    let clean_label = if label.trim().is_empty() {
        clean_id.clone()
    } else {
        label.trim().to_string()
    };
    Some(ModelItem {
        id: clean_id,
        label: clean_label,
        enabled,
        is_custom: false,
    })
}

pub fn parse_remote_model_items(text: &str) -> Result<Vec<ModelItem>, String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err("원격 모델 목록이 비어 있습니다.".to_string());
    }

    let raw: Vec<ModelItem> = if let Ok(v2) = serde_json::from_str::<RemoteModelsV2Json>(trimmed) {
        if !v2.models.is_empty() {
            v2.models
                .into_iter()
                .filter_map(|m| sanitize_model_item(&m.id, &m.label, m.enabled))
                .collect()
        } else {
            Vec::new()
        }
    } else if let Ok(v2_arr) = serde_json::from_str::<Vec<RemoteModelItemV2>>(trimmed) {
        v2_arr
            .into_iter()
            .filter_map(|m| sanitize_model_item(&m.id, &m.label, m.enabled))
            .collect()
    } else if let Ok(obj) = serde_json::from_str::<RemoteModelsLegacyJson>(trimmed) {
        obj.models
            .into_iter()
            .filter_map(|s| sanitize_model_item(&s, &s, true))
            .collect()
    } else if let Ok(arr) = serde_json::from_str::<Vec<String>>(trimmed) {
        arr.into_iter()
            .filter_map(|s| sanitize_model_item(&s, &s, true))
            .collect()
    } else {
        trimmed
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .filter_map(|s| sanitize_model_item(s, s, true))
            .collect()
    };

    let mut clean: Vec<ModelItem> = Vec::new();
    for item in raw {
        if !clean.iter().any(|x| x.id == item.id) {
            clean.push(item);
        }
    }

    if clean.is_empty() {
        Err("파싱된 모델 ID가 없습니다.".to_string())
    } else {
        Ok(clean)
    }
}

pub fn merge_remote_model_items(
    current: &[ModelItem],
    remote: Vec<ModelItem>,
    force_reset: bool,
) -> Vec<ModelItem> {
    if force_reset || current.is_empty() {
        return remote;
    }

    let mut remote_map: HashMap<String, ModelItem> = remote
        .iter()
        .cloned()
        .map(|r| (r.id.clone(), r))
        .collect();
    let mut out = Vec::with_capacity(current.len() + remote.len());
    for cur in current {
        let mut next = cur.clone();
        if let Some(rem) = remote_map.remove(&cur.id) {
            if !rem.label.is_empty() && !cur.is_custom {
                next.label = rem.label;
            }
        }
        out.push(next);
    }
    for rem in remote {
        if remote_map.contains_key(&rem.id) {
            out.push(rem);
        }
    }
    out
}

pub async fn fetch_remote_models() -> Result<Vec<ModelItem>, String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .connect_timeout(Duration::from_secs(8))
        .build()
        .map_err(|e| format!("모델 조회 클라이언트 생성 실패: {e}"))?;

    let urls = [
        format!("https://raw.githubusercontent.com/{MODELS_PRIMARY_REPO}/main/models.json"),
        format!("https://raw.githubusercontent.com/{GITHUB_REPO}/main/models.json"),
    ];

    let mut last_err = "모델 목록 조회 실패".to_string();
    for url in urls {
        match client
            .get(&url)
            .header("User-Agent", format!("kindle-extractor-rust/{APP_VERSION}"))
            .header("Cache-Control", "no-cache")
            .send()
            .await
        {
            Ok(resp) if resp.status().is_success() => {
                if let Ok(body) = resp.text().await {
                    if let Ok(items) = parse_remote_model_items(&body) {
                        return Ok(items);
                    }
                }
            }
            Ok(resp) => {
                last_err = format!("HTTP {}", resp.status());
            }
            Err(e) => {
                last_err = format!("{e}");
            }
        }
    }

    Err(format!("GitHub 모델 목록 조회 실패 ({last_err})"))
}

// --- Remote MS_KINDLE_*.exe engine discovery & download ---

pub fn is_engine_exe_name(name: &str) -> bool {
    re_engine_exe().is_match(name.trim())
}

pub async fn fetch_remote_engines() -> Result<Vec<RemoteEngineInfo>, String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .connect_timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| format!("엔진 조회 클라이언트 생성 실패: {e}"))?;

    let mut map: HashMap<String, RemoteEngineInfo> = HashMap::new();
    let mut any_ok = false;
    let mut last_err = String::new();

    // 1. Repository dedrm_exe/ folder
    let contents_url =
        format!("https://api.github.com/repos/{GITHUB_REPO}/contents/dedrm_exe");
    match client
        .get(&contents_url)
        .header("User-Agent", format!("kindle-extractor-rust/{APP_VERSION}"))
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
    {
        Ok(resp) if resp.status().is_success() => {
            any_ok = true;
            if let Ok(items) = resp.json::<Vec<GhContentItem>>().await {
                for item in items {
                    if item.item_type == "file" && is_engine_exe_name(&item.name) {
                        if let Some(dl_url) = item.download_url {
                            let version_label = exe_name_to_version_label(&item.name);
                            map.insert(
                                item.name.clone(),
                                RemoteEngineInfo {
                                    filename: item.name,
                                    version_label,
                                    download_url: dl_url,
                                    size: item.size,
                                },
                            );
                        }
                    }
                }
            }
        }
        Ok(resp) => {
            last_err = format!("contents API HTTP {}", resp.status());
        }
        Err(e) => {
            last_err = e.to_string();
        }
    }

    // 2. Latest GitHub Release assets
    let rel_url = format!("https://api.github.com/repos/{GITHUB_REPO}/releases/latest");
    match client
        .get(&rel_url)
        .header("User-Agent", format!("kindle-extractor-rust/{APP_VERSION}"))
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
    {
        Ok(resp) if resp.status().is_success() => {
            any_ok = true;
            if let Ok(rel) = resp.json::<GhRelease>().await {
                for asset in rel.assets {
                    if is_engine_exe_name(&asset.name) {
                        let version_label = exe_name_to_version_label(&asset.name);
                        map.entry(asset.name.clone()).or_insert(RemoteEngineInfo {
                            filename: asset.name,
                            version_label,
                            download_url: asset.browser_download_url,
                            size: asset.size,
                        });
                    }
                }
            }
        }
        Ok(resp) => {
            if last_err.is_empty() {
                last_err = format!("releases API HTTP {}", resp.status());
            }
        }
        Err(e) => {
            if last_err.is_empty() {
                last_err = e.to_string();
            }
        }
    }

    if !any_ok && map.is_empty() {
        return Err(format!("원격 엔진 조회 실패: {last_err}"));
    }

    let mut list: Vec<RemoteEngineInfo> = map.into_values().collect();
    list.sort_by(|a, b| version_sort_key(&b.version_label).cmp(&version_sort_key(&a.version_label)));
    Ok(list)
}

pub fn find_missing_remote_engines<'a>(
    remote: &'a [RemoteEngineInfo],
    local_labels: &[String],
) -> Vec<&'a RemoteEngineInfo> {
    remote
        .iter()
        .filter(|r| !local_labels.contains(&r.version_label))
        .collect()
}

pub async fn download_missing_engines(
    engines: Vec<RemoteEngineInfo>,
    tx: UnboundedSender<WorkerEvent>,
) {
    let target_dir = dedrm_dir();
    if let Err(e) = fs::create_dir_all(&target_dir) {
        let _ = tx.send(WorkerEvent::EnginesSynced(Err(format!(
            "엔진 폴더 생성 실패: {e}"
        ))));
        return;
    }

    let client = match reqwest::Client::builder()
        .timeout(Duration::from_secs(120))
        .connect_timeout(Duration::from_secs(15))
        .build()
    {
        Ok(c) => c,
        Err(e) => {
            let _ = tx.send(WorkerEvent::EnginesSynced(Err(format!(
                "다운로드 클라이언트 생성 실패: {e}"
            ))));
            return;
        }
    };

    let mut downloaded_names = Vec::new();
    for eng in engines {
        let dst = target_dir.join(&eng.filename);
        if dst.is_file()
            && fs::metadata(&dst).map(|m| m.len() > 0).unwrap_or(false)
        {
            continue;
        }

        let _ = tx.send(WorkerEvent::Log(
            LogLevel::Info,
            format!("엔진 다운로드 중: {} ({})...", eng.filename, eng.version_label),
        ));

        match client
            .get(&eng.download_url)
            .header("User-Agent", format!("kindle-extractor-rust/{APP_VERSION}"))
            .send()
            .await
        {
            Ok(resp) if resp.status().is_success() => {
                let tmp = dst.with_extension("exe.part");
                match resp.bytes().await {
                    Ok(bytes) if bytes.len() > 10_000 => {
                        if fs::write(&tmp, &bytes).is_ok() && fs::rename(&tmp, &dst).is_ok() {
                            downloaded_names.push(eng.filename.clone());
                            let _ = tx.send(WorkerEvent::Log(
                                LogLevel::Success,
                                format!("엔진 설치 완료: {}", eng.filename),
                            ));
                        } else {
                            let _ = fs::remove_file(&tmp);
                        }
                    }
                    _ => {
                        let _ = fs::remove_file(&tmp);
                    }
                }
            }
            Ok(resp) => {
                let _ = tx.send(WorkerEvent::Log(
                    LogLevel::Warning,
                    format!("엔진 다운로드 실패 ({}): HTTP {}", eng.filename, resp.status()),
                ));
            }
            Err(e) => {
                let _ = tx.send(WorkerEvent::Log(
                    LogLevel::Warning,
                    format!("엔진 다운로드 오류 ({}): {e}", eng.filename),
                ));
            }
        }
    }

    let _ = manage_supported_versions_in(&target_dir);
    let _ = tx.send(WorkerEvent::EnginesSynced(Ok(downloaded_names)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_version_comparison() {
        assert!(is_newer_version("v1.1.0", "1.0.0"));
        assert!(!is_newer_version("v1.0.0", "1.0.0"));
        assert!(!is_newer_version("0.9.5", "1.0.0"));
    }

    #[test]
    fn test_parse_sha256() {
        let sample = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855  kindle-extractor.exe\n";
        assert_eq!(
            parse_sha256_from_checksum_text(sample).as_deref(),
            Some("e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855")
        );
    }

    #[test]
    fn test_parse_remote_model_items() {
        let v2 = r#"{"schema_version": 2, "models": [{"id": "gemini-3.5-flash-lite", "label": "Gemini 3.5 Flash-Lite", "enabled": true}, {"id": "gemini-2.5-flash", "enabled": false}]}"#;
        let parsed = parse_remote_model_items(v2).unwrap();
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].label, "Gemini 3.5 Flash-Lite");
        assert!(parsed[0].enabled);
        assert!(!parsed[1].enabled);

        let arr = r#"["gemini-3.1-flash-lite", "gemini-3.1-flash-lite", "gemini-3.8-flash"]"#;
        let ids: Vec<String> = parse_remote_model_items(arr)
            .unwrap()
            .into_iter()
            .map(|m| m.id)
            .collect();
        assert_eq!(ids, vec!["gemini-3.1-flash-lite", "gemini-3.8-flash"]);
    }

    #[test]
    fn test_is_engine_exe_name() {
        assert!(is_engine_exe_name("MS_KINDLE_115634.exe"));
        assert!(is_engine_exe_name("ms_kindle_1025218.EXE"));
        assert!(!is_engine_exe_name("kindle-extractor.exe"));
        assert!(!is_engine_exe_name("MS_KINDLE_115634.txt"));
    }

    #[test]
    fn test_find_missing_remote_engines() {
        let remote = vec![
            RemoteEngineInfo {
                filename: "MS_KINDLE_116000.exe".to_string(),
                version_label: "MS 1.1.6000".to_string(),
                download_url: "https://example.invalid/116000.exe".to_string(),
                size: 100,
            },
            RemoteEngineInfo {
                filename: "MS_KINDLE_115634.exe".to_string(),
                version_label: "MS 1.1.5634".to_string(),
                download_url: "https://example.invalid/115634.exe".to_string(),
                size: 100,
            },
        ];

        let all_local = vec!["MS 1.1.6000".to_string(), "MS 1.1.5634".to_string()];
        assert!(find_missing_remote_engines(&remote, &all_local).is_empty());

        let old_local = vec!["MS 1.1.5634".to_string()];
        let missing = find_missing_remote_engines(&remote, &old_local);
        assert_eq!(missing.len(), 1);
        assert_eq!(missing[0].version_label, "MS 1.1.6000");

        let empty_local: Vec<String> = Vec::new();
        let missing_all = find_missing_remote_engines(&remote, &empty_local);
        assert_eq!(missing_all.len(), 2);
        assert_eq!(missing_all[0].version_label, "MS 1.1.6000");
        assert_eq!(missing_all[1].version_label, "MS 1.1.5634");
    }

    #[test]
    fn test_build_bat_apply_update_raw_arg() {
        let path = Path::new(r"C:\Users\Test User\킨들 추출\실행 파일.bat");
        assert_eq!(
            build_bat_apply_update_raw_arg(path),
            r#"/C ""C:\Users\Test User\킨들 추출\실행 파일.bat" --apply-update""#
        );
    }
}
