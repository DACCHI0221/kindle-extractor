use crate::config::target_folder_dir;
use crate::models::{AppConfig, BookEntry, CalibreConfig, LogLevel, WorkerEvent};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::AsyncReadExt;
use tokio::process::Command;
use tokio::sync::mpsc::UnboundedSender;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub fn detect_calibre_convert() -> Option<(PathBuf, &'static str)> {
    // 1. Check PATH
    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let candidate = dir.join("ebook-convert.exe");
            if candidate.is_file() {
                return Some((candidate, "시스템 PATH"));
            }
            let unix_candidate = dir.join("ebook-convert");
            if unix_candidate.is_file() {
                return Some((unix_candidate, "시스템 PATH"));
            }
        }
    }

    // 2. Windows Registry (HKLM Uninstall & WOW6432Node)
    #[cfg(windows)]
    {
        use winreg::enums::HKEY_LOCAL_MACHINE;
        use winreg::RegKey;

        let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
        for subkey in [
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\calibre",
            r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\calibre",
        ] {
            if let Ok(key) = hklm.open_subkey(subkey) {
                if let Ok(loc) = key.get_value::<String, _>("InstallLocation") {
                    let check = PathBuf::from(loc.trim()).join("ebook-convert.exe");
                    if check.is_file() {
                        return Some((check, "레지스트리"));
                    }
                }
            }
        }
    }

    // 3. Common drive installation folders
    let drives = ["C:\\", "D:\\", "E:\\", "F:\\", "G:\\"];
    let folders = [
        r"Program Files\Calibre2",
        r"Program Files (x86)\Calibre2",
        r"Calibre2",
        r"Calibre Portable\Calibre",
    ];
    for drive in drives {
        let drive_path = Path::new(drive);
        if !drive_path.exists() {
            continue;
        }
        for folder in folders {
            let check = drive_path.join(folder).join("ebook-convert.exe");
            if check.is_file() {
                return Some((check, "드라이브 탐색"));
            }
        }
    }

    None
}

pub fn build_calibre_args(
    calibre: &CalibreConfig,
    input_file: &Path,
    output_file: &Path,
) -> Vec<String> {
    let mut args = vec![
        input_file.to_string_lossy().to_string(),
        output_file.to_string_lossy().to_string(),
    ];

    if calibre.remove_spacing {
        args.push("--remove-paragraph-spacing".to_string());
    }
    if calibre.remove_margins {
        for flag in [
            "--margin-top",
            "0",
            "--margin-bottom",
            "0",
            "--margin-left",
            "0",
            "--margin-right",
            "0",
        ] {
            args.push(flag.to_string());
        }
    }
    if calibre.font_size_pct != 100 {
        let base_pt = ((12.0 * (calibre.font_size_pct as f32 / 100.0)).round() as i32).max(1);
        args.push("--base-font-size".to_string());
        args.push(base_pt.to_string());
    }

    let mut extra_css = Vec::new();
    if calibre.remove_ruby {
        extra_css.push(
            "rt, rp { display: none !important; font-size: 0 !important; visibility: hidden !important; }"
                .to_string(),
        );
    }
    if calibre.force_horizontal {
        extra_css.push(
            "html, body, div, p, span { writing-mode: horizontal-tb !important; -webkit-writing-mode: horizontal-tb !important; text-orientation: mixed !important; }"
                .to_string(),
        );
    }

    let mut style_props = Vec::new();
    if calibre.line_spacing_pct != 100 {
        style_props.push(format!(
            "line-height: {:.2} !important;",
            calibre.line_spacing_pct as f32 / 100.0
        ));
    }
    if calibre.paragraph_spacing_pct != 100 {
        style_props.push(format!(
            "margin-bottom: {:.2}em !important;",
            calibre.paragraph_spacing_pct as f32 / 100.0
        ));
    }
    if !style_props.is_empty() {
        extra_css.push(format!("p, div {{ {} }}", style_props.join(" ")));
    }

    let custom = calibre.custom_css.trim().replace(['\r', '\n'], " ");
    if !custom.is_empty() {
        extra_css.push(custom);
    }

    if !extra_css.is_empty() {
        args.push("--extra-css".to_string());
        args.push(extra_css.join(" "));
    }

    args
}

pub fn sanitize_windows_filename(raw: &str) -> String {
    let invalid = ['<', '>', ':', '"', '/', '\\', '|', '?', '*'];
    let cleaned: String = raw
        .chars()
        .map(|c| if invalid.contains(&c) || c.is_control() { '_' } else { c })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.').trim().to_string();
    if trimmed.is_empty() {
        "untitled".to_string()
    } else {
        // Keep filename comfortably within Windows path limits
        trimmed.chars().take(140).collect()
    }
}

fn unique_output_path(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let base = sanitize_windows_filename(stem);
    let candidate = dir.join(format!("{base}.{ext}"));
    if !candidate.exists() {
        return candidate;
    }
    for n in 2..1000 {
        let next = dir.join(format!("{base} ({n}).{ext}"));
        if !next.exists() {
            return next;
        }
    }
    candidate
}

pub async fn run_calibre_conversion(
    config: AppConfig,
    selected_books: Vec<BookEntry>,
    tx: UnboundedSender<WorkerEvent>,
    cancel: Arc<AtomicBool>,
) {
    let fmt = config.calibre.format.trim().to_string();
    if fmt == "변환X" || fmt.is_empty() {
        let _ = tx.send(WorkerEvent::ConversionFinished {
            converted: false,
            converted_count: 0,
        });
        return;
    }

    let _ = tx.send(WorkerEvent::Log(
        LogLevel::Info,
        "Calibre 탐색을 시작합니다.".to_string(),
    ));

    let Some((ebook_convert_path, source_desc)) = detect_calibre_convert() else {
        let _ = tx.send(WorkerEvent::Log(
            LogLevel::Warning,
            " └─ [실패] Calibre 엔진(ebook-convert.exe)이 없어 자동 변환을 건너뜁니다.".to_string(),
        ));
        let _ = tx.send(WorkerEvent::ConversionFinished {
            converted: false,
            converted_count: 0,
        });
        return;
    };

    let _ = tx.send(WorkerEvent::Log(
        LogLevel::Info,
        format!(
            " ├─ [발견] {source_desc}에서 발견: {}",
            ebook_convert_path.display()
        ),
    ));

    let mut book_by_folder: HashMap<String, BookEntry> = HashMap::new();
    for b in selected_books {
        book_by_folder.insert(b.folder_name.clone(), b);
    }

    let target_dir = target_folder_dir();
    let mut kfx_files: Vec<PathBuf> = Vec::new();
    if let Ok(entries) = fs::read_dir(&target_dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_file() {
                if let Some(name) = p.file_name().and_then(|s| s.to_str()) {
                    if name.to_ascii_lowercase().ends_with(".kfx-zip")
                        && fs::metadata(&p).map(|m| m.len() > 0).unwrap_or(false)
                    {
                        let stem = p
                            .file_stem()
                            .and_then(|s| s.to_str())
                            .unwrap_or("");
                        if book_by_folder.is_empty() || book_by_folder.contains_key(stem) {
                            kfx_files.push(p);
                        }
                    }
                }
            }
        }
    }

    if kfx_files.is_empty() {
        let _ = tx.send(WorkerEvent::ConversionFinished {
            converted: false,
            converted_count: 0,
        });
        return;
    }

    let mut style_msg = format!(
        "▶ [적용된 스타일] 글자: {}%, 줄간격: {}%, 문단간격: {}%",
        config.calibre.font_size_pct,
        config.calibre.line_spacing_pct,
        config.calibre.paragraph_spacing_pct
    );
    if !config.calibre.custom_css.trim().is_empty() {
        style_msg.push_str(" | 추가 CSS 적용됨");
    }
    let _ = tx.send(WorkerEvent::Log(LogLevel::Info, style_msg));

    let mut converted_count = 0usize;

    for kfx_path in kfx_files {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let stem = kfx_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("book")
            .to_string();

        let output_file = if config.rename_output_to_title {
            let preferred_title = book_by_folder
                .get(&stem)
                .and_then(|b| {
                    b.translated_title
                        .as_deref()
                        .filter(|s| !s.trim().is_empty())
                        .or(b.original_title.as_deref().filter(|s| !s.trim().is_empty()))
                })
                .unwrap_or(&stem);
            unique_output_path(&target_dir, preferred_title, &fmt)
        } else {
            target_dir.join(format!("{stem}.{fmt}"))
        };

        let _ = tx.send(WorkerEvent::Log(
            LogLevel::Info,
            format!(
                "백그라운드 변환 중: {} -> {}",
                kfx_path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or(&stem),
                output_file
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or(&fmt)
            ),
        ));

        let args = build_calibre_args(&config.calibre, &kfx_path, &output_file);
        let mut cmd = Command::new(&ebook_convert_path);
        cmd.args(&args)
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);

        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                let _ = tx.send(WorkerEvent::Log(
                    LogLevel::Error,
                    format!("[오류] Calibre 실행 실패: {e}"),
                ));
                continue;
            }
        };

        let stderr_handle = child.stderr.take().map(|mut stderr| {
            tokio::spawn(async move {
                let mut buf = Vec::new();
                let _ = stderr.read_to_end(&mut buf).await;
                String::from_utf8_lossy(&buf).trim().to_string()
            })
        });

        let start = Instant::now();
        let timeout = Duration::from_secs(600);
        let mut timed_out = false;
        let mut status_ok = false;

        loop {
            if cancel.load(Ordering::Relaxed) {
                let _ = child.kill().await;
                break;
            }
            if start.elapsed() > timeout {
                timed_out = true;
                let _ = child.kill().await;
                let _ = tx.send(WorkerEvent::Log(
                    LogLevel::Error,
                    format!("[오류] 변환 시간 초과 (10분). 강제 종료됨: {stem}"),
                ));
                break;
            }
            match child.try_wait() {
                Ok(Some(st)) => {
                    status_ok = st.success();
                    break;
                }
                Ok(None) => tokio::time::sleep(Duration::from_millis(150)).await,
                Err(_) => break,
            }
        }

        let err_msg = if let Some(h) = stderr_handle {
            h.await.unwrap_or_default()
        } else {
            String::new()
        };

        if status_ok && output_file.is_file() {
            converted_count += 1;
            let _ = tx.send(WorkerEvent::Log(
                LogLevel::Success,
                format!(
                    " ├─ [완료] {}",
                    output_file
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("")
                ),
            ));
        } else if !timed_out && !cancel.load(Ordering::Relaxed) {
            let _ = tx.send(WorkerEvent::Log(
                LogLevel::Warning,
                format!("[경고] 변환 실패 ({stem}): {err_msg}"),
            ));
        }
    }

    let _ = tx.send(WorkerEvent::ConversionFinished {
        converted: converted_count > 0,
        converted_count,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sanitize_windows_filename() {
        assert_eq!(
            sanitize_windows_filename("廃墟めぐり: 1/2? <Test>*"),
            "廃墟めぐり_ 1_2_ _Test__"
        );
        assert_eq!(sanitize_windows_filename("..."), "untitled");
    }

    #[test]
    fn test_build_calibre_args() {
        let cfg = CalibreConfig {
            format: "epub".to_string(),
            remove_spacing: true,
            remove_margins: true,
            force_horizontal: true,
            remove_ruby: true,
            font_size_pct: 125,
            line_spacing_pct: 150,
            paragraph_spacing_pct: 200,
            custom_css: "p { color: #222; }".to_string(),
        };
        let args = build_calibre_args(&cfg, Path::new("in.kfx-zip"), Path::new("out.epub"));
        assert!(args.contains(&"--remove-paragraph-spacing".to_string()));
        assert!(args.contains(&"--margin-top".to_string()));
        assert!(args.contains(&"--base-font-size".to_string()));
        assert!(args.contains(&"15".to_string()));
        let extra_idx = args.iter().position(|a| a == "--extra-css").unwrap();
        let css = &args[extra_idx + 1];
        assert!(css.contains("rt, rp { display: none"));
        assert!(css.contains("writing-mode: horizontal-tb"));
        assert!(css.contains("line-height: 1.50"));
        assert!(css.contains("margin-bottom: 2.00em"));
        assert!(css.contains("p { color: #222; }"));
    }
}
