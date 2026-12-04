use regex::Regex;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

static RE_MS_KINDLE: OnceLock<Regex> = OnceLock::new();
static RE_DIGITS: OnceLock<Regex> = OnceLock::new();

fn re_ms_kindle() -> &'static Regex {
    RE_MS_KINDLE.get_or_init(|| Regex::new(r"(?i)MS_KINDLE_(\d+)\.exe").unwrap())
}

fn re_digits() -> &'static Regex {
    RE_DIGITS.get_or_init(|| Regex::new(r"\d+").unwrap())
}

pub fn is_ms_store_kindle_path(path: &str) -> bool {
    path.contains("AMZNKindle.AmazonKindleReadingApp") || path.contains("LocalState")
}

pub fn detect_kindle_folder() -> Option<PathBuf> {
    let user_home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from);

    // 1. Microsoft Store Kindle Content path
    let local_app_data = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| user_home.as_ref().map(|h| h.join("AppData").join("Local")));

    if let Some(local) = local_app_data {
        let packages_dir = local.join("Packages");
        if packages_dir.is_dir() {
            if let Ok(entries) = fs::read_dir(&packages_dir) {
                for entry in entries.flatten() {
                    let name = entry.file_name();
                    if name
                        .to_string_lossy()
                        .starts_with("AMZNKindle.AmazonKindleReadingApp")
                    {
                        let target = entry
                            .path()
                            .join("LocalState")
                            .join("Classic")
                            .join("Content");
                        if target.is_dir() {
                            return Some(target);
                        }
                    }
                }
            }
        }
    }

    // 2. Windows Registry fallback
    #[cfg(windows)]
    {
        use winreg::enums::HKEY_CURRENT_USER;
        use winreg::RegKey;

        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        for reg_path in [
            r"Software\Amazon\Kindle\ContentPath",
            r"Software\Amazon\KindleForPC\1.0\Settings",
        ] {
            if let Ok(key) = hkcu.open_subkey(reg_path) {
                for val_name in ["ContentPath", "CONTENT_PATH"] {
                    if let Ok(val) = key.get_value::<String, _>(val_name) {
                        let trimmed = val.trim();
                        if !trimmed.is_empty() {
                            let p = PathBuf::from(trimmed);
                            if p.is_dir() {
                                return Some(p);
                            }
                        }
                    }
                }
            }
        }
    }

    // 3. Documents fallbacks
    if let Some(home) = user_home {
        let candidates = [
            home.join("Documents"),
            home.join("OneDrive").join("Documents"),
            home.join("OneDrive").join("문서"),
            home.join("문서"),
        ];
        for doc_dir in candidates {
            let target = doc_dir.join("My Kindle Content");
            if target.is_dir() {
                return Some(target);
            }
        }
    }

    None
}

/// Converts `MS_KINDLE_115634.exe` -> `MS 1.1.5634`.
pub fn exe_name_to_version_label(filename: &str) -> String {
    if let Some(caps) = re_ms_kindle().captures(filename) {
        if let Some(m) = caps.get(1) {
            let digits = m.as_str();
            if digits.len() >= 3 {
                let major = &digits[0..1];
                let minor = &digits[1..2];
                let build = &digits[2..];
                return format!("MS {major}.{minor}.{build}");
            }
        }
    }
    Path::new(filename)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(filename)
        .to_string()
}

pub fn version_sort_key(ver_label: &str) -> Vec<u64> {
    let nums: Vec<u64> = re_digits()
        .find_iter(ver_label)
        .filter_map(|m| m.as_str().parse::<u64>().ok())
        .collect();
    if nums.is_empty() {
        vec![0]
    } else {
        nums
    }
}

pub fn get_exe_path_by_version_in(dedrm_dir: &Path, version_label: &str) -> Option<PathBuf> {
    let trimmed = version_label.trim();
    if trimmed.is_empty() || !dedrm_dir.is_dir() {
        return None;
    }

    // 1. Direct filename match
    let direct = dedrm_dir.join(trimmed);
    if direct.is_file() {
        return Some(direct);
    }
    if !trimmed.to_ascii_lowercase().ends_with(".exe") {
        let with_ext = dedrm_dir.join(format!("{trimmed}.exe"));
        if with_ext.is_file() {
            return Some(with_ext);
        }
    }

    // 2. Digit-based MS_KINDLE_{digits}.exe match
    let digits: String = re_digits().find_iter(trimmed).map(|m| m.as_str()).collect();
    if !digits.is_empty() {
        let candidate = dedrm_dir.join(format!("MS_KINDLE_{digits}.exe"));
        if candidate.is_file() {
            return Some(candidate);
        }
        // 3. Scan any .exe whose digits match
        if let Ok(entries) = fs::read_dir(dedrm_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_file() {
                    if let Some(name) = path.file_name().and_then(|s| s.to_str()) {
                        if name.to_ascii_lowercase().ends_with(".exe") {
                            let f_digits: String =
                                re_digits().find_iter(name).map(|m| m.as_str()).collect();
                            if f_digits == digits {
                                return Some(path);
                            }
                        }
                    }
                }
            }
        }
    }

    None
}

pub fn manage_supported_versions_in(dedrm_dir: &Path) -> Vec<String> {
    if !dedrm_dir.is_dir() {
        let _ = fs::create_dir_all(dedrm_dir);
    }

    let mut detected_files: Vec<String> = Vec::new();
    if let Ok(entries) = fs::read_dir(dedrm_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() {
                if let Some(name) = path.file_name().and_then(|s| s.to_str()) {
                    if name.to_ascii_lowercase().ends_with(".exe") {
                        detected_files.push(name.to_string());
                    }
                }
            }
        }
    }

    let detected_labels: Vec<String> = detected_files
        .iter()
        .map(|f| exe_name_to_version_label(f))
        .collect();

    let exe_list_path = dedrm_dir.join("exe list.txt");
    let mut txt_versions: Vec<String> = Vec::new();
    if let Ok(content) = fs::read_to_string(&exe_list_path) {
        for line in content.lines() {
            let trimmed = line.trim();
            if !trimmed.is_empty() && !txt_versions.iter().any(|v| v == trimmed) {
                txt_versions.push(trimmed.to_string());
            }
        }
    }

    let mut final_versions: Vec<String> = Vec::new();
    for ver in &txt_versions {
        if get_exe_path_by_version_in(dedrm_dir, ver).is_some()
            && !final_versions.contains(ver)
        {
            final_versions.push(ver.clone());
        }
    }

    let mut newly_added = false;
    for label in &detected_labels {
        if get_exe_path_by_version_in(dedrm_dir, label).is_some()
            && !final_versions.contains(label)
        {
            final_versions.push(label.clone());
            newly_added = true;
        }
    }

    if final_versions.is_empty() && !detected_labels.is_empty() {
        final_versions = detected_labels;
        newly_added = true;
    }

    if newly_added || txt_versions.is_empty() {
        final_versions.sort_by(|a, b| version_sort_key(b).cmp(&version_sort_key(a)));
    }

    if !final_versions.is_empty() && (final_versions != txt_versions || !exe_list_path.is_file()) {
        let body = final_versions.join("\n") + "\n";
        let _ = fs::write(&exe_list_path, body);
    }

    final_versions
}

pub fn manage_supported_versions() -> Vec<String> {
    manage_supported_versions_in(&crate::config::dedrm_dir())
}

pub fn get_exe_path_by_version(version_label: &str) -> Option<PathBuf> {
    get_exe_path_by_version_in(&crate::config::dedrm_dir(), version_label)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_exe_name_to_version_label() {
        assert_eq!(exe_name_to_version_label("MS_KINDLE_115634.exe"), "MS 1.1.5634");
        assert_eq!(exe_name_to_version_label("MS_KINDLE_1025218.exe"), "MS 1.0.25218");
        assert_eq!(exe_name_to_version_label("custom_tool.exe"), "custom_tool");
    }

    #[test]
    fn test_version_sort_key_descending() {
        let mut versions = vec![
            "MS 1.0.25218".to_string(),
            "MS 1.1.5634".to_string(),
            "MS 1.1.4132".to_string(),
            "MS 1.0.16118".to_string(),
        ];
        versions.sort_by(|a, b| version_sort_key(b).cmp(&version_sort_key(a)));
        assert_eq!(
            versions,
            vec!["MS 1.1.5634", "MS 1.1.4132", "MS 1.0.25218", "MS 1.0.16118"]
        );
    }

    #[test]
    fn test_manage_supported_versions_syncs_dir() {
        let dir = std::env::temp_dir().join(format!("kindle_dedrm_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("MS_KINDLE_1025218.exe"), b"x").unwrap();
        fs::write(dir.join("MS_KINDLE_115634.exe"), b"x").unwrap();

        let versions = manage_supported_versions_in(&dir);
        assert_eq!(versions, vec!["MS 1.1.5634", "MS 1.0.25218"]);
        assert!(get_exe_path_by_version_in(&dir, "MS 1.1.5634")
            .unwrap()
            .ends_with("MS_KINDLE_115634.exe"));
        assert!(dir.join("exe list.txt").is_file());

        let _ = fs::remove_dir_all(&dir);
    }
}
