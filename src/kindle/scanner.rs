use crate::config::load_title_cache;
use crate::models::{BookEntry, LogLevel, WorkerEvent};
use std::fs;
use std::path::Path;
use std::time::UNIX_EPOCH;
use tokio::sync::mpsc::UnboundedSender;

pub fn scan_kindle_books(kindle_folder: &Path, tx: Option<&UnboundedSender<WorkerEvent>>) -> Result<Vec<BookEntry>, String> {
    if !kindle_folder.is_dir() {
        return Err("킨들 폴더 경로가 올바르지 않습니다.".to_string());
    }

    let entries = fs::read_dir(kindle_folder)
        .map_err(|e| format!("폴더 스캔 실패: {e}"))?;

    let mut dirs = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if let Some(name) = path.file_name().and_then(|s| s.to_str()) {
                if name.ends_with("_EBOK") {
                    dirs.push((name.to_string(), path));
                }
            }
        }
    }

    if let Some(tx) = tx {
        let _ = tx.send(WorkerEvent::Log(
            LogLevel::Info,
            format!("총 {}개의 도서 폴더 발견. 목록 구성 중...", dirs.len()),
        ));
    }

    let cache = load_title_cache();
    let mut books = Vec::with_capacity(dirs.len());

    for (folder_name, full_path) in dirs {
        let asin = folder_name.trim_end_matches("_EBOK").to_string();
        let mtime_secs = fs::metadata(&full_path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);

        let entry = cache.get(&asin);
        books.push(BookEntry {
            asin,
            folder_name,
            path: full_path,
            original_title: entry.and_then(|e| e.original.clone()),
            translated_title: entry.and_then(|e| e.translated.clone()),
            is_translated: entry.map(|e| e.is_translated).unwrap_or(false),
            mtime_secs,
            selected: false,
        });
    }

    books.sort_by(|a, b| b.mtime_secs.cmp(&a.mtime_secs));
    Ok(books)
}
