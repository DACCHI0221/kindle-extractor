use crate::config::target_folder_dir;
use crate::kindle::detect::{get_exe_path_by_version, manage_supported_versions};
use crate::models::{AppConfig, BookEntry, LogLevel, WorkerEvent};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::mpsc::UnboundedSender;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const VALID_RESULT_EXTS: &[&str] = &[
    ".kfx-zip", ".epub", ".pdf", ".docx", ".kepub", ".txt", ".azw3", ".mobi",
];

fn has_valid_result_ext(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    VALID_RESULT_EXTS.iter().any(|ext| lower.ends_with(ext))
}

fn strip_valid_ext(name: &str) -> &str {
    let lower = name.to_ascii_lowercase();
    for ext in VALID_RESULT_EXTS {
        if lower.ends_with(ext) {
            return &name[..name.len() - ext.len()];
        }
    }
    name
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        let dst_path = dst.join(entry.file_name());
        if ty.is_dir() {
            copy_dir_recursive(&entry.path(), &dst_path)?;
        } else {
            fs::copy(entry.path(), dst_path)?;
        }
    }
    Ok(())
}

fn decode_console_bytes(bytes: &[u8]) -> String {
    let trimmed = bytes.strip_suffix(b"\r").unwrap_or(bytes);
    if let Ok(s) = std::str::from_utf8(trimmed) {
        return s.to_string();
    }
    let (cow, _, _) = encoding_rs::EUC_KR.decode(trimmed);
    cow.into_owned()
}

fn safe_temp_root() -> PathBuf {
    if let Ok(public_env) = std::env::var("PUBLIC") {
        let public_docs = PathBuf::from(public_env).join("Documents");
        if public_docs.is_dir() {
            return public_docs.join("kindle_temp");
        }
    }
    let fallback_public = PathBuf::from(r"C:\Users\Public\Documents");
    if fallback_public.is_dir() {
        return fallback_public.join("kindle_temp");
    }
    PathBuf::from(r"C:\kindle_temp")
}

pub async fn run_extraction(
    config: AppConfig,
    selected_books: Vec<BookEntry>,
    tx: UnboundedSender<WorkerEvent>,
    cancel: Arc<AtomicBool>,
) {
    let real_target = target_folder_dir();
    if let Err(e) = fs::create_dir_all(&real_target) {
        let _ = tx.send(WorkerEvent::Log(
            LogLevel::Error,
            format!("대상 폴더 생성 실패: {e}"),
        ));
        let _ = tx.send(WorkerEvent::ExtractionFinished {
            success: false,
            extracted_count: 0,
            skipped_existing: 0,
        });
        return;
    }

    let selected_basenames: HashSet<String> = selected_books
        .iter()
        .map(|b| b.folder_name.clone())
        .collect();

    if !config.keep_existing_target_files {
        let _ = tx.send(WorkerEvent::Log(
            LogLevel::Info,
            "기존 결과 폴더 정리 중 (선택되지 않은 도서 삭제)...".to_string(),
        ));
        if let Ok(entries) = fs::read_dir(&real_target) {
            for entry in entries.flatten() {
                let p = entry.path();
                let name = entry.file_name().to_string_lossy().to_string();
                if p.is_dir() {
                    if let Err(e) = fs::remove_dir_all(&p) {
                        let _ = tx.send(WorkerEvent::Log(
                            LogLevel::Warning,
                            format!("[경고] 폴더 삭제 실패 ({name}): {e}"),
                        ));
                    }
                } else {
                    let base = strip_valid_ext(&name);
                    if !selected_basenames.contains(base) || !has_valid_result_ext(&name) {
                        if let Err(e) = fs::remove_file(&p) {
                            let _ = tx.send(WorkerEvent::Log(
                                LogLevel::Warning,
                                format!("[경고] 파일 삭제 실패 ({name}): {e}"),
                            ));
                        }
                    }
                }
            }
        }
    }

    let mut books_to_extract = Vec::new();
    let mut skipped_existing = 0usize;
    for book in &selected_books {
        let kfx_zip_path = real_target.join(format!("{}.kfx-zip", book.folder_name));
        if kfx_zip_path.is_file()
            && fs::metadata(&kfx_zip_path).map(|m| m.len() > 0).unwrap_or(false)
        {
            let _ = tx.send(WorkerEvent::Log(
                LogLevel::Info,
                format!("[스킵] 이미 추출된 파일 존재: {}.kfx-zip", book.folder_name),
            ));
            skipped_existing += 1;
            continue;
        }
        books_to_extract.push(book.clone());
    }

    if books_to_extract.is_empty() {
        let _ = tx.send(WorkerEvent::Log(
            LogLevel::Success,
            "선택한 모든 도서가 이미 추출되어 있습니다. (변환 단계 확인)".to_string(),
        ));
        let _ = tx.send(WorkerEvent::ExtractionFinished {
            success: true,
            extracted_count: 0,
            skipped_existing,
        });
        return;
    }

    let safe_temp_dir = safe_temp_root();
    if safe_temp_dir.exists() {
        let _ = fs::remove_dir_all(&safe_temp_dir);
    }
    let safe_target = safe_temp_dir.join("target_folder");
    if let Err(e) = fs::create_dir_all(&safe_target) {
        let _ = tx.send(WorkerEvent::Log(
            LogLevel::Error,
            format!("[오류] 임시 폴더 생성 실패: {e}"),
        ));
        let _ = tx.send(WorkerEvent::ExtractionFinished {
            success: false,
            extracted_count: 0,
            skipped_existing,
        });
        return;
    }

    let _ = tx.send(WorkerEvent::Log(
        LogLevel::Info,
        format!("작업 경로: {}", safe_temp_dir.display()),
    ));
    let _ = tx.send(WorkerEvent::Log(
        LogLevel::Info,
        "도서를 안전한 ASCII 경로로 복사 중...".to_string(),
    ));

    for book in &books_to_extract {
        if cancel.load(Ordering::Relaxed) {
            let _ = fs::remove_dir_all(&safe_temp_dir);
            let _ = tx.send(WorkerEvent::ExtractionFinished {
                success: false,
                extracted_count: 0,
                skipped_existing,
            });
            return;
        }
        let dst = safe_target.join(&book.folder_name);
        if let Err(e) = copy_dir_recursive(&book.path, &dst) {
            let _ = tx.send(WorkerEvent::Log(
                LogLevel::Error,
                format!("[오류] 복사 실패 ({}): {e}", book.folder_name),
            ));
        }
    }

    let mut exe_path = get_exe_path_by_version(&config.kindle_version);
    if exe_path.as_ref().map(|p| !p.is_file()).unwrap_or(true) {
        let supported = manage_supported_versions();
        if let Some(first) = supported.first() {
            if let Some(fallback) = get_exe_path_by_version(first) {
                if fallback.is_file() {
                    let _ = tx.send(WorkerEvent::Log(
                        LogLevel::Warning,
                        format!("[안내] 설정된 엔진이 없어 최신 감지 엔진({first})으로 대체 실행합니다."),
                    ));
                    exe_path = Some(fallback);
                }
            }
        }
    }

    let Some(exe_full_path) = exe_path.filter(|p| p.is_file()) else {
        let _ = tx.send(WorkerEvent::Log(
            LogLevel::Error,
            "[오류] 'dedrm_exe' 폴더에서 사용 가능한 실행 엔진(.exe)을 찾을 수 없습니다.".to_string(),
        ));
        let _ = fs::remove_dir_all(&safe_temp_dir);
        let _ = tx.send(WorkerEvent::ExtractionFinished {
            success: false,
            extracted_count: 0,
            skipped_existing,
        });
        return;
    };

    let exe_name = exe_full_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("engine.exe")
        .to_string();
    let _ = tx.send(WorkerEvent::Log(
        LogLevel::Info,
        format!("추출 시작 (엔진: {exe_name})"),
    ));

    let mut cmd = Command::new(&exe_full_path);
    cmd.arg(&safe_target)
        .arg(&safe_target)
        .current_dir(&safe_temp_dir)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            let _ = tx.send(WorkerEvent::Log(
                LogLevel::Error,
                format!("[시스템 오류] 추출 엔진 실행 실패: {e}"),
            ));
            let _ = fs::remove_dir_all(&safe_temp_dir);
            let _ = tx.send(WorkerEvent::ExtractionFinished {
                success: false,
                extracted_count: 0,
                skipped_existing,
            });
            return;
        }
    };

    let stdout_handle = child.stdout.take().map(|stdout| {
        let tx_out = tx.clone();
        tokio::spawn(async move {
            let mut reader = BufReader::new(stdout);
            let mut buf = Vec::new();
            while let Ok(n) = reader.read_until(b'\n', &mut buf).await {
                if n == 0 {
                    break;
                }
                let line = decode_console_bytes(&buf[..n]);
                let trimmed = line.trim();
                if !trimmed.is_empty() {
                    let _ = tx_out.send(WorkerEvent::Log(LogLevel::Debug, trimmed.to_string()));
                }
                buf.clear();
            }
        })
    });

    let stderr_handle = child.stderr.take().map(|stderr| {
        let tx_err = tx.clone();
        tokio::spawn(async move {
            let mut reader = BufReader::new(stderr);
            let mut buf = Vec::new();
            while let Ok(n) = reader.read_until(b'\n', &mut buf).await {
                if n == 0 {
                    break;
                }
                let line = decode_console_bytes(&buf[..n]);
                let trimmed = line.trim();
                if !trimmed.is_empty() {
                    let _ = tx_err.send(WorkerEvent::Log(LogLevel::Warning, trimmed.to_string()));
                }
                buf.clear();
            }
        })
    });

    let start = Instant::now();
    let timeout = Duration::from_secs(1800);
    let mut timed_out = false;
    let mut cancelled = false;

    loop {
        if cancel.load(Ordering::Relaxed) {
            cancelled = true;
            let _ = child.kill().await;
            break;
        }
        if start.elapsed() > timeout {
            timed_out = true;
            let _ = tx.send(WorkerEvent::Log(
                LogLevel::Error,
                "[오류] 추출 프로세스가 너무 오랫동안 응답하지 않습니다 (30분 초과).".to_string(),
            ));
            let _ = child.kill().await;
            break;
        }
        match child.try_wait() {
            Ok(Some(_status)) => break,
            Ok(None) => tokio::time::sleep(Duration::from_millis(150)).await,
            Err(e) => {
                let _ = tx.send(WorkerEvent::Log(
                    LogLevel::Error,
                    format!("[시스템 오류] 프로세스 대기 실패: {e}"),
                ));
                break;
            }
        }
    }

    if let Some(h) = stdout_handle {
        let _ = h.await;
    }
    if let Some(h) = stderr_handle {
        let _ = h.await;
    }

    if !cancelled && !timed_out {
        let _ = tx.send(WorkerEvent::Log(
            LogLevel::Info,
            "추출 결과 파일을 target_folder로 복사 중...".to_string(),
        ));
        if let Ok(entries) = fs::read_dir(&safe_target) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_file() {
                    if let Some(name) = p.file_name().and_then(|s| s.to_str()) {
                        if has_valid_result_ext(name) {
                            let dst = real_target.join(name);
                            if let Err(e) = fs::copy(&p, &dst) {
                                let _ = tx.send(WorkerEvent::Log(
                                    LogLevel::Warning,
                                    format!("[경고] 결과 파일 복사 실패 ({name}): {e}"),
                                ));
                            }
                        }
                    }
                }
            }
        }
    }

    let _ = fs::remove_dir_all(&safe_temp_dir);

    let mut extracted_count = 0usize;
    for book in &books_to_extract {
        let kfx_zip_path = real_target.join(format!("{}.kfx-zip", book.folder_name));
        if kfx_zip_path.is_file()
            && fs::metadata(&kfx_zip_path).map(|m| m.len() > 0).unwrap_or(false)
        {
            extracted_count += 1;
        }
    }

    if cancelled {
        let _ = tx.send(WorkerEvent::Log(
            LogLevel::Warning,
            "사용자에 의해 추출이 중단되었습니다.".to_string(),
        ));
        let _ = tx.send(WorkerEvent::ExtractionFinished {
            success: false,
            extracted_count,
            skipped_existing,
        });
    } else if extracted_count > 0 {
        let _ = tx.send(WorkerEvent::Log(
            LogLevel::Success,
            format!("[성공] kfx-zip 신규 추출 완료! (성공: {extracted_count}건)"),
        ));
        let _ = tx.send(WorkerEvent::ExtractionFinished {
            success: true,
            extracted_count,
            skipped_existing,
        });
    } else {
        let _ = tx.send(WorkerEvent::Log(
            LogLevel::Error,
            "[실패] 신규 추출된 kfx-zip 파일이 생성되지 않았습니다.".to_string(),
        ));
        let _ = tx.send(WorkerEvent::ExtractionFinished {
            success: false,
            extracted_count: 0,
            skipped_existing,
        });
    }
}
