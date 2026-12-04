use crate::ai::gemini::{
    build_http_client, retranslate_single_title, run_auto_translator, verify_api_key,
};
use crate::config::{
    dedrm_dir, ensure_runtime_dirs, images_folder_dir, load_config, logs_dir,
    sanitize_log_line_for_file, save_config, target_folder_dir, update_title_cache_entries,
};
use crate::images::extractor::extract_images_batch;
use crate::kindle::amazon::run_amazon_title_scraper;
use crate::kindle::calibre::{detect_calibre_convert, run_calibre_conversion};
use crate::kindle::detect::{
    detect_kindle_folder, get_exe_path_by_version, is_ms_store_kindle_path,
    manage_supported_versions, version_sort_key,
};
use crate::kindle::extractor::run_extraction;
use crate::kindle::scanner::scan_kindle_books;
use crate::models::{
    AppConfig, BookEntry, LogEntry, LogLevel, ReleaseInfo, RemoteEngineInfo, WorkerEvent,
    APP_TITLE, APP_VERSION,
};
use crate::ui::clipboard::read_clipboard_file_paths;
use crate::ui::theme::{
    action_button, ease_out_cubic, font_medium, icon_button, install_fonts_and_theme, lerp_color,
    nav_item, paint_svg_in_rect, singleline_input, status_dot_label, ButtonVariant, IconKind,
    ACCENT, ACCENT_SOFT, BG_BASE, BG_CARD, BG_CHROME, BG_RAISED, BORDER_STRONG, CONTROL_HEIGHT,
    ERROR, HAIRLINE_SOLID, RADIUS_CARD, RADIUS_CONTROL, RADIUS_PILL, SUCCESS, TEXT_MUTED,
    TEXT_PRIMARY, TEXT_SECONDARY, WARNING,
};
use crate::ui::views::changelog::{render_changelog_view, ChangelogAction, ChangelogViewState};
use crate::ui::views::extract::{
    render_extract_view, ExtractAction, ExtractViewState, SortColumn,
};
use crate::ui::views::guide::{render_guide_view, GuideAction};
use crate::ui::views::images::{render_images_view, ImagesAction, ImagesViewState};
use crate::ui::views::settings::{
    render_settings_view, SettingsAction, SettingsSubTab, SettingsViewState,
};
#[cfg(windows)]
use crate::ui::win_drop::install_win32_file_drop;
use crate::ui::win_drop::collect_supported_image_source_files;
use crate::updater::{
    apply_staged_update_and_exit, download_missing_engines, download_update, fetch_releases,
    fetch_remote_engines, fetch_remote_models, find_missing_remote_engines,
    merge_remote_model_items, restart_app_and_exit,
};
use chrono::Local;
use egui::{
    Color32, CornerRadius, CursorIcon, Frame, Id, Key, Margin, OpenUrl, Pos2, Rect, RichText,
    ScrollArea, Sense, Stroke, Vec2, ViewportCommand,
};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Instant;
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};
use tokio::sync::Notify;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MainView {
    Extract,
    Images,
    Settings,
    Changelog,
    Guide,
}

struct ManualEditModal {
    asin: String,
    original_title: String,
    translated_input: String,
}

pub struct KindleExtractorApp {
    rt: tokio::runtime::Runtime,
    tx: UnboundedSender<WorkerEvent>,
    rx: UnboundedReceiver<WorkerEvent>,

    config: AppConfig,
    shared_config: Arc<RwLock<AppConfig>>,
    supported_versions: Vec<String>,
    calibre_detected: Option<(PathBuf, &'static str)>,

    active_tab: MainView,
    settings_sub_tab: SettingsSubTab,
    tab_changed_at: Option<Instant>,
    log_open_on_extract: bool,
    log_open_on_other: bool,

    // Logs
    logs: Vec<LogEntry>,
    log_row_heights: Vec<f32>,
    log_wrap_width_px: u32,
    log_file_path: PathBuf,
    log_sel_anchor: Option<(usize, usize)>,
    log_sel_head: Option<(usize, usize)>,
    log_selecting: bool,
    log_in_private_key_block: bool,

    // Extract view state
    books: Vec<BookEntry>,
    selected_for_conversion: Vec<BookEntry>,
    search_query: String,
    sort_col: SortColumn,
    sort_asc: bool,
    is_scanning: bool,
    is_extracting: bool,
    is_converting: bool,
    extract_cancel: Option<Arc<AtomicBool>>,
    meta_cancel: Option<Arc<AtomicBool>>,
    translate_notify: Option<Arc<Notify>>,
    manual_edit: Option<ManualEditModal>,

    // Images view state
    image_queue: Vec<PathBuf>,
    image_selected_idx: Option<usize>,
    is_extracting_images: bool,
    image_progress: f32,
    image_cancel: Option<Arc<AtomicBool>>,
    win_dropped_files: Arc<Mutex<Vec<PathBuf>>>,
    win_drop_installed: bool,

    // Settings UI state
    new_api_key_input: String,
    show_api_keys: bool,
    dragging_model_idx: Option<usize>,
    new_model_input: String,
    is_verifying_keys: bool,
    is_syncing_models: bool,
    models_sync_force_reset: bool,
    models_sync_status: Option<Result<String, String>>,

    // Updater & Remote Engines
    is_checking_update: bool,
    has_checked_update: bool,
    is_downloading_update: bool,
    download_progress: f32,
    update_ready_to_apply: bool,
    latest_is_newer: bool,
    banner_dismissed: bool,
    releases: Vec<ReleaseInfo>,
    update_error: Option<String>,

    remote_engines: Vec<RemoteEngineInfo>,
    engine_banner_dismissed: bool,
    is_checking_engines: bool,
    is_syncing_engines: bool,
    engines_error: Option<String>,

    startup_triggered: bool,

    // Modals
    close_confirm_open: bool,
    notice_modal: Option<(String, String)>,
}

impl KindleExtractorApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        install_fonts_and_theme(&cc.egui_ctx);
        ensure_runtime_dirs();

        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("tokio runtime");
        let (tx, rx) = unbounded_channel();

        let mut config = load_config();
        let supported_versions = manage_supported_versions();
        if (config.kindle_version.trim().is_empty()
            || !supported_versions.contains(&config.kindle_version))
            && !supported_versions.is_empty()
        {
            config.kindle_version = supported_versions[0].clone();
            let _ = save_config(&config);
        }

        let log_open_on_extract = config.show_log_panel;
        let shared_config = Arc::new(RwLock::new(config.clone()));
        let calibre_detected = detect_calibre_convert();
        let log_file_path = logs_dir().join(format!(
            "kindle_log_{}.txt",
            Local::now().format("%Y%m%d_%H%M%S")
        ));

        let win_dropped_files = Arc::new(Mutex::new(Vec::new()));
        #[cfg(windows)]
        let win_drop_installed =
            install_win32_file_drop(cc, cc.egui_ctx.clone(), win_dropped_files.clone());
        #[cfg(not(windows))]
        let win_drop_installed = false;

        Self {
            rt,
            tx,
            rx,
            config,
            shared_config,
            supported_versions,
            calibre_detected,
            active_tab: MainView::Extract,
            settings_sub_tab: SettingsSubTab::GeneralAndAi,
            tab_changed_at: None,
            log_open_on_extract,
            log_open_on_other: false,
            logs: Vec::new(),
            log_row_heights: Vec::new(),
            log_wrap_width_px: 0,
            log_file_path,
            log_sel_anchor: None,
            log_sel_head: None,
            log_selecting: false,
            log_in_private_key_block: false,
            books: Vec::new(),
            selected_for_conversion: Vec::new(),
            search_query: String::new(),
            sort_col: SortColumn::Mtime,
            sort_asc: false,
            is_scanning: false,
            is_extracting: false,
            is_converting: false,
            extract_cancel: None,
            meta_cancel: None,
            translate_notify: None,
            manual_edit: None,
            image_queue: Vec::new(),
            image_selected_idx: None,
            is_extracting_images: false,
            image_progress: 0.0,
            image_cancel: None,
            win_dropped_files,
            win_drop_installed,
            new_api_key_input: String::new(),
            show_api_keys: false,
            dragging_model_idx: None,
            new_model_input: String::new(),
            is_verifying_keys: false,
            is_syncing_models: false,
            models_sync_force_reset: false,
            models_sync_status: None,
            is_checking_update: false,
            has_checked_update: false,
            is_downloading_update: false,
            download_progress: 0.0,
            update_ready_to_apply: false,
            latest_is_newer: false,
            banner_dismissed: false,
            releases: Vec::new(),
            update_error: None,
            remote_engines: Vec::new(),
            engine_banner_dismissed: false,
            is_checking_engines: false,
            is_syncing_engines: false,
            engines_error: None,
            startup_triggered: false,
            close_confirm_open: false,
            notice_modal: None,
        }
    }

    fn persist_config(&mut self) {
        if let Ok(mut g) = self.shared_config.write() {
            *g = self.config.clone();
        }
        if let Err(e) = save_config(&self.config) {
            self.push_log(LogLevel::Warning, format!("설정 저장 실패: {e}"));
        }
    }

    fn push_log(&mut self, level: LogLevel, message: String) {
        let now = Local::now().format("%H:%M:%S").to_string();
        let entry = LogEntry {
            time: now.clone(),
            level,
            message: message.clone(),
        };
        self.logs.push(entry);
        if self.logs.len() > 2500 {
            let overflow = self.logs.len() - 2500;
            self.logs.drain(0..overflow);
            if overflow <= self.log_row_heights.len() {
                self.log_row_heights.drain(0..overflow);
            } else {
                self.log_row_heights.clear();
            }
            self.log_sel_anchor = None;
            self.log_sel_head = None;
        }

        if let Some(parent) = self.log_file_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(mut f) = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.log_file_path)
        {
            let sanitized =
                sanitize_log_line_for_file(&message, &mut self.log_in_private_key_block);
            let _ = writeln!(f, "[{now}] {sanitized}");
        }
    }

    fn switch_tab(&mut self, tab: MainView) {
        if self.active_tab != tab {
            self.active_tab = tab;
            self.tab_changed_at = Some(Instant::now());
        }
    }

    fn open_folder_in_explorer(&mut self, path: &Path) {
        if let Err(e) = fs::create_dir_all(path) {
            self.push_log(LogLevel::Error, format!("폴더 생성 실패: {e}"));
            return;
        }
        #[cfg(windows)]
        {
            let _ = std::process::Command::new("explorer").arg(path).spawn();
        }
        #[cfg(not(windows))]
        {
            let _ = path;
        }
    }

    fn run_startup_sequence(&mut self, ctx: &egui::Context) {
        self.push_log(
            LogLevel::Info,
            format!("{APP_TITLE} v{APP_VERSION} 시작됨"),
        );

        self.refresh_local_engines();
        self.check_updates(ctx);
        self.check_remote_engines(ctx);
        self.sync_remote_models(ctx, true);

        let detected = detect_kindle_folder();
        let saved = self.config.kindle_folder.trim().to_string();
        if let Some(det_path) = detected {
            let det_str = det_path.to_string_lossy().to_string();
            if det_str != saved {
                self.config.kindle_folder = det_str.clone();
                if saved.is_empty() {
                    self.push_log(
                        LogLevel::Success,
                        format!("[자동 감지 성공] 킨들 폴더: {det_str}"),
                    );
                } else {
                    self.push_log(
                        LogLevel::Info,
                        "[안내] 킨들 폴더 경로가 변경되어 자동 갱신되었습니다.".to_string(),
                    );
                }
                self.persist_config();
            }
        } else if saved.is_empty() || !Path::new(&saved).is_dir() {
            self.push_log(
                LogLevel::Warning,
                "[자동 감지 실패] 킨들 폴더를 찾지 못했습니다. [환경 설정]에서 직접 지정해주세요."
                    .to_string(),
            );
            self.switch_tab(MainView::Settings);
        }

        if !self.config.kindle_folder.trim().is_empty()
            && Path::new(&self.config.kindle_folder).is_dir()
        {
            if is_ms_store_kindle_path(&self.config.kindle_folder) {
                self.push_log(
                    LogLevel::Info,
                    "[안내] Microsoft Store 킨들 환경이 감지되었습니다.".to_string(),
                );
            }
            self.start_scan(ctx);
        }
    }

    fn missing_remote_engines(&self) -> Vec<&RemoteEngineInfo> {
        find_missing_remote_engines(&self.remote_engines, &self.supported_versions)
    }

    fn refresh_local_engines(&mut self) {
        self.supported_versions = manage_supported_versions();
        if !self.supported_versions.is_empty()
            && !self.supported_versions.contains(&self.config.kindle_version)
        {
            self.config.kindle_version = self.supported_versions[0].clone();
            self.persist_config();
        }
        if let Some(exe) = get_exe_path_by_version(&self.config.kindle_version) {
            if exe.is_file() {
                let name = exe
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("engine.exe");
                self.push_log(
                    LogLevel::Info,
                    format!(
                        "[초기화] 로컬 실행 엔진 확인 완료: {name} ({})",
                        self.config.kindle_version
                    ),
                );
            }
        } else if self.supported_versions.is_empty() {
            self.push_log(
                LogLevel::Warning,
                "[초기화 경고] 'dedrm_exe' 폴더에 실행 엔진(.exe)이 없습니다. [업데이트] 또는 [환경 설정]에서 GitHub 동기화를 실행하세요."
                    .to_string(),
            );
        }
    }

    fn stop_metadata_workers(&mut self) {
        if let Some(c) = self.meta_cancel.take() {
            c.store(true, Ordering::Relaxed);
        }
        if let Some(n) = self.translate_notify.take() {
            n.notify_waiters();
        }
    }

    fn start_scan(&mut self, ctx: &egui::Context) {
        if self.is_scanning || self.is_extracting || self.is_converting {
            return;
        }
        let folder = self.config.kindle_folder.trim().to_string();
        if folder.is_empty() || !Path::new(&folder).is_dir() {
            self.notice_modal = Some((
                "경로 오류".to_string(),
                "유효한 Kindle Content 폴더를 먼저 설정하세요.".to_string(),
            ));
            return;
        }

        self.stop_metadata_workers();
        self.is_scanning = true;
        self.books.clear();
        self.push_log(LogLevel::Info, "도서 목록 스캔 시작...".to_string());

        let tx = self.tx.clone();
        let egui_ctx = ctx.clone();
        let path = PathBuf::from(folder);

        self.rt.spawn(async move {
            let tx_scan = tx.clone();
            let res = tokio::task::spawn_blocking(move || scan_kindle_books(&path, Some(&tx_scan)))
                .await
                .unwrap_or_else(|e| Err(format!("스캔 스레드 오류: {e}")));
            match res {
                Ok(books) => {
                    let _ = tx.send(WorkerEvent::ScanFinished(books));
                }
                Err(e) => {
                    let _ = tx.send(WorkerEvent::Log(LogLevel::Error, format!("[오류] {e}")));
                    let _ = tx.send(WorkerEvent::ScanFinished(Vec::new()));
                }
            }
            egui_ctx.request_repaint();
        });
    }

    fn start_metadata_workers(&mut self, ctx: &egui::Context) {
        self.stop_metadata_workers();
        if self.books.is_empty() {
            return;
        }

        let cancel = Arc::new(AtomicBool::new(false));
        let notify = Arc::new(Notify::new());
        let scraper_done = Arc::new(AtomicBool::new(false));
        self.meta_cancel = Some(cancel.clone());
        self.translate_notify = Some(notify.clone());

        // 1. Amazon scraper
        let books_a = self.books.clone();
        let tx_a = self.tx.clone();
        let cancel_a = cancel.clone();
        let notify_a = notify.clone();
        let scraper_done_a = scraper_done.clone();
        let ctx_a = ctx.clone();
        self.rt.spawn(async move {
            run_amazon_title_scraper(books_a, tx_a, cancel_a, notify_a.clone()).await;
            scraper_done_a.store(true, Ordering::Relaxed);
            notify_a.notify_one();
            ctx_a.request_repaint();
        });

        // 2. Batched Gemini translator
        let shared_cfg = self.shared_config.clone();
        let books_b = self.books.clone();
        let tx_b = self.tx.clone();
        let ctx_b = ctx.clone();
        if self.config.api_keys.is_empty() {
            self.push_log(
                LogLevel::Info,
                "[안내] 현재 API 키가 없습니다. [환경 설정]에서 키를 등록하면 배치 번역이 자동으로 시작됩니다."
                    .to_string(),
            );
        }
        self.rt.spawn(async move {
            run_auto_translator(shared_cfg, books_b, tx_b, cancel, notify, scraper_done).await;
            ctx_b.request_repaint();
        });
    }

    fn start_extraction(&mut self, ctx: &egui::Context) {
        if self.is_extracting || self.is_converting {
            return;
        }
        let selected: Vec<BookEntry> = self.books.iter().filter(|b| b.selected).cloned().collect();
        if selected.is_empty() {
            self.notice_modal = Some((
                "알림".to_string(),
                "추출할 책을 체크해주세요.".to_string(),
            ));
            return;
        }

        self.is_extracting = true;
        self.selected_for_conversion = selected.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        self.extract_cancel = Some(cancel.clone());
        self.push_log(LogLevel::Info, format!("{}권 추출 시작.", selected.len()));

        let cfg = self.config.clone();
        let tx = self.tx.clone();
        let egui_ctx = ctx.clone();
        self.rt.spawn(async move {
            run_extraction(cfg, selected, tx, cancel).await;
            egui_ctx.request_repaint();
        });
    }

    fn start_calibre_conversion(&mut self, ctx: &egui::Context) {
        self.is_converting = true;
        let cancel = Arc::new(AtomicBool::new(false));
        self.extract_cancel = Some(cancel.clone());
        let cfg = self.config.clone();
        let books = self.selected_for_conversion.clone();
        let tx = self.tx.clone();
        let egui_ctx = ctx.clone();
        self.rt.spawn(async move {
            run_calibre_conversion(cfg, books, tx, cancel).await;
            egui_ctx.request_repaint();
        });
    }

    fn add_image_files(&mut self, paths: Vec<PathBuf>) {
        let candidates = collect_supported_image_source_files(&paths);
        let mut added = 0usize;
        for p in candidates {
            if !self.image_queue.contains(&p) {
                self.image_queue.push(p);
                added += 1;
            }
        }
        if added > 0 {
            self.push_log(
                LogLevel::Info,
                format!("{added}개의 파일이 이미지 추출 목록에 추가되었습니다."),
            );
        } else if !paths.is_empty() {
            self.push_log(
                LogLevel::Info,
                "추가할 수 있는 새 PDF/DOCX 파일이 없습니다 (이미 등록되었거나 미지원 형식)."
                    .to_string(),
            );
        }
    }

    fn start_image_extraction(&mut self, ctx: &egui::Context) {
        if self.is_extracting_images || self.image_queue.is_empty() {
            return;
        }
        self.is_extracting_images = true;
        self.image_progress = 0.0;
        let cancel = Arc::new(AtomicBool::new(false));
        self.image_cancel = Some(cancel.clone());
        let files = self.image_queue.clone();
        let out_dir = images_folder_dir();
        self.push_log(
            LogLevel::Info,
            format!("이미지 추출 시작 (총 {}개 파일)", files.len()),
        );

        let tx = self.tx.clone();
        let egui_ctx = ctx.clone();
        self.rt.spawn(async move {
            extract_images_batch(files, out_dir, tx, cancel).await;
            egui_ctx.request_repaint();
        });
    }

    fn verify_api_keys(&mut self, ctx: &egui::Context) {
        if self.is_verifying_keys || self.config.api_keys.is_empty() {
            return;
        }
        self.is_verifying_keys = true;
        let keys = self.config.api_keys.clone();
        let tx = self.tx.clone();
        let egui_ctx = ctx.clone();

        self.rt.spawn(async move {
            match build_http_client() {
                Ok(client) => {
                    for key in keys {
                        let res = verify_api_key(&client, &key).await;
                        let _ = tx.send(WorkerEvent::ApiKeyVerified { key, result: res });
                        egui_ctx.request_repaint();
                    }
                }
                Err(e) => {
                    let _ = tx.send(WorkerEvent::Log(LogLevel::Error, e));
                }
            }
            let _ = tx.send(WorkerEvent::Log(
                LogLevel::Info,
                "API 키 유효성 검사가 완료되었습니다.".to_string(),
            ));
            let _ = tx.send(WorkerEvent::ApiKeyVerificationDone);
            egui_ctx.request_repaint();
        });
    }

    fn sync_remote_models(&mut self, ctx: &egui::Context, silent: bool) {
        if self.is_syncing_models {
            return;
        }
        self.is_syncing_models = true;
        self.models_sync_force_reset = !silent;
        if !silent {
            self.models_sync_status = None;
        }
        let tx = self.tx.clone();
        let egui_ctx = ctx.clone();
        self.rt.spawn(async move {
            let res = fetch_remote_models().await;
            let _ = tx.send(WorkerEvent::RemoteModelsFetched(res));
            egui_ctx.request_repaint();
        });
    }

    fn check_updates(&mut self, ctx: &egui::Context) {
        if self.is_checking_update {
            return;
        }
        self.is_checking_update = true;
        self.update_error = None;
        let tx = self.tx.clone();
        let egui_ctx = ctx.clone();
        self.rt.spawn(async move {
            let res = fetch_releases().await;
            let _ = tx.send(WorkerEvent::ReleasesFetched(res));
            egui_ctx.request_repaint();
        });
    }

    fn start_update_download(&mut self, ctx: &egui::Context) {
        if self.is_downloading_update {
            return;
        }
        let Some(latest) = self.releases.first() else {
            return;
        };
        let Some(exe_url) = latest.exe_download_url.clone() else {
            self.update_error = Some("최신 릴리즈에 실행 파일(.exe)이 없습니다.".to_string());
            return;
        };
        let sha_url = latest.sha256_url.clone();
        self.is_downloading_update = true;
        self.download_progress = 0.0;
        self.update_error = None;

        let tx = self.tx.clone();
        let egui_ctx = ctx.clone();
        self.rt.spawn(async move {
            let tx_prog = tx.clone();
            let ctx_prog = egui_ctx.clone();
            let res = download_update(&exe_url, sha_url.as_deref(), move |p| {
                let _ = tx_prog.send(WorkerEvent::UpdateDownloadProgress(p));
                ctx_prog.request_repaint();
            })
            .await;
            let _ = tx.send(WorkerEvent::UpdateDownloadFinished(res));
            egui_ctx.request_repaint();
        });
    }

    fn check_remote_engines(&mut self, ctx: &egui::Context) {
        if self.is_checking_engines {
            return;
        }
        self.is_checking_engines = true;
        self.engines_error = None;
        self.engine_banner_dismissed = false;
        let tx = self.tx.clone();
        let egui_ctx = ctx.clone();
        self.rt.spawn(async move {
            let res = fetch_remote_engines().await;
            let _ = tx.send(WorkerEvent::RemoteEnginesFetched(res));
            egui_ctx.request_repaint();
        });
    }

    fn sync_missing_engines(&mut self, ctx: &egui::Context) {
        if self.is_syncing_engines {
            return;
        }
        self.is_syncing_engines = true;
        self.engines_error = None;
        let existing_remote = self.remote_engines.clone();
        let tx = self.tx.clone();
        let egui_ctx = ctx.clone();
        self.rt.spawn(async move {
            let engines = if existing_remote.is_empty() {
                match fetch_remote_engines().await {
                    Ok(list) => list,
                    Err(e) => {
                        let _ = tx.send(WorkerEvent::EnginesSynced(Err(e)));
                        egui_ctx.request_repaint();
                        return;
                    }
                }
            } else {
                existing_remote
            };
            download_missing_engines(engines, tx).await;
            egui_ctx.request_repaint();
        });
    }

    fn poll_events(&mut self, ctx: &egui::Context) {
        let mut drained = Vec::new();
        while let Ok(ev) = self.rx.try_recv() {
            drained.push(ev);
        }

        for ev in drained {
            match ev {
                WorkerEvent::Log(lvl, msg) => {
                    self.push_log(lvl, msg);
                }
                WorkerEvent::ScanFinished(books) => {
                    self.is_scanning = false;
                    let cnt = books.len();
                    self.books = books;
                    self.push_log(LogLevel::Success, format!("목록 구성 완료 ({cnt}권)"));
                    self.start_metadata_workers(ctx);
                }
                WorkerEvent::BookTitleUpdated {
                    asin,
                    original_title,
                    translated_title,
                    is_translated,
                } => {
                    for book in &mut self.books {
                        if book.asin == asin {
                            if let Some(orig) = &original_title {
                                book.original_title = Some(orig.clone());
                            }
                            if let Some(trans) = &translated_title {
                                book.translated_title = Some(trans.clone());
                            }
                            book.is_translated = is_translated;
                            break;
                        }
                    }
                }
                WorkerEvent::AmazonScrapeFinished | WorkerEvent::AutoTranslatorIdle => {}
                WorkerEvent::RetranslateFinished { asin, result } => match result {
                    Ok(new_title) => {
                        for book in &mut self.books {
                            if book.asin == asin {
                                book.translated_title = Some(new_title.clone());
                                book.is_translated = true;
                                break;
                            }
                        }
                    }
                    Err(e) => {
                        self.push_log(LogLevel::Error, format!("재번역 실패 ({asin}): {e}"));
                    }
                },
                WorkerEvent::ExtractionFinished {
                    success,
                    extracted_count,
                    skipped_existing,
                } => {
                    self.is_extracting = false;
                    self.extract_cancel = None;
                    if success {
                        let fmt = self.config.calibre.format.trim().to_string();
                        if fmt != "변환X" && !fmt.is_empty() {
                            self.push_log(
                                LogLevel::Info,
                                format!(
                                    "추출 완료 (신규 {extracted_count}권, 기존 스킵 {skipped_existing}권). Calibre 파일 변환을 백그라운드에서 시작합니다..."
                                ),
                            );
                            self.start_calibre_conversion(ctx);
                        } else {
                            let target = target_folder_dir();
                            self.notice_modal = Some((
                                "성공".to_string(),
                                format!(
                                    "추출 작업이 완료되었습니다. (신규 {extracted_count}권, 기존 {skipped_existing}권)\n저장 경로: {}",
                                    target.display()
                                ),
                            ));
                            self.open_folder_in_explorer(&target);
                        }
                    } else {
                        self.notice_modal = Some((
                            "실패".to_string(),
                            "추출 작업 중 오류가 발생했거나 중단되었습니다.".to_string(),
                        ));
                    }
                }
                WorkerEvent::ConversionFinished {
                    converted,
                    converted_count,
                } => {
                    self.is_converting = false;
                    self.extract_cancel = None;
                    let target = target_folder_dir();
                    if converted {
                        self.push_log(
                            LogLevel::Success,
                            format!("Calibre 변환 완료 ({converted_count}권)"),
                        );
                        self.notice_modal = Some((
                            "성공".to_string(),
                            format!(
                                "추출 및 변환이 완료되었습니다. ({converted_count}권)\n저장 경로: {}",
                                target.display()
                            ),
                        ));
                    } else {
                        self.notice_modal = Some((
                            "완료".to_string(),
                            format!("추출이 완료되었습니다.\n저장 경로: {}", target.display()),
                        ));
                    }
                    self.open_folder_in_explorer(&target);
                }
                WorkerEvent::ImageExtractProgress { current, total } => {
                    if total > 0 {
                        self.image_progress = (current as f32 / total as f32).clamp(0.0, 1.0);
                    }
                }
                WorkerEvent::ImageExtractFinished {
                    total_images,
                    cancelled,
                } => {
                    self.is_extracting_images = false;
                    self.image_cancel = None;
                    self.image_progress = if cancelled { 0.0 } else { 1.0 };
                    let out = images_folder_dir();
                    if !cancelled {
                        self.push_log(
                            LogLevel::Success,
                            format!("이미지 추출 전체 완료 (총 {total_images}장)"),
                        );
                        self.open_folder_in_explorer(&out);
                    }
                }
                WorkerEvent::ApiKeyVerified { key, result } => match result {
                    Ok(()) => {
                        self.config.verified_keys.insert(key, true);
                        self.persist_config();
                        if let Some(n) = &self.translate_notify {
                            n.notify_one();
                        }
                    }
                    Err(e) => {
                        self.config.verified_keys.insert(key, false);
                        self.persist_config();
                        self.push_log(LogLevel::Error, format!("API 키 검증 실패: {e}"));
                    }
                },
                WorkerEvent::ApiKeyVerificationDone => {
                    self.is_verifying_keys = false;
                }
                WorkerEvent::RemoteModelsFetched(res) => {
                    self.is_syncing_models = false;
                    let force_reset =
                        self.models_sync_force_reset || !self.config.models_custom_override;
                    self.models_sync_force_reset = false;
                    match res {
                        Ok(items) => {
                            let merged = merge_remote_model_items(
                                &self.config.model_items,
                                items,
                                force_reset,
                            );
                            if force_reset {
                                self.config.models_custom_override = false;
                            }
                            let active_cnt = merged.iter().filter(|m| m.enabled).count();
                            self.config.model_items = merged;
                            self.persist_config();
                            self.models_sync_status =
                                Some(Ok(format!("GitHub 동기화 ({active_cnt}개 활성)")));
                        }
                        Err(e) => {
                            self.models_sync_status = Some(Err(e));
                        }
                    }
                }
                WorkerEvent::ReleasesFetched(res) => {
                    self.is_checking_update = false;
                    self.has_checked_update = true;
                    match res {
                        Ok((newer, releases)) => {
                            self.latest_is_newer = newer;
                            self.releases = releases;
                            if newer {
                                self.push_log(
                                    LogLevel::Info,
                                    "새로운 앱 업데이트가 감지되었습니다.".to_string(),
                                );
                            }
                        }
                        Err(e) => {
                            self.update_error = Some(e);
                        }
                    }
                }
                WorkerEvent::UpdateDownloadProgress(p) => {
                    self.download_progress = p;
                }
                WorkerEvent::UpdateDownloadFinished(res) => {
                    self.is_downloading_update = false;
                    match res {
                        Ok(_) => {
                            self.update_ready_to_apply = true;
                            self.download_progress = 1.0;
                            if self.is_busy() || self.is_syncing_engines {
                                self.push_log(
                                    LogLevel::Success,
                                    "업데이트 다운로드 및 검증 완료. 진행 중인 작업이 끝나면 [재실행하여 적용]을 눌러주세요."
                                        .to_string(),
                                );
                            } else {
                                self.push_log(
                                    LogLevel::Success,
                                    "업데이트 다운로드 및 검증 완료. 새 버전 적용을 위해 재시작합니다..."
                                        .to_string(),
                                );
                                self.stop_metadata_workers();
                                self.persist_config();
                                apply_staged_update_and_exit();
                            }
                        }
                        Err(e) => {
                            self.update_error = Some(e.clone());
                            self.push_log(LogLevel::Error, format!("업데이트 실패: {e}"));
                        }
                    }
                }
                WorkerEvent::RemoteEnginesFetched(res) => {
                    self.is_checking_engines = false;
                    match res {
                        Ok(list) => {
                            self.remote_engines = list;
                            let missing = self.missing_remote_engines().len();
                            if missing > 0 {
                                self.push_log(
                                    LogLevel::Info,
                                    format!(
                                        "[안내] 새 DeDRM 엔진 {missing}개가 있습니다. 상단 배너 또는 [업데이트] 탭에서 받을 수 있습니다."
                                    ),
                                );
                            }
                        }
                        Err(e) => {
                            self.engines_error = Some(e);
                        }
                    }
                }
                WorkerEvent::EnginesSynced(res) => {
                    self.is_syncing_engines = false;
                    match res {
                        Ok(downloaded) => {
                            self.refresh_local_engines();
                            if downloaded.is_empty() {
                                self.push_log(
                                    LogLevel::Info,
                                    "모든 원격 DeDRM 엔진이 이미 최신 상태입니다.".to_string(),
                                );
                            } else {
                                self.push_log(
                                    LogLevel::Success,
                                    format!("신규 DeDRM 엔진 {}개 설치 완료", downloaded.len()),
                                );
                                if let Some(newest) = self.supported_versions.first().cloned() {
                                    if version_sort_key(&newest)
                                        > version_sort_key(&self.config.kindle_version)
                                    {
                                        self.config.kindle_version = newest.clone();
                                        self.persist_config();
                                        self.push_log(
                                            LogLevel::Info,
                                            format!(
                                                "선택된 DeDRM 엔진을 최신 버전({newest})으로 전환했습니다."
                                            ),
                                        );
                                    }
                                }
                                if self.is_busy() || self.is_downloading_update {
                                    self.push_log(
                                        LogLevel::Info,
                                        "진행 중인 작업이 끝난 뒤 프로그램을 재시작하면 새 엔진이 완전히 반영됩니다."
                                            .to_string(),
                                    );
                                } else {
                                    self.push_log(
                                        LogLevel::Info,
                                        "새 엔진 적용을 위해 프로그램을 재시작합니다...".to_string(),
                                    );
                                    self.stop_metadata_workers();
                                    self.persist_config();
                                    if self.update_ready_to_apply {
                                        apply_staged_update_and_exit();
                                    } else {
                                        restart_app_and_exit();
                                    }
                                }
                            }
                        }
                        Err(e) => {
                            self.engines_error = Some(e.clone());
                            self.push_log(LogLevel::Error, format!("엔진 동기화 실패: {e}"));
                        }
                    }
                }
            }
        }
    }

    fn is_log_visible(&self) -> bool {
        match self.active_tab {
            MainView::Extract => self.log_open_on_extract,
            _ => self.log_open_on_other,
        }
    }

    fn toggle_log_panel(&mut self) {
        match self.active_tab {
            MainView::Extract => {
                self.log_open_on_extract = !self.log_open_on_extract;
                self.config.show_log_panel = self.log_open_on_extract;
                self.persist_config();
            }
            _ => {
                self.log_open_on_other = !self.log_open_on_other;
            }
        }
    }

    fn is_busy(&self) -> bool {
        self.is_extracting || self.is_converting || self.is_extracting_images
    }

    fn handle_close_request(&mut self, ctx: &egui::Context) {
        if self.is_busy() {
            self.close_confirm_open = true;
        } else {
            self.stop_metadata_workers();
            self.persist_config();
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
    }

    fn draw_title_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("custom_title_bar")
            .exact_height(46.0)
            .frame(
                Frame::new()
                    .fill(BG_CHROME)
                    .stroke(Stroke::new(1.0_f32, HAIRLINE_SOLID))
                    .inner_margin(Margin::symmetric(14, 6)),
            )
            .show(ctx, |ui| {
                // Drag window from empty title bar space
                let title_rect = ui.max_rect();
                let drag_resp = ui.interact(title_rect, Id::new("titlebar_drag"), Sense::drag());
                if drag_resp.drag_started() {
                    ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                }

                ui.horizontal(|ui| {
                    ui.set_height(32.0);
                    let (icon_r, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
                    paint_svg_in_rect(ui, icon_r, IconKind::BookMark, 18.0, ACCENT);
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(APP_TITLE)
                            .font(font_medium(15.0))
                            .color(TEXT_PRIMARY),
                    );
                    Frame::new()
                        .fill(BG_RAISED)
                        .stroke(Stroke::new(1.0_f32, HAIRLINE_SOLID))
                        .corner_radius(CornerRadius::same(RADIUS_PILL))
                        .inner_margin(Margin::symmetric(6, 2))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(format!("v{APP_VERSION}"))
                                    .monospace()
                                    .size(11.0)
                                    .color(TEXT_MUTED),
                            );
                        });

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if icon_button(
                            ui,
                            "tb_close",
                            true,
                            IconKind::Close,
                            Vec2::splat(30.0),
                            "닫기",
                        )
                        .clicked()
                        {
                            self.handle_close_request(ctx);
                        }
                        if icon_button(
                            ui,
                            "tb_min",
                            true,
                            IconKind::Minimize,
                            Vec2::splat(30.0),
                            "최소화",
                        )
                        .clicked()
                        {
                            ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
                        }
                        let log_vis = self.is_log_visible();
                        if icon_button(
                            ui,
                            "tb_log_toggle",
                            true,
                            IconKind::Terminal,
                            Vec2::splat(30.0),
                            if log_vis { "로그 숨기기" } else { "로그 보기" },
                        )
                        .clicked()
                        {
                            self.toggle_log_panel();
                        }

                        ui.add_space(4.0);
                        if action_button(
                            ui,
                            "tb_open_images",
                            true,
                            ButtonVariant::Ghost,
                            "images",
                        )
                        .on_hover_text("images 폴더 열기")
                        .clicked()
                        {
                            let p = images_folder_dir();
                            self.open_folder_in_explorer(&p);
                        }
                        if action_button(
                            ui,
                            "tb_open_target",
                            true,
                            ButtonVariant::Ghost,
                            "target_folder",
                        )
                        .on_hover_text("target_folder 열기")
                        .clicked()
                        {
                            let p = target_folder_dir();
                            self.open_folder_in_explorer(&p);
                        }

                        ui.add_space(6.0);
                        let combo_label = if self.config.kindle_version.is_empty() {
                            "엔진 없음".to_string()
                        } else {
                            self.config.kindle_version.clone()
                        };
                        let locked = self.is_extracting || self.is_converting;
                        ui.add_enabled_ui(!locked, |ui| {
                            egui::ComboBox::from_id_salt("tb_kindle_ver_combo")
                                .selected_text(combo_label)
                                .width(126.0)
                                .show_ui(ui, |ui| {
                                    for ver in self.supported_versions.clone() {
                                        if ui
                                            .selectable_value(
                                                &mut self.config.kindle_version,
                                                ver.clone(),
                                                ver.clone(),
                                            )
                                            .changed()
                                        {
                                            self.push_log(
                                                LogLevel::Info,
                                                format!("엔진 버전 설정: {ver}"),
                                            );
                                            self.persist_config();
                                        }
                                    }
                                });
                        });
                        ui.label(RichText::new("엔진:").size(12.0).color(TEXT_SECONDARY));
                    });
                });
            });
    }

    fn draw_sidebar(&mut self, ctx: &egui::Context) {
        egui::SidePanel::left("nav_sidebar")
            .exact_width(176.0)
            .resizable(false)
            .frame(
                Frame::new()
                    .fill(BG_CHROME)
                    .stroke(Stroke::new(1.0_f32, HAIRLINE_SOLID))
                    .inner_margin(Margin::symmetric(10, 14)),
            )
            .show(ctx, |ui| {
                let has_update_dot = self.latest_is_newer
                    || self.update_ready_to_apply
                    || !self.missing_remote_engines().is_empty();
                let items = [
                    (MainView::Extract, "킨들 추출", false),
                    (MainView::Images, "이미지 추출", false),
                    (MainView::Settings, "환경 설정", false),
                    (MainView::Changelog, "업데이트", has_update_dot),
                    (MainView::Guide, "사용 가이드", false),
                ];

                for (tab, label, dot) in items {
                    let (resp, _) = nav_item(
                        ui,
                        label,
                        label,
                        self.active_tab == tab,
                        true,
                        dot,
                    );
                    if resp.clicked() {
                        self.switch_tab(tab);
                    }
                    ui.add_space(2.0);
                }

                ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                    ui.add_space(4.0);
                    let status_txt = if self.is_extracting {
                        ("추출 중", ACCENT)
                    } else if self.is_converting {
                        ("변환 중", ACCENT)
                    } else if self.is_extracting_images {
                        ("이미지 추출 중", ACCENT)
                    } else if !self.config.api_keys.is_empty() && self.config.auto_translate {
                        ("배치 번역 대기", SUCCESS)
                    } else {
                        ("준비됨", TEXT_MUTED)
                    };
                    status_dot_label(ui, status_txt.0, status_txt.1, TEXT_SECONDARY);
                });
            });
    }

    fn draw_log_drawer(&mut self, ctx: &egui::Context) {
        if !self.is_log_visible() {
            return;
        }
        egui::SidePanel::right("log_drawer")
            .exact_width(330.0)
            .resizable(false)
            .frame(
                Frame::new()
                    .fill(BG_CHROME)
                    .stroke(Stroke::new(1.0_f32, HAIRLINE_SOLID))
                    .inner_margin(Margin::same(12)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("실행 로그")
                            .font(font_medium(13.5))
                            .color(TEXT_PRIMARY),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if icon_button(
                            ui,
                            "log_clear",
                            !self.logs.is_empty(),
                            IconKind::Trash,
                            Vec2::splat(26.0),
                            "로그 지우기",
                        )
                        .clicked()
                        {
                            self.logs.clear();
                            self.log_row_heights.clear();
                            self.log_sel_anchor = None;
                            self.log_sel_head = None;
                        }
                        if icon_button(
                            ui,
                            "log_copy_all",
                            !self.logs.is_empty(),
                            IconKind::Copy,
                            Vec2::splat(26.0),
                            "전체 로그 복사",
                        )
                        .clicked()
                        {
                            let all: String = self
                                .logs
                                .iter()
                                .map(|e| format!("[{}] {}", e.time, e.message))
                                .collect::<Vec<_>>()
                                .join("\n");
                            ctx.copy_text(all);
                        }
                    });
                });
                ui.add_space(8.0);

                let avail_h = ui.available_height().max(120.0);
                Frame::new()
                    .fill(BG_BASE)
                    .stroke(Stroke::new(1.0_f32, HAIRLINE_SOLID))
                    .corner_radius(CornerRadius::same(RADIUS_CONTROL))
                    .inner_margin(Margin::same(8))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ScrollArea::vertical()
                            .id_salt("log_drawer_scroll")
                            .max_height((avail_h - 16.0).max(80.0))
                            .stick_to_bottom(true)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                self.render_selectable_logs(ctx, ui);
                            });
                    });
            });
    }

    fn render_selectable_logs(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        let wrap_w = ui.available_width().max(100.0);
        let wrap_px = wrap_w.round() as u32;
        if self.log_wrap_width_px != wrap_px {
            self.log_wrap_width_px = wrap_px;
            self.log_row_heights.clear();
        }

        let font = egui::FontId::monospace(11.5);
        ui.spacing_mut().item_spacing.y = 0.0;
        if self.log_row_heights.len() != self.logs.len() {
            let start_idx = self.log_row_heights.len();
            for entry in &self.logs[start_idx..] {
                let text = format!("[{}] {}", entry.time, entry.message);
                let g = ui.painter().layout(text, font.clone(), TEXT_SECONDARY, wrap_w);
                self.log_row_heights.push(g.size().y + 3.0);
            }
        }

        let mut offsets = Vec::with_capacity(self.logs.len() + 1);
        let mut acc = 0.0_f32;
        offsets.push(0.0_f32);
        for &h in &self.log_row_heights {
            acc += h;
            offsets.push(acc);
        }

        let clip_rect = ui.clip_rect();
        let top_local = (clip_rect.top() - ui.cursor().top() - 40.0).max(0.0);
        let bot_local = (clip_rect.bottom() - ui.cursor().top() + 40.0).max(top_local);

        let first_vis = offsets.partition_point(|&off| off < top_local).saturating_sub(1);
        let last_vis_excl = offsets.partition_point(|&off| off <= bot_local).min(self.logs.len());

        let top_skip = offsets[first_vis];
        if top_skip > 0.0 {
            ui.allocate_exact_size(Vec2::new(wrap_w, top_skip), Sense::hover());
        }

        let mut vis_galleys: Vec<(usize, Rect, std::sync::Arc<egui::Galley>, Color32)> =
            Vec::new();
        for idx in first_vis..last_vis_excl {
            let entry = &self.logs[idx];
            let color = match entry.level {
                LogLevel::Info => TEXT_SECONDARY,
                LogLevel::Success => SUCCESS,
                LogLevel::Warning => WARNING,
                LogLevel::Error => ERROR,
                LogLevel::Debug => TEXT_MUTED,
            };
            let text = format!("[{}] {}", entry.time, entry.message);
            let galley = ui.painter().layout(text, font.clone(), color, wrap_w);
            let row_h = self.log_row_heights[idx];
            let (rect, _) = ui.allocate_exact_size(Vec2::new(wrap_w, row_h), Sense::hover());
            if ui.is_rect_visible(rect) {
                vis_galleys.push((idx, rect, galley, color));
            }
        }

        let bottom_skip = (acc - offsets[last_vis_excl]).max(0.0);
        if bottom_skip > 0.0 {
            ui.allocate_exact_size(Vec2::new(wrap_w, bottom_skip), Sense::hover());
        }
        let pointer_pos = ctx.input(|i| i.pointer.interact_pos());
        let primary_pressed = ctx.input(|i| i.pointer.primary_pressed());
        let primary_down = ctx.input(|i| i.pointer.primary_down());

        if primary_pressed {
            if let Some(pp) = pointer_pos {
                if clip_rect.contains(pp) {
                    self.log_selecting = true;
                } else {
                    self.log_selecting = false;
                }
            }
        }
        if !primary_down {
            self.log_selecting = false;
        }

        if self.log_selecting && !vis_galleys.is_empty() {
            if let Some(pp) = pointer_pos {
                let hit = vis_galleys
                    .iter()
                    .find(|(_, r, _, _)| pp.y >= r.top() && pp.y <= r.bottom());
                let pos = if let Some((idx, r, g, _)) = hit {
                    let ch = g.cursor_from_pos(pp - r.min).ccursor.index;
                    (*idx, ch)
                } else if pp.y < vis_galleys[0].1.top() {
                    (vis_galleys[0].0, 0)
                } else {
                    let last = vis_galleys.last().unwrap();
                    (last.0, last.2.text().chars().count())
                };
                if primary_pressed {
                    self.log_sel_anchor = Some(pos);
                }
                self.log_sel_head = Some(pos);
            }
        }

        let sel_ordered = match (self.log_sel_anchor, self.log_sel_head) {
            (Some(a), Some(b)) if a != b => {
                if a <= b { Some((a, b)) } else { Some((b, a)) }
            }
            _ => None,
        };
        let sel_fill = Color32::from_rgba_unmultiplied(0xD4, 0x9B, 0x54, 70);

        for (idx, rect, galley, color) in vis_galleys {
            if let Some(((s_idx, s_ch), (e_idx, e_ch))) = sel_ordered {
                if idx >= s_idx && idx <= e_idx {
                    let line_len = galley.text().chars().count();
                    let c0 = if idx == s_idx { s_ch } else { 0 };
                    let c1 = if idx == e_idx { e_ch } else { line_len };
                    if c0 < c1 {
                        let mut row_c0 = 0usize;
                        for row in &galley.rows {
                            let r_len =
                                row.glyphs.len() + usize::from(row.ends_with_newline);
                            let row_c1 = row_c0 + r_len;
                            let ov0 = c0.max(row_c0);
                            let ov1 = c1.min(row_c1);
                            if ov0 < ov1 {
                                let x0 = if ov0 <= row_c0 {
                                    row.rect.left()
                                } else {
                                    galley
                                        .pos_from_ccursor(egui::text::CCursor::new(ov0))
                                        .left()
                                };
                                let x1 = if ov1 >= row_c1 {
                                    row.rect.right()
                                } else {
                                    galley
                                        .pos_from_ccursor(egui::text::CCursor::new(ov1))
                                        .left()
                                };
                                let hi_rect = Rect::from_min_max(
                                    rect.min + Vec2::new(x0, row.rect.top()),
                                    rect.min + Vec2::new(x1.max(x0), row.rect.bottom()),
                                );
                                ui.painter()
                                    .rect_filled(hi_rect, CornerRadius::same(2), sel_fill);
                            }
                            row_c0 = row_c1;
                        }
                    }
                }
            }
            ui.painter().galley(rect.min, galley, color);
        }

        if let (Some(a), Some(b)) = (self.log_sel_anchor, self.log_sel_head) {
            if a != b && !ctx.wants_keyboard_input() {
                let copy_req = ctx.input(|i| {
                    i.events.iter().any(|e| matches!(e, egui::Event::Copy))
                        || (i.modifiers.command && i.key_pressed(Key::C))
                });
                if copy_req {
                    let (start, end) = if a <= b { (a, b) } else { (b, a) };
                    let mut out = Vec::new();
                    for idx in start.0..=end.0.min(self.logs.len().saturating_sub(1)) {
                        let line = format!("[{}] {}", self.logs[idx].time, self.logs[idx].message);
                        let chars: Vec<char> = line.chars().collect();
                        let c0 = if idx == start.0 {
                            start.1.min(chars.len())
                        } else {
                            0
                        };
                        let c1 = if idx == end.0 {
                            end.1.min(chars.len())
                        } else {
                            chars.len()
                        };
                        if c0 <= c1 {
                            out.push(chars[c0..c1].iter().collect::<String>());
                        }
                    }
                    let txt = out.join("\n");
                    if !txt.is_empty() {
                        ctx.copy_text(txt);
                    }
                }
            }
        }
    }

    fn draw_modals(&mut self, ctx: &egui::Context) {
        let esc_pressed = ctx.input(|i| i.key_pressed(Key::Escape));

        // Manual Title Edit Modal
        if let Some(mut modal) = self.manual_edit.take() {
            let mut keep_open = !esc_pressed;
            let mut save_clicked = false;
            egui::Window::new("제목 직접 수정")
                .collapsible(false)
                .resizable(false)
                .auto_sized()
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .frame(
                    Frame::new()
                        .fill(BG_CARD)
                        .stroke(Stroke::new(1.0_f32, BORDER_STRONG))
                        .corner_radius(CornerRadius::same(RADIUS_CARD))
                        .inner_margin(Margin::same(16)),
                )
                .show(ctx, |ui| {
                    ui.set_min_width(440.0);
                    ui.set_max_width(480.0);
                    ui.label(
                        RichText::new("원제")
                            .font(font_medium(12.5))
                            .color(ACCENT),
                    );
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        let w = (ui.available_width() - 124.0).max(200.0);
                        let mut ro = modal.original_title.clone();
                        singleline_input(ui, false, &mut ro, "", w);
                        if action_button(
                            ui,
                            "me_copy",
                            !modal.original_title.is_empty(),
                            ButtonVariant::Secondary,
                            "복사",
                        )
                        .clicked()
                        {
                            ctx.copy_text(modal.original_title.clone());
                        }
                        if action_button(
                            ui,
                            "me_papago",
                            !modal.original_title.is_empty(),
                            ButtonVariant::Secondary,
                            "파파고",
                        )
                        .clicked()
                        {
                            let encoded = urlencoding::encode(&modal.original_title);
                            let url = format!(
                                "https://papago.naver.com/?sk=ja&tk=ko&hn=0&st={encoded}"
                            );
                            ctx.open_url(OpenUrl::new_tab(&url));
                        }
                    });

                    ui.add_space(10.0);
                    ui.label(
                        RichText::new("번역 제목")
                            .font(font_medium(12.5))
                            .color(ACCENT),
                    );
                    ui.add_space(4.0);
                    let resp = singleline_input(
                        ui,
                        true,
                        &mut modal.translated_input,
                        "번역할 제목을 입력하세요",
                        ui.available_width(),
                    );
                    if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        save_clicked = true;
                    }

                    ui.add_space(14.0);
                    ui.horizontal(|ui| {
                        ui.set_height(CONTROL_HEIGHT);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if action_button(ui, "me_cancel", true, ButtonVariant::Ghost, "취소")
                                .clicked()
                            {
                                keep_open = false;
                            }
                            if action_button(
                                ui,
                                "me_save",
                                !modal.translated_input.trim().is_empty(),
                                ButtonVariant::Primary,
                                "저장",
                            )
                            .clicked()
                            {
                                save_clicked = true;
                            }
                        });
                    });
                });

            if save_clicked {
                let new_title = modal.translated_input.trim().to_string();
                if !new_title.is_empty() {
                    let asin = modal.asin.clone();
                    for b in &mut self.books {
                        if b.asin == asin {
                            b.translated_title = Some(new_title.clone());
                            b.is_translated = true;
                            break;
                        }
                    }
                    let _ = update_title_cache_entries(|c| {
                        let e = c.entry(asin.clone()).or_default();
                        e.translated = Some(new_title.clone());
                        e.is_translated = true;
                    });
                    self.push_log(
                        LogLevel::Info,
                        format!("[수정] 사용자가 제목을 변경했습니다: {new_title}"),
                    );
                }
                keep_open = false;
            }
            if keep_open {
                self.manual_edit = Some(modal);
            }
        }

        // Notice modal (compact auto-sized, matching rust_app)
        if let Some((title, msg)) = self.notice_modal.clone() {
            let mut close = esc_pressed;
            egui::Window::new(&title)
                .collapsible(false)
                .resizable(false)
                .auto_sized()
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .frame(
                    Frame::new()
                        .fill(BG_CARD)
                        .stroke(Stroke::new(1.0_f32, BORDER_STRONG))
                        .corner_radius(CornerRadius::same(RADIUS_CARD))
                        .inner_margin(Margin::same(16)),
                )
                .show(ctx, |ui| {
                    ui.set_min_width(280.0);
                    ui.set_max_width(380.0);
                    ui.add(egui::Label::new(RichText::new(&msg).size(12.5).color(TEXT_PRIMARY)).wrap());
                    ui.add_space(14.0);
                    ui.horizontal(|ui| {
                        ui.set_height(CONTROL_HEIGHT);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if action_button(ui, "notice_ok", true, ButtonVariant::Primary, "확인")
                                .clicked()
                            {
                                close = true;
                            }
                        });
                    });
                });
            if close {
                self.notice_modal = None;
            }
        }

        // Close confirm modal (compact auto-sized, matching rust_app)
        if self.close_confirm_open {
            let mut close_dialog = esc_pressed;
            egui::Window::new("종료 확인")
                .collapsible(false)
                .resizable(false)
                .auto_sized()
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .frame(
                    Frame::new()
                        .fill(BG_CARD)
                        .stroke(Stroke::new(1.0_f32, BORDER_STRONG))
                        .corner_radius(CornerRadius::same(RADIUS_CARD))
                        .inner_margin(Margin::same(16)),
                )
                .show(ctx, |ui| {
                    ui.set_min_width(290.0);
                    ui.set_max_width(360.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new("진행 중인 작업이 있습니다. 중단하고 종료할까요?")
                                .size(12.5)
                                .color(TEXT_PRIMARY),
                        )
                        .wrap(),
                    );
                    ui.add_space(14.0);
                    ui.horizontal(|ui| {
                        ui.set_height(CONTROL_HEIGHT);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if action_button(
                                ui,
                                "cls_force",
                                true,
                                ButtonVariant::Danger,
                                "종료",
                            )
                            .clicked()
                            {
                                if let Some(c) = &self.extract_cancel {
                                    c.store(true, Ordering::Relaxed);
                                }
                                if let Some(c) = &self.image_cancel {
                                    c.store(true, Ordering::Relaxed);
                                }
                                self.stop_metadata_workers();
                                self.persist_config();
                                close_dialog = true;
                                ctx.send_viewport_cmd(ViewportCommand::Close);
                            }
                            if action_button(
                                ui,
                                "cls_cancel",
                                true,
                                ButtonVariant::Secondary,
                                "취소",
                            )
                            .clicked()
                            {
                                close_dialog = true;
                            }
                        });
                    });
                });
            if close_dialog {
                self.close_confirm_open = false;
            }
        }
    }
}

impl eframe::App for KindleExtractorApp {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        #[cfg(windows)]
        if !self.win_drop_installed {
            self.win_drop_installed =
                install_win32_file_drop(frame, ctx.clone(), self.win_dropped_files.clone());
        }
        #[cfg(not(windows))]
        let _ = frame;

        if !self.startup_triggered {
            self.startup_triggered = true;
            self.run_startup_sequence(ctx);
        }

        self.poll_events(ctx);

        if ctx.input(|i| i.viewport().close_requested()) && self.is_busy() {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.close_confirm_open = true;
        }

        // Handle dropped files on Images tab (Win32 WM_DROPFILES + winit fallback)
        let hovered_files = ctx.input(|i| !i.raw.hovered_files.is_empty());
        let mut dropped_paths: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|df| df.path.clone())
                .collect()
        });
        if let Ok(mut queue) = self.win_dropped_files.lock() {
            if !queue.is_empty() {
                dropped_paths.extend(queue.drain(..));
            }
        }
        if !dropped_paths.is_empty() {
            self.add_image_files(dropped_paths);
            if self.active_tab != MainView::Images {
                self.switch_tab(MainView::Images);
            }
        }

        // Keep UI refreshing during active background work
        if self.is_busy()
            || self.is_scanning
            || self.is_downloading_update
            || self.is_syncing_engines
            || self.is_verifying_keys
        {
            ctx.request_repaint_after(std::time::Duration::from_millis(80));
        }

        self.draw_title_bar(ctx);
        self.draw_sidebar(ctx);
        self.draw_log_drawer(ctx);

        egui::CentralPanel::default()
            .frame(Frame::new().fill(BG_BASE).inner_margin(Margin::same(20)))
            .show(ctx, |ui| {
                if let Some(t0) = self.tab_changed_at {
                    let elapsed = t0.elapsed().as_secs_f32();
                    if elapsed < 0.12 {
                        let pad = (1.0 - ease_out_cubic(elapsed / 0.12)) * 6.0;
                        ui.add_space(pad);
                        ctx.request_repaint();
                    } else {
                        self.tab_changed_at = None;
                    }
                }

                // Update notification banner
                if (self.latest_is_newer || self.update_ready_to_apply) && !self.banner_dismissed {
                    let latest_tag = self
                        .releases
                        .first()
                        .map(|r| r.tag_name.clone())
                        .unwrap_or_else(|| "새 버전".to_string());
                    Frame::new()
                        .fill(ACCENT_SOFT)
                        .stroke(Stroke::new(1.0_f32, HAIRLINE_SOLID))
                        .corner_radius(CornerRadius::same(RADIUS_CONTROL))
                        .inner_margin(Margin::symmetric(12, 8))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                status_dot_label(
                                    ui,
                                    &format!("새 버전 {latest_tag} 이 출시되었습니다"),
                                    ACCENT,
                                    TEXT_PRIMARY,
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if action_button(
                                            ui,
                                            "bn_close",
                                            true,
                                            ButtonVariant::Ghost,
                                            "닫기",
                                        )
                                        .clicked()
                                        {
                                            self.banner_dismissed = true;
                                        }
                                        if self.update_ready_to_apply {
                                            if action_button(
                                                ui,
                                                "bn_apply",
                                                true,
                                                ButtonVariant::Primary,
                                                "재실행하여 적용",
                                            )
                                            .clicked()
                                            {
                                                apply_staged_update_and_exit();
                                            }
                                        } else if action_button(
                                            ui,
                                            "bn_dl",
                                            !self.is_downloading_update,
                                            ButtonVariant::Primary,
                                            if self.is_downloading_update {
                                                "다운로드 중..."
                                            } else {
                                                "업데이트"
                                            },
                                        )
                                        .clicked()
                                        {
                                            self.start_update_download(ctx);
                                        }
                                        if action_button(
                                            ui,
                                            "bn_log",
                                            true,
                                            ButtonVariant::Secondary,
                                            "변경 내역",
                                        )
                                        .clicked()
                                        {
                                            self.switch_tab(MainView::Changelog);
                                        }
                                    },
                                );
                            });
                        });
                    ui.add_space(10.0);
                }

                // Remote DeDRM engine notification banner
                let (missing_engine_count, latest_missing_label) = {
                    let missing = self.missing_remote_engines();
                    let label = missing
                        .first()
                        .map(|e| e.version_label.clone())
                        .unwrap_or_default();
                    (missing.len(), label)
                };
                if missing_engine_count > 0 && !self.engine_banner_dismissed {
                    let msg = if missing_engine_count == 1 {
                        format!("새 DeDRM 엔진 {latest_missing_label} 을 받을 수 있습니다")
                    } else {
                        format!(
                            "새 DeDRM 엔진 {missing_engine_count}개 ({latest_missing_label} 외)를 받을 수 있습니다"
                        )
                    };
                    Frame::new()
                        .fill(ACCENT_SOFT)
                        .stroke(Stroke::new(1.0_f32, HAIRLINE_SOLID))
                        .corner_radius(CornerRadius::same(RADIUS_CONTROL))
                        .inner_margin(Margin::symmetric(12, 8))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                status_dot_label(ui, &msg, ACCENT, TEXT_PRIMARY);
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if action_button(
                                            ui,
                                            "eng_bn_close",
                                            true,
                                            ButtonVariant::Ghost,
                                            "닫기",
                                        )
                                        .clicked()
                                        {
                                            self.engine_banner_dismissed = true;
                                        }
                                        if action_button(
                                            ui,
                                            "eng_bn_sync",
                                            !self.is_syncing_engines && !self.is_checking_engines,
                                            ButtonVariant::Primary,
                                            if self.is_syncing_engines {
                                                "다운로드 중..."
                                            } else {
                                                "지금 받기"
                                            },
                                        )
                                        .clicked()
                                        {
                                            self.sync_missing_engines(ctx);
                                        }
                                        if self.active_tab != MainView::Changelog
                                            && action_button(
                                                ui,
                                                "eng_bn_detail",
                                                true,
                                                ButtonVariant::Secondary,
                                                "상세 보기",
                                            )
                                            .clicked()
                                        {
                                            self.switch_tab(MainView::Changelog);
                                        }
                                    },
                                );
                            });
                        });
                    ui.add_space(10.0);
                }

                match self.active_tab {
                    MainView::Extract => {
                        let has_kindle_folder = !self.config.kindle_folder.trim().is_empty()
                            && Path::new(&self.config.kindle_folder).is_dir();
                        let actions = render_extract_view(
                            ui,
                            ExtractViewState {
                                books: &mut self.books,
                                search_query: &mut self.search_query,
                                sort_col: &mut self.sort_col,
                                sort_asc: &mut self.sort_asc,
                                has_kindle_folder,
                                is_scanning: self.is_scanning,
                                is_extracting: self.is_extracting,
                                is_converting: self.is_converting,
                                auto_translate: self.config.auto_translate,
                                has_api_key: !self.config.api_keys.is_empty(),
                            },
                        );
                        for act in actions {
                            match act {
                                ExtractAction::ScanBooks => self.start_scan(ctx),
                                ExtractAction::StartExtraction => self.start_extraction(ctx),
                                ExtractAction::CancelExtraction => {
                                    if let Some(c) = &self.extract_cancel {
                                        c.store(true, Ordering::Relaxed);
                                    }
                                    self.push_log(
                                        LogLevel::Warning,
                                        "추출 중단 요청됨...".to_string(),
                                    );
                                }
                                ExtractAction::ToggleAutoTranslate => {
                                    self.config.auto_translate = !self.config.auto_translate;
                                    self.persist_config();
                                    let st = if self.config.auto_translate { "ON" } else { "OFF" };
                                    self.push_log(
                                        LogLevel::Info,
                                        format!("자동 번역 기능이 {st} 되었습니다."),
                                    );
                                    if self.config.auto_translate {
                                        if let Some(n) = &self.translate_notify {
                                            n.notify_one();
                                        }
                                    }
                                }
                                ExtractAction::OpenManualEdit(asin) => {
                                    if let Some(book) = self.books.iter().find(|b| b.asin == asin) {
                                        self.manual_edit = Some(ManualEditModal {
                                            asin: asin.clone(),
                                            original_title: book
                                                .original_title
                                                .clone()
                                                .unwrap_or_default(),
                                            translated_input: book
                                                .translated_title
                                                .clone()
                                                .unwrap_or_default(),
                                        });
                                    }
                                }
                                ExtractAction::OpenAmazon(asin) => {
                                    let url = format!("https://www.amazon.co.jp/dp/{asin}");
                                    ctx.open_url(OpenUrl::new_tab(&url));
                                    self.push_log(
                                        LogLevel::Info,
                                        format!("브라우저에서 열기: {url}"),
                                    );
                                }
                                ExtractAction::RetranslateBook(asin) => {
                                    if self.config.api_keys.is_empty() {
                                        self.push_log(
                                            LogLevel::Error,
                                            "[오류] API 키가 없습니다. [환경 설정]에서 등록해주세요."
                                                .to_string(),
                                        );
                                    } else if let Some(book) =
                                        self.books.iter().find(|b| b.asin == asin)
                                    {
                                        let query = book
                                            .original_title
                                            .clone()
                                            .filter(|s| !s.trim().is_empty())
                                            .unwrap_or_else(|| asin.clone());
                                        let cfg = self.config.clone();
                                        let tx = self.tx.clone();
                                        let egui_ctx = ctx.clone();
                                        self.rt.spawn(async move {
                                            retranslate_single_title(cfg, asin, query, tx).await;
                                            egui_ctx.request_repaint();
                                        });
                                    }
                                }
                                ExtractAction::CopyOriginalTitle(orig) => {
                                    ctx.copy_text(orig);
                                }
                            }
                        }
                    }
                    MainView::Images => {
                        let actions = render_images_view(
                            ui,
                            ImagesViewState {
                                file_queue: &mut self.image_queue,
                                selected_idx: &mut self.image_selected_idx,
                                is_extracting: self.is_extracting_images,
                                progress: self.image_progress,
                                is_dragging_file: hovered_files,
                            },
                        );
                        for act in actions {
                            match act {
                                ImagesAction::AddFilesDialog => {
                                    if let Some(files) = rfd::FileDialog::new()
                                        .add_filter("Documents", &["pdf", "docx"])
                                        .pick_files()
                                    {
                                        self.add_image_files(files);
                                    }
                                }
                                ImagesAction::PasteClipboardFiles => {
                                    let files = read_clipboard_file_paths();
                                    if files.is_empty() {
                                        self.push_log(
                                            LogLevel::Info,
                                            "클립보드에 복사된 PDF/DOCX 파일이 없습니다."
                                                .to_string(),
                                        );
                                    } else {
                                        self.add_image_files(files);
                                    }
                                }
                                ImagesAction::StartExtraction => {
                                    self.start_image_extraction(ctx);
                                }
                                ImagesAction::CancelExtraction => {
                                    if let Some(c) = &self.image_cancel {
                                        c.store(true, Ordering::Relaxed);
                                    }
                                    self.push_log(
                                        LogLevel::Warning,
                                        "이미지 추출 중단 요청됨...".to_string(),
                                    );
                                }
                                ImagesAction::OpenImagesFolder => {
                                    let p = images_folder_dir();
                                    self.open_folder_in_explorer(&p);
                                }
                            }
                        }
                    }
                    MainView::Settings => {
                        ScrollArea::vertical()
                            .id_salt("settings_page_scroll")
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                let actions = render_settings_view(
                                    ui,
                                    SettingsViewState {
                                        config: &mut self.config,
                                        sub_tab: &mut self.settings_sub_tab,
                                        new_api_key_input: &mut self.new_api_key_input,
                                        show_api_keys: &mut self.show_api_keys,
                                        dragging_model_idx: &mut self.dragging_model_idx,
                                        new_model_input: &mut self.new_model_input,
                                        is_verifying_keys: self.is_verifying_keys,
                                        is_syncing_models: self.is_syncing_models,
                                        is_syncing_engines: self.is_syncing_engines,
                                        models_sync_status: &self.models_sync_status,
                                        calibre_detected_path: &self.calibre_detected,
                                        supported_versions: &self.supported_versions,
                                        busy_extracting: self.is_extracting || self.is_converting,
                                    },
                                );
                                for act in actions {
                                    match act {
                                        SettingsAction::ConfigChanged => {
                                            self.persist_config();
                                            if let Some(n) = &self.translate_notify {
                                                n.notify_one();
                                            }
                                        }
                                        SettingsAction::BrowseKindleFolder => {
                                            if let Some(folder) = rfd::FileDialog::new()
                                                .set_title("Kindle Content 폴더 선택")
                                                .pick_folder()
                                            {
                                                self.config.kindle_folder =
                                                    folder.to_string_lossy().to_string();
                                                self.persist_config();
                                                self.push_log(
                                                    LogLevel::Info,
                                                    "Kindle 폴더 경로가 설정되었습니다."
                                                        .to_string(),
                                                );
                                                self.start_scan(ctx);
                                            }
                                        }
                                        SettingsAction::AutoDetectKindleFolder => {
                                            if let Some(folder) = detect_kindle_folder() {
                                                let s = folder.to_string_lossy().to_string();
                                                self.config.kindle_folder = s.clone();
                                                self.persist_config();
                                                self.push_log(
                                                    LogLevel::Success,
                                                    format!("[자동 감지 성공] {s}"),
                                                );
                                                self.start_scan(ctx);
                                            } else {
                                                self.notice_modal = Some((
                                                    "탐색 실패".to_string(),
                                                    "Kindle Content 폴더를 자동으로 찾지 못했습니다.\n[폴더 설정]으로 직접 지정해 주세요."
                                                        .to_string(),
                                                ));
                                            }
                                        }
                                        SettingsAction::OpenDedrmFolder => {
                                            let dir = dedrm_dir();
                                            self.open_folder_in_explorer(&dir);
                                        }
                                        SettingsAction::SyncRemoteEngines => {
                                            self.sync_missing_engines(ctx);
                                        }
                                        SettingsAction::VerifyApiKeys => {
                                            self.verify_api_keys(ctx);
                                        }
                                        SettingsAction::SyncRemoteModels => {
                                            self.sync_remote_models(ctx, false);
                                        }
                                        SettingsAction::RedetectCalibre => {
                                            self.calibre_detected = detect_calibre_convert();
                                        }
                                    }
                                }
                            });
                    }
                    MainView::Changelog => {
                        ScrollArea::vertical()
                            .id_salt("changelog_page_scroll")
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                let actions = render_changelog_view(
                                    ui,
                                    ChangelogViewState {
                                        is_checking: self.is_checking_update,
                                        has_checked: self.has_checked_update,
                                        is_downloading: self.is_downloading_update,
                                        download_progress: self.download_progress,
                                        update_ready_to_apply: self.update_ready_to_apply,
                                        latest_is_newer: self.latest_is_newer,
                                        releases: &self.releases,
                                        error: &self.update_error,
                                        local_engines: &self.supported_versions,
                                        remote_engines: &self.remote_engines,
                                        is_checking_engines: self.is_checking_engines,
                                        is_syncing_engines: self.is_syncing_engines,
                                        engines_error: &self.engines_error,
                                    },
                                );
                                for act in actions {
                                    match act {
                                        ChangelogAction::CheckUpdates => self.check_updates(ctx),
                                        ChangelogAction::DownloadLatestUpdate => {
                                            self.start_update_download(ctx)
                                        }
                                        ChangelogAction::ApplyUpdateNow => {
                                            apply_staged_update_and_exit()
                                        }
                                        ChangelogAction::CheckRemoteEngines => {
                                            self.check_remote_engines(ctx)
                                        }
                                        ChangelogAction::SyncMissingEngines => {
                                            self.sync_missing_engines(ctx)
                                        }
                                    }
                                }
                            });
                    }
                    MainView::Guide => {
                        ScrollArea::vertical()
                            .id_salt("guide_page_scroll")
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                for act in render_guide_view(ui) {
                                    match act {
                                        GuideAction::OpenTargetFolder => {
                                            let p = target_folder_dir();
                                            self.open_folder_in_explorer(&p);
                                        }
                                    }
                                }
                            });
                    }
                }
            });

        self.draw_modals(ctx);
        let _ = (lerp_color, CursorIcon::Default, Pos2::ZERO, CONTROL_HEIGHT);
    }
}
