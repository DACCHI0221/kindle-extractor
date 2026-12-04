use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const APP_TITLE: &str = "킨들 추출";
pub const GITHUB_REPO: &str = "DACCHI0221/kindle-extractor";
pub const MODELS_PRIMARY_REPO: &str = "DACCHI0221/epub-translator";
pub const DEDRM_SOURCE_URL: &str = "https://github.com/Satsuoni/DeDRM_tools";
pub const UPDATE_EXIT_CODE: i32 = 42;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ModelItem {
    pub id: String,
    pub label: String,
    pub enabled: bool,
    pub is_custom: bool,
}

impl Default for ModelItem {
    fn default() -> Self {
        Self {
            id: String::new(),
            label: String::new(),
            enabled: true,
            is_custom: false,
        }
    }
}

impl ModelItem {
    pub fn custom_default(id: &str) -> Self {
        let trimmed = id.trim().to_string();
        Self {
            id: trimmed.clone(),
            label: trimmed,
            enabled: true,
            is_custom: true,
        }
    }
}

pub fn default_model_items() -> Vec<ModelItem> {
    vec![
        ModelItem {
            id: "gemini-3.5-flash-lite".to_string(),
            label: "Gemini 3.5 Flash-Lite".to_string(),
            enabled: true,
            is_custom: false,
        },
        ModelItem {
            id: "gemini-3.1-flash-lite".to_string(),
            label: "Gemini 3.1 Flash-Lite".to_string(),
            enabled: true,
            is_custom: false,
        },
        ModelItem {
            id: "gemini-3.8-flash".to_string(),
            label: "Gemini 3.8 Flash".to_string(),
            enabled: true,
            is_custom: false,
        },
        ModelItem {
            id: "gemini-2.5-flash".to_string(),
            label: "Gemini 2.5 Flash".to_string(),
            enabled: true,
            is_custom: false,
        },
    ]
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CalibreConfig {
    pub format: String,
    pub remove_spacing: bool,
    pub remove_margins: bool,
    pub force_horizontal: bool,
    pub remove_ruby: bool,
    pub font_size_pct: u32,
    pub line_spacing_pct: u32,
    pub paragraph_spacing_pct: u32,
    pub custom_css: String,
}

impl Default for CalibreConfig {
    fn default() -> Self {
        Self {
            format: "변환X".to_string(),
            remove_spacing: false,
            remove_margins: false,
            force_horizontal: false,
            remove_ruby: false,
            font_size_pct: 100,
            line_spacing_pct: 100,
            paragraph_spacing_pct: 100,
            custom_css: String::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub kindle_folder: String,
    pub kindle_version: String,
    pub api_keys: Vec<String>,
    pub verified_keys: HashMap<String, bool>,
    pub model_items: Vec<ModelItem>,
    pub models_custom_override: bool,
    pub auto_translate: bool,
    pub batch_size: usize,
    pub keep_existing_target_files: bool,
    pub rename_output_to_title: bool,
    pub show_log_panel: bool,
    pub calibre: CalibreConfig,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            kindle_folder: String::new(),
            kindle_version: String::new(),
            api_keys: Vec::new(),
            verified_keys: HashMap::new(),
            model_items: default_model_items(),
            models_custom_override: false,
            auto_translate: true,
            batch_size: 20,
            keep_existing_target_files: false,
            rename_output_to_title: false,
            show_log_panel: true,
            calibre: CalibreConfig::default(),
        }
    }
}

impl AppConfig {
    pub fn active_models(&self) -> Vec<String> {
        let enabled: Vec<String> = self
            .model_items
            .iter()
            .filter(|m| m.enabled && !m.id.trim().is_empty())
            .map(|m| m.id.trim().to_string())
            .collect();
        if !enabled.is_empty() {
            enabled
        } else {
            self.model_items
                .iter()
                .filter(|m| !m.id.trim().is_empty())
                .map(|m| m.id.trim().to_string())
                .collect()
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BookEntry {
    pub asin: String,
    pub folder_name: String,
    pub path: PathBuf,
    pub original_title: Option<String>,
    pub translated_title: Option<String>,
    pub is_translated: bool,
    pub mtime_secs: i64,
    pub selected: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TitleCacheEntry {
    pub original: Option<String>,
    pub translated: Option<String>,
    pub is_translated: bool,
}

pub type TitleCache = HashMap<String, TitleCacheEntry>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteEngineInfo {
    pub filename: String,
    pub version_label: String,
    pub download_url: String,
    pub size: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseInfo {
    pub tag_name: String,
    pub name: String,
    pub body: String,
    pub published_at: String,
    pub html_url: String,
    pub exe_download_url: Option<String>,
    pub sha256_url: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogLevel {
    Info,
    Success,
    Warning,
    Error,
    Debug,
}

#[derive(Debug, Clone)]
pub struct LogEntry {
    pub time: String,
    pub level: LogLevel,
    pub message: String,
}

#[derive(Debug)]
pub enum WorkerEvent {
    Log(LogLevel, String),

    // Scan & metadata
    ScanFinished(Vec<BookEntry>),
    BookTitleUpdated {
        asin: String,
        original_title: Option<String>,
        translated_title: Option<String>,
        is_translated: bool,
    },
    AmazonScrapeFinished,
    AutoTranslatorIdle,

    // Single retranslation
    RetranslateFinished {
        asin: String,
        result: Result<String, String>,
    },

    // Extraction & Calibre conversion
    ExtractionFinished {
        success: bool,
        extracted_count: usize,
        skipped_existing: usize,
    },
    ConversionFinished {
        converted: bool,
        converted_count: usize,
    },

    // Image extraction
    ImageExtractProgress {
        current: usize,
        total: usize,
    },
    ImageExtractFinished {
        total_images: usize,
        cancelled: bool,
    },

    // API key & models
    ApiKeyVerified {
        key: String,
        result: Result<(), String>,
    },
    ApiKeyVerificationDone,
    RemoteModelsFetched(Result<Vec<ModelItem>, String>),

    // Updater & remote engines
    ReleasesFetched(Result<(bool, Vec<ReleaseInfo>), String>),
    UpdateDownloadProgress(f32),
    UpdateDownloadFinished(Result<PathBuf, String>),
    RemoteEnginesFetched(Result<Vec<RemoteEngineInfo>, String>),
    EnginesSynced(Result<Vec<String>, String>),
}
