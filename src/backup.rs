use crate::model::*;
use crate::util::*;
use anyhow::{bail, Context, Result};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub fn backup_dir(backup_root: &Path) -> PathBuf {
    backup_root.to_path_buf()
}

fn canonical_allow_missing(path: &Path) -> Result<PathBuf> {
    let abs = if path.is_absolute() { path.to_path_buf() } else { std::env::current_dir()?.join(path) };
    let mut existing = abs.clone();
    let mut tail: Vec<std::ffi::OsString> = Vec::new();
    while !existing.exists() {
        let Some(name) = existing.file_name().map(|x| x.to_os_string()) else { break; };
        tail.push(name);
        if !existing.pop() { break; }
    }
    let mut base = fs::canonicalize(&existing).unwrap_or(existing);
    for part in tail.into_iter().rev() { base.push(part); }
    Ok(base)
}

/// Hard safety rule: backup payloads never live inside the game installation or inside
/// the directory containing the portable tool. The default is the dedicated per-user
/// `%LOCALAPPDATA%\WTFKeeper\Backups`; an explicit environment override for tests or
/// power users is accepted only when it satisfies the same isolation rule.
pub fn validate_backup_location(env: &Environment, backup_root: &Path) -> Result<PathBuf> {
    if backup_root.as_os_str().is_empty() { bail!("备份目录不能为空"); }
    let backup = canonical_allow_missing(backup_root)?;
    let retail = fs::canonicalize(&env.retail_root).unwrap_or_else(|_| env.retail_root.clone());
    let game_root = retail.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| retail.clone());
    let exe_dir = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| fs::canonicalize(d).unwrap_or_else(|_| d.to_path_buf())));
    if backup.starts_with(&retail) || backup.starts_with(&game_root) || retail.starts_with(&backup) || game_root.starts_with(&backup) {
        bail!("备份目录不能放在游戏目录（{}）内，也不能是它的上级目录。请选择独立的当前用户专属目录。", game_root.display());
    }
    if let Some(tool_dir) = &exe_dir {
        if backup.starts_with(tool_dir) || tool_dir.starts_with(&backup) {
            bail!("备份目录不能放在工具所在目录（{}）内，也不能是它的上级目录。推荐使用默认的 {}。", tool_dir.display(), default_backup_root().display());
        }
    }
    Ok(backup)
}

pub fn default_retention_note() -> &'static str {
    "启动时每种操作类型(A/B/C/D/R/S)独立保留策略：每种保留最新5份；超过5份时从最旧开始清理直到只剩最新5份。全量ZIP备份(F)同样保留最新5份。"
}

pub fn list_backups(backup_root: &Path) -> Vec<BackupManifest> {
    let mut out = Vec::new();
    if let Ok(rd) = fs::read_dir(backup_root) {
        for e in rd.flatten() {
            let m = e.path().join("manifest.json");
            if let Ok(s) = fs::read_to_string(m) {
                if let Ok(man) = serde_json::from_str::<BackupManifest>(&s) { out.push(man); }
            }
        }
    }
    out.sort_by(|a, b| b.created_at.cmp(&a.created_at).then(b.id.cmp(&a.id)));
    out
}

#[derive(Clone, Debug, Default)]
pub struct RetentionReport {
    pub removed: Vec<String>,
    pub kept_by_type: BTreeMap<String, usize>,
    pub errors: Vec<String>,
}

fn valid_session_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 100 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Run exactly once at application startup. Each backup type is independent. When a type
/// already has two or more snapshots, the oldest are pruned until only the newest remains
/// (so the upcoming operation can create a second slot again). Only valid manifests created
/// by this tool are ever considered; unrelated directories are never touched.
pub fn enforce_startup_retention(env: &Environment) -> Result<RetentionReport> {
    let root = validate_backup_location(env, &env.backup_root)?;
    let mut report = RetentionReport::default();
    if !root.exists() { return Ok(report); }
    let mut by_type: BTreeMap<String, Vec<BackupManifest>> = BTreeMap::new();
    for m in list_backups(&root) {
        if valid_session_id(&m.id) && ["A", "B", "C", "D", "R", "S"].contains(&m.operation.as_str()) {
            by_type.entry(m.operation.clone()).or_default().push(m);
        }
    }
    for (op, mut list) in by_type {
        // list_backups sorts newest first by created_at then id.
        list.sort_by(|a, b| b.created_at.cmp(&a.created_at).then(b.id.cmp(&a.id)));
        while list.len() > 5 {
            let oldest = list.pop().unwrap();
            let dir = root.join(&oldest.id);
            if dir.parent() != Some(root.as_path()) {
                report.errors.push(format!("拒绝越界备份路径：{}", dir.display()));
                break;
            }
            match fs::remove_dir_all(&dir) {
                Ok(_) => report.removed.push(oldest.id.clone()),
                Err(e) => { report.errors.push(format!("删除旧快照 {} 失败：{e}", oldest.id)); break; }
            }
        }
        report.kept_by_type.insert(op, list.len());
    }
    // Full-config ZIP backups are files, not manifest directories; same newest-5 policy.
    let full_dir = root.join("FullBackups");
    if full_dir.is_dir() {
        let mut zips: Vec<PathBuf> = fs::read_dir(&full_dir).into_iter().flatten().flatten().filter_map(|e| {
            let p = e.path();
            let ok = p.is_file() && p.file_name().and_then(|s| s.to_str()).map(|n| n.starts_with("WTF_Full_") && n.ends_with(".zip")).unwrap_or(false);
            ok.then_some(p)
        }).collect();
        zips.sort_by(|a, b| b.file_name().cmp(&a.file_name())); // timestamped filename: newest first
        while zips.len() > 5 {
            let oldest = zips.pop().unwrap();
            match fs::remove_file(&oldest) {
                Ok(_) => report.removed.push(format!("F:{}", oldest.file_name().unwrap_or_default().to_string_lossy())),
                Err(e) => { report.errors.push(format!("删除旧全量备份 {} 失败：{e}", oldest.display())); break; }
            }
        }
        report.kept_by_type.insert("F".into(), zips.len());
    }
    Ok(report)
}

pub fn load_manifest(backup_root: &Path, id: &str) -> Result<BackupManifest> {
    let p = backup_root.join(id).join("manifest.json");
    let s = fs::read_to_string(&p).with_context(|| format!("读取备份清单失败：{}", p.display()))?;
    Ok(serde_json::from_str(&s)?)
}

pub fn payload_root(backup_root: &Path, id: &str) -> PathBuf {
    backup_root.join(id).join("payload")
}

pub fn copy_dir_all(src: &Path, dst: &Path) -> Result<()> {
    fs::create_dir_all(dst)?;
    for e in fs::read_dir(src).with_context(|| format!("读取目录失败：{}", src.display()))? {
        let e = e?;
        let ty = e.file_type()?;
        let to = dst.join(e.file_name());
        if ty.is_dir() {
            copy_dir_all(&e.path(), &to)?;
        } else if ty.is_file() {
            copy_file_atomicish(&e.path(), &to)?;
        }
    }
    Ok(())
}

fn copy_tree_verified(src: &Path, dst: &Path, expected_hash: &Option<String>) -> Result<()> {
    if dst.exists() { fs::remove_dir_all(dst).ok(); }
    copy_dir_all(src, dst)?;
    if let Some(expected) = expected_hash {
        let (_, _, got) = sha256_tree(dst)?;
        if &got != expected { bail!("恢复/备份复制后的目录哈希不一致：{}", dst.display()); }
    }
    Ok(())
}

fn new_session_dir(root: &Path, operation: &str) -> Result<(String, PathBuf)> {
    fs::create_dir_all(root)?;
    let base = format!("{}-{}", now_compact(), operation);
    let mut id = base.clone();
    let mut n = 1;
    while root.join(&id).exists() { id = format!("{base}-{n}"); n += 1; }
    let dir = root.join(&id);
    fs::create_dir_all(&dir)?;
    Ok((id, dir))
}

/// `items` only needs identity metadata and roots with relative_path/original_kind.
/// This fills sizes/digests, copies data, verifies every root and writes manifest.json.
pub fn create_backup(env: &Environment, operation: &str, note: &str, mut items: Vec<BackupItem>) -> Result<BackupManifest> {
    let backup_root = validate_backup_location(env, &env.backup_root)?;
    let (id, dir) = new_session_dir(&backup_root, operation)?;
    let payload = dir.join("payload");
    fs::create_dir_all(&payload)?;
    for item in &mut items {
        for root in &mut item.roots {
            let src = safe_join_relative(&env.retail_root, &root.relative_path);
            let sym = fs::symlink_metadata(&src).with_context(|| format!("待备份路径不存在：{}", src.display()))?;
            let dst = safe_join_relative(&payload, &root.relative_path);
            if sym.file_type().is_symlink() {
                root.original_kind = "link".into();
                root.link_target = fs::read_link(&src).ok().map(|p| p.to_string_lossy().to_string());
                root.bytes = 0;
                root.file_count = 0;
                root.sha256 = None;
            } else if sym.is_dir() {
                root.original_kind = "directory".into();
                let (bytes, fc, h) = sha256_tree(&src)?;
                root.bytes = bytes;
                root.file_count = fc;
                root.sha256 = Some(h.clone());
                copy_dir_all(&src, &dst)?;
                let (_, _, h2) = sha256_tree(&dst)?;
                if h != h2 { bail!("备份校验失败（目录）：{}", src.display()); }
            } else {
                root.original_kind = "file".into();
                let h = sha256_file(&src)?;
                let bytes = fs::metadata(&src)?.len();
                copy_file_atomicish(&src, &dst)?;
                if sha256_file(&dst)? != h { bail!("备份校验失败（文件）：{}", src.display()); }
                root.bytes = bytes;
                root.file_count = 1;
                root.sha256 = Some(h);
            }
        }
    }
    let manifest = BackupManifest {
        schema: 1,
        id: id.clone(),
        created_at: now_text(),
        operation: operation.to_string(),
        note: note.to_string(),
        retail_root: env.retail_root.to_string_lossy().to_string(),
        wtf_root: env.wtf_root.to_string_lossy().to_string(),
        items,
        sync_source: None,
        sync_targets: Vec::new(),
        conflict_policy: None,
        writeback_log: Vec::new(),
        status: "backed_up".into(),
    };
    save_manifest(&backup_root, &manifest)?;
    Ok(manifest)
}

pub fn save_manifest(backup_root: &Path, manifest: &BackupManifest) -> Result<()> {
    let p = backup_root.join(&manifest.id).join("manifest.json");
    write_all_flush(&p, serde_json::to_string_pretty(manifest)?.as_bytes())
}

pub fn normalize_relative(rel: &str) -> String { rel.trim_start_matches(['/', '\\']).replace('\\', "/") }

pub fn make_root(relative_path: &str) -> BackupRoot {
    BackupRoot { relative_path: normalize_relative(relative_path), original_kind: String::new(), bytes: 0, file_count: 0, sha256: None, link_target: None }
}

pub fn make_item(id: &str, category: &str, label: &str, plugin: Option<&str>, account: Option<&str>, realm: Option<&str>, character: Option<&str>, relative_paths: &[String]) -> BackupItem {
    BackupItem {
        id: id.to_string(),
        category: category.to_string(),
        label: label.to_string(),
        account: account.map(str::to_string),
        realm: realm.map(str::to_string),
        character: character.map(str::to_string),
        plugin: plugin.map(str::to_string),
        roots: relative_paths.iter().map(|x| make_root(x)).collect(),
    }
}

#[cfg(windows)]
fn no_window(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    cmd.creation_flags(0x08000000);
}
#[cfg(not(windows))]
fn no_window(_cmd: &mut Command) {}

pub fn create_junction(link: &Path, target: &Path) -> Result<()> {
    let target = fs::canonicalize(target).with_context(|| format!("链接目标不存在：{}", target.display()))?;
    if fs::symlink_metadata(link).is_ok() { bail!("创建链接失败：目标路径已存在 {}", link.display()); }
    if let Some(parent) = link.parent() { fs::create_dir_all(parent)?; }
    #[cfg(windows)]
    {
        let mut cmd = Command::new("cmd");
        cmd.args(["/C", "mklink", "/J"]).arg(link).arg(&target);
        no_window(&mut cmd);
        let out = cmd.output().context("无法调用 Windows mklink /J")?;
        if !out.status.success() {
            bail!("创建目录联接失败：{}", String::from_utf8_lossy(&out.stderr).trim().to_string());
        }
    }
    #[cfg(not(windows))]
    { std::os::unix::fs::symlink(target, link)?; }
    let md = fs::symlink_metadata(link)?;
    if !md.file_type().is_symlink() { bail!("链接创建后未识别为链接：{}", link.display()); }
    Ok(())
}

/// Remove a file, regular directory or reparse point. Directory links are removed without following them.
pub fn remove_existing(path: &Path) -> Result<()> {
    let md = match fs::symlink_metadata(path) { Ok(m) => m, Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()), Err(e) => return Err(e.into()) };
    if md.file_type().is_symlink() {
        // On Windows remove_dir removes a junction/symlink itself, not its target.
        match fs::remove_dir(path) { Ok(_) => {}, Err(_) => fs::remove_file(path)? };
    } else if md.is_dir() {
        fs::remove_dir_all(path).with_context(|| format!("删除目录失败：{}", path.display()))?;
    } else {
        fs::remove_file(path).with_context(|| format!("删除文件失败：{}", path.display()))?;
    }
    Ok(())
}

pub fn restore_roots_from_manifest(env: &Environment, _manifest: &BackupManifest, payload: &Path, selected: &[&BackupItem]) -> Result<()> {
    for item in selected {
        for root in &item.roots {
            let original = safe_join_relative(&env.retail_root, &root.relative_path);
            if original.exists() || fs::symlink_metadata(&original).is_ok() { remove_existing(&original)?; }
            match root.original_kind.as_str() {
                "directory" => {
                    let src = safe_join_relative(payload, &root.relative_path);
                    copy_tree_verified(&src, &original, &root.sha256)?;
                }
                "file" => {
                    let src = safe_join_relative(payload, &root.relative_path);
                    copy_file_atomicish(&src, &original)?;
                    if let Some(h) = &root.sha256 { if sha256_file(&original)? != *h { bail!("恢复文件哈希不匹配：{}", original.display()); } }
                }
                "link" => {
                    if let Some(t) = &root.link_target {
                        #[cfg(windows)] create_junction(&original, Path::new(t))?;
                    }
                }
                _ => {}
            }
        }
    }
    Ok(())
}

fn verify_restored_items(env: &Environment, manifest: &BackupManifest, ids: &[String]) -> Result<usize> {
    let mut checked = 0usize;
    for it in manifest.items.iter().filter(|i| ids.iter().any(|x| x == &i.id)) {
        for root in &it.roots {
            let p = safe_join_relative(&env.retail_root, &root.relative_path);
            match root.original_kind.as_str() {
                "directory" => {
                    let md = fs::symlink_metadata(&p).with_context(|| format!("恢复后校验：目录不存在 {}", p.display()))?;
                    if !md.is_dir() || md.file_type().is_symlink() { bail!("恢复后校验：{} 不是普通目录", p.display()); }
                    let (_, _, got) = sha256_tree(&p)?;
                    if root.sha256.as_ref().map(|h| h != &got).unwrap_or(true) { bail!("恢复后校验：目录树 SHA-256 不一致 {}", p.display()); }
                }
                "file" => {
                    let got = sha256_file(&p).with_context(|| format!("恢复后校验：文件不存在 {}", p.display()))?;
                    if root.sha256.as_ref().map(|h| h != &got).unwrap_or(true) { bail!("恢复后校验：文件 SHA-256 不一致 {}", p.display()); }
                }
                "link" => {
                    let md = fs::symlink_metadata(&p).with_context(|| format!("恢复后校验：链接不存在 {}", p.display()))?;
                    if !md.file_type().is_symlink() { bail!("恢复后校验：{} 不是链接", p.display()); }
                    if let Some(expected) = &root.link_target {
                        let target = fs::read_link(&p).unwrap_or_default();
                        if fs::canonicalize(&target).ok() != fs::canonicalize(expected).ok() { bail!("恢复后校验：链接目标不一致 {}", p.display()); }
                    }
                }
                _ => bail!("恢复后校验：未知备份根类型 {}", root.original_kind),
            }
            checked += 1;
        }
    }
    Ok(checked)
}

/// Restore chosen backup items. Existing state at those paths is first snapshotted into a
/// separate restore-safety backup when present, so a restore can itself be undone.
/// After restoring, every selected root is independently re-hashed/checked once. Only after
/// that post-restore check succeeds is the source backup data deleted: whole snapshot when
/// all items were restored, or just the restored items/payload for a partial restore.
pub fn restore_items(env: &Environment, manifest_id: &str, selected_ids: &[String]) -> Result<OpResult> {
    if selected_ids.is_empty() { return Ok(OpResult::error("未选择恢复项目", vec!["请先勾选要恢复的角色、插件或账号。".into()])); }
    if !valid_session_id(manifest_id) { bail!("非法备份 ID"); }
    let backup_root = validate_backup_location(env, &env.backup_root)?;
    let manifest = load_manifest(&backup_root, manifest_id)?;
    let payload = payload_root(&backup_root, manifest_id);
    let ids: Vec<String> = manifest.items.iter().filter(|i| selected_ids.iter().any(|x| x == &i.id)).map(|i| i.id.clone()).collect();
    if ids.is_empty() { bail!("备份清单中没有选中的项目"); }
    let mut safety_items = Vec::new();
    for it in manifest.items.iter().filter(|i| ids.iter().any(|x| x == &i.id)) {
        let existing: Vec<String> = it.roots.iter().filter(|r| fs::symlink_metadata(safe_join_relative(&env.retail_root, &r.relative_path)).is_ok()).map(|r| r.relative_path.clone()).collect();
        if !existing.is_empty() {
            safety_items.push(make_item(&it.id, &it.category, &it.label, it.plugin.as_deref(), it.account.as_deref(), it.realm.as_deref(), it.character.as_deref(), &existing));
        }
    }
    let safety = if safety_items.is_empty() { None } else { Some(create_backup(env, "R", &format!("恢复 {manifest_id} 前自动保护当前状态"), safety_items)?) };
    {
        let selected: Vec<&BackupItem> = manifest.items.iter().filter(|i| ids.iter().any(|x| x == &i.id)).collect();
        restore_roots_from_manifest(env, &manifest, &payload, &selected)?;
    }
    // Explicit post-restore verification, exactly once, before any backup data is removed.
    let checked_roots = match verify_restored_items(env, &manifest, &ids) {
        Ok(n) => n,
        Err(e) => bail!("{e:#}。恢复后校验未通过，原备份已保留用于排查/重试。"),
    };
    let mut details = vec![format!("恢复后校验通过：重新核对 {checked_roots} 个根路径的类型、存在性及 SHA-256/链接目标，全部一致。"), format!("已从备份 {manifest_id}（{}）恢复 {} 个项目。", manifest.created_at, ids.len())];
    for it in manifest.items.iter().filter(|i| ids.iter().any(|x| x == &i.id)) { details.push(format!("[{}] {}：{} 个根路径", it.category, it.label, it.roots.len())); }
    if let Some(s) = &safety { details.push(format!("恢复前已自动备份当时状态：{}", s.id)); }
    let remaining: Vec<BackupItem> = manifest.items.iter().filter(|i| !ids.iter().any(|x| x == &i.id)).cloned().collect();
    let manifest_dir = backup_root.join(&manifest.id);
    if manifest_dir.parent() != Some(backup_root.as_path()) { bail!("拒绝越界备份路径"); }
    let cleanup_result: Result<String> = (|| {
        if remaining.is_empty() {
            fs::remove_dir_all(&manifest_dir).with_context(|| format!("删除已恢复的整个备份失败：{}", manifest_dir.display()))?;
            Ok(format!("恢复成功后已删除整个已用备份 {manifest_id}（恢复前安全快照 R 另行保留）。"))
        } else {
            // Partial restore: remove payload of restored roots unless another remaining item uses it.
            for it in manifest.items.iter().filter(|i| ids.iter().any(|x| x == &i.id)) {
                for root in &it.roots {
                    let used = remaining.iter().any(|r| r.roots.iter().any(|rr| root.relative_path == rr.relative_path || root.relative_path.starts_with(&(rr.relative_path.clone() + "/")) || rr.relative_path.starts_with(&(root.relative_path.clone() + "/"))));
                    if !used {
                        let p = safe_join_relative(&payload, &root.relative_path);
                        if fs::symlink_metadata(&p).is_ok() {
                            if fs::symlink_metadata(&p)?.is_dir() { fs::remove_dir_all(&p)?; } else { fs::remove_file(&p)?; }
                        }
                    }
                }
            }
            let mut updated = manifest.clone();
            updated.items = remaining.clone();
            updated.status = format!("部分恢复：已删除 {} 个成功恢复项目的备份数据，剩余 {} 项", ids.len(), remaining.len());
            save_manifest(&backup_root, &updated)?;
            Ok(format!("部分恢复校验通过：已从备份删除 {} 个已恢复项目的数据；备份 {manifest_id} 仍保留其余 {} 项供后续恢复。", ids.len(), remaining.len()))
        }
    })();
    match cleanup_result {
        Ok(msg) => { details.push(msg); Ok(OpResult::success("恢复成功（已校验）并清理已用备份", details, Some(manifest_id.to_string()))) }
        Err(e) => { details.push(format!("恢复内容已成功并校验，但删除已用备份失败：{e:#}。备份仍保留，可稍后手动/重试清理。")); Ok(OpResult { ok: false, title: "恢复成功，但备份删除失败（备份保留）".into(), details, backup_id: Some(manifest_id.to_string()) }) }
    }
}

/// Delete roots only after their copies exist and hashes match. If a remove fails, all items
/// from this manifest are restored automatically and an error is returned.
pub fn delete_after_backup(env: &Environment, manifest: &mut BackupManifest) -> Result<OpResult> {
    let payload = payload_root(&env.backup_root, &manifest.id);
    let mut removed = Vec::new();
    for it in &manifest.items {
        for root in &it.roots {
            let p = safe_join_relative(&env.retail_root, &root.relative_path);
            let r = match root.original_kind.as_str() {
                "file" => fs::remove_file(&p).or_else(|e| if e.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(e) }).map_err(anyhow::Error::from),
                "directory" => fs::remove_dir_all(&p).or_else(|e| if e.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(e) }).map_err(anyhow::Error::from),
                _ => Ok(()),
            };
            if let Err(e) = r {
                let refs: Vec<&BackupItem> = manifest.items.iter().collect();
                let rb = restore_roots_from_manifest(env, manifest, &payload, &refs);
                bail!("删除 {} 失败：{e}；自动回滚{}", p.display(), if rb.is_ok() { "成功" } else { "也失败，请用备份目录手动恢复" });
            }
            removed.push(p);
        }
    }
    manifest.status = "cleaned".into();
    save_manifest(&env.backup_root, manifest)?;
    let mut d = vec![format!("已备份并移除 {} 个路径；备份项目 {} 个。", removed.len(), manifest.items.len())];
    for it in &manifest.items { d.push(format!("[{}] {}（{} 个根路径）", it.category, it.label, it.roots.len())); }
    Ok(OpResult::success("清理完成并已校验", d, Some(manifest.id.clone())))
}
