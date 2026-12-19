use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub const APP_NAME: &str = "WTF Keeper";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Environment {
    pub retail_root: PathBuf,
    pub wtf_root: PathBuf,
    pub backup_root: PathBuf,
}

impl Environment {
    pub fn detect() -> Self {
        let retail = detect_retail_root();
        let backup = std::env::var_os("WTF_KEEPER_BACKUP")
            .map(PathBuf::from)
            .unwrap_or_else(default_backup_root);
        Self::from_retail(retail, backup)
    }

    pub fn from_retail(retail: PathBuf, backup_root: PathBuf) -> Self {
        let wtf = if retail.file_name().and_then(|s| s.to_str()) == Some("WTF") {
            retail.clone()
        } else {
            retail.join("WTF")
        };
        Self {
            wtf_root: wtf,
            retail_root: retail,
            backup_root,
        }
    }

    pub fn normalized(mut self) -> Self {
        if self.retail_root.file_name().and_then(|s| s.to_str()) == Some("WTF") {
            self.wtf_root = self.retail_root.clone();
            if let Some(parent) = self.retail_root.parent() {
                self.retail_root = parent.to_path_buf();
            }
        } else {
            self.wtf_root = self.retail_root.join("WTF");
        }
        self
    }
}

/// Dedicated per-user data directory, deliberately independent from both the game
/// installation and the portable executable's directory.
pub fn default_backup_root() -> PathBuf {
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        return PathBuf::from(local).join("WTFKeeper").join("Backups");
    }
    if let Some(profile) = std::env::var_os("USERPROFILE") {
        return PathBuf::from(profile).join("AppData").join("Local").join("WTFKeeper").join("Backups");
    }
    std::env::temp_dir().join("WTFKeeper").join("Backups")
}

fn detect_retail_root() -> PathBuf {
    if let Some(p) = std::env::var_os("WOW_RETAIL_DIR") {
        return PathBuf::from(p);
    }
    let mut candidates = Vec::new();
    if let Some(pf) = std::env::var_os("ProgramFiles(x86)") {
        candidates.push(PathBuf::from(pf).join("World of Warcraft").join("_retail_"));
    }
    if let Some(pf) = std::env::var_os("ProgramFiles") {
        candidates.push(PathBuf::from(pf).join("World of Warcraft").join("_retail_"));
    }
    for d in ["C", "D", "E", "F", "G"] {
        candidates.push(PathBuf::from(format!("{d}:\\World of Warcraft\\_retail_")));
    }
    if let Ok(exe) = std::env::current_exe() {
        for anc in exe.ancestors().skip(1).take(6) {
            candidates.push(anc.join("_retail_"));
        }
    }
    candidates
        .iter()
        .find(|p| p.join("WTF").is_dir() || p.join("Interface").is_dir())
        .cloned()
        .unwrap_or_else(|| candidates.into_iter().next().unwrap_or_else(|| PathBuf::from(r"C:\Program Files (x86)\World of Warcraft\_retail_")))
}

#[derive(Clone, Debug, Default)]
pub struct CharArtifact {
    pub plugin_file: String,
    pub plugin: String,
    pub relative_path: String,
    pub kind: String, // 活动 .lua / 自动备份 .lua.bak
    pub bytes: u64,
    pub modified: Option<u64>,
}

#[derive(Clone, Debug, Default)]
pub struct CharacterConfig {
    pub account: String,
    pub realm: String,
    pub character: String,
    pub identity: String,
    pub guid: Option<String>,
    pub status: String,
    pub evidence: String,
    pub candidate: bool,
    pub checked: bool,
    pub active_count: usize,
    pub backup_count: usize,
    pub active_bytes: u64,
    pub backup_bytes: u64,
    pub latest_modified: Option<u64>,
    pub latest_text: String,
    pub last_seen: Option<u64>,
    pub files: Vec<CharArtifact>,
}

#[derive(Clone, Debug)]
pub struct ScanA {
    pub chars: Vec<CharacterConfig>,
    pub roster_counts: Vec<(String, usize, usize)>, // account,current ids, old ids
    pub notes: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct SvArtifact {
    pub plugin: String,
    pub plugin_key: String,
    pub relative_path: String,
    pub file_name: String,
    pub kind: String, // 活动设置 / 自动备份
    pub scope: String, // 账号级 / 逐角色 / 全局
    pub account: String,
    pub character: String,
    pub bytes: u64,
    pub modified: Option<u64>,
    pub modified_text: String,
    pub claimed_by: Vec<String>,
    pub installed: bool,
    pub builtin: bool,
}

#[derive(Clone, Debug, Default)]
pub struct ResidualPlugin {
    pub key: String,
    pub label: String,
    pub artifacts: Vec<SvArtifact>,
    pub active_count: usize,
    pub backup_count: usize,
    pub bytes: u64,
    pub latest_modified: Option<u64>,
    pub latest_text: String,
    pub checked: bool,
    pub note: String,
}

#[derive(Clone, Debug)]
pub struct ScanB {
    pub residuals: Vec<ResidualPlugin>,
    pub total_artifacts: usize,
    pub claimed_artifacts: usize,
    pub builtin_artifacts: usize,
    pub notes: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct InstalledAddon {
    pub folder: String,
    pub relative_dir: String,
    pub title: String,
    pub version: String,
    pub author: String,
    pub saved_vars: Vec<String>,
    pub saved_vars_per_char: Vec<String>,
    pub file_count: usize,
    pub dir_bytes: u64,
    pub dir_modified: Option<u64>,
    pub artifacts: Vec<SvArtifact>,
    pub config_bytes: u64,
    pub latest_activity: Option<u64>,
    pub latest_text: String,
    pub latest_source: String,
    pub days_idle: u64,
    pub candidate: bool,
    pub checked: bool,
    // TOC metadata for the installed-plugin catalog (also available on C scan rows).
    pub description: String,
    pub category: String,
    pub group: String,
    pub load_on_demand: bool,
    pub required_deps: Vec<String>,
    pub curse_project_id: Option<String>,
    pub website: String,
    pub curseforge_url: String,
}

#[derive(Clone, Debug)]
pub struct PluginCatalogEntry {
    /// Stable grouping key: same CurseForge project ID -> one entry, even when
    /// the installed files are several different addon folders/modules.
    pub key: String,
    pub name: String,
    pub plugin_type: String,
    pub description: String,
    pub curseforge_url: String,
    pub curseforge_status: String,
    pub newbiebox_url: String,
    pub xiaoheihe_url: String,
    pub netease_dd_url: String,
    pub project_id: Option<String>,
    /// Every installed folder/module represented by this CurseForge plugin.
    pub folders: Vec<String>,
    pub title_variants: Vec<String>,
    pub version: String,
    pub author: String,
    pub total_bytes: u64,
    pub file_count: usize,
}

#[derive(Clone, Debug)]
pub struct ScanC {
    pub addons: Vec<InstalledAddon>,
    pub threshold_days: u64,
    pub total_installed: usize,
    pub notes: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct AccountSavedVariables {
    pub account: String,
    pub relative_path: String,
    pub exists: bool,
    pub link_kind: String,
    pub link_target: Option<PathBuf>,
    pub resolved_path: PathBuf,
    pub file_count: usize,
    pub bytes: u64,
    pub fingerprint: String,
    pub sync_status: String,
    pub hardlinked_files: usize,
}

#[derive(Clone, Debug, Default)]
pub struct ScanD {
    pub accounts: Vec<AccountSavedVariables>,
    pub notes: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct FullBackupInfo {
    pub id: String,
    pub file_name: String,
    pub path: PathBuf,
    pub created_text: String,
    pub bytes: u64,
    pub archive_entries: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BackupRoot {
    pub relative_path: String,
    pub original_kind: String, // directory / file / link
    pub bytes: u64,
    pub file_count: usize,
    pub sha256: Option<String>,
    pub link_target: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BackupItem {
    pub id: String,
    pub category: String,
    pub label: String,
    pub account: Option<String>,
    pub realm: Option<String>,
    pub character: Option<String>,
    pub plugin: Option<String>,
    pub roots: Vec<BackupRoot>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WritebackRecord {
    pub relative_file: String,
    pub outcome: String,
    pub source: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BackupManifest {
    pub schema: u32,
    pub id: String,
    pub created_at: String,
    pub operation: String, // A / B / C / D / RS restore-safety
    pub note: String,
    pub retail_root: String,
    pub wtf_root: String,
    pub items: Vec<BackupItem>,
    #[serde(default)]
    pub sync_source: Option<String>,
    #[serde(default)]
    pub sync_targets: Vec<String>,
    #[serde(default)]
    pub conflict_policy: Option<String>,
    #[serde(default)]
    pub writeback_log: Vec<WritebackRecord>,
    #[serde(default)]
    pub status: String,
}

#[derive(Clone, Debug)]
pub struct OpResult {
    pub ok: bool,
    pub title: String,
    pub details: Vec<String>,
    pub backup_id: Option<String>,
}

impl OpResult {
    pub fn success(title: impl Into<String>, details: Vec<String>, backup_id: Option<String>) -> Self {
        Self { ok: true, title: title.into(), details, backup_id }
    }
    pub fn error(title: impl Into<String>, details: Vec<String>) -> Self {
        Self { ok: false, title: title.into(), details, backup_id: None }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    A,
    Plugins,
    RoleSync,
    Full,
    B,
    C,
    D,
    Restore,
    Help,
}
