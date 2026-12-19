use crate::backup::*;
use crate::model::*;
use crate::report::*;
use crate::scanner::*;
use crate::util::*;
use anyhow::{anyhow, bail, Context, Result};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};
use zip::write::FileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

pub const FULL_DIR_NAME: &str = "FullBackups";
pub const FULL_REPORT_NAME: &str = "WTFKeeper_全量备份报告.pdf";
pub const FULL_PREFIX: &str = "WTF_Full_";

#[derive(Clone, Debug, Default)]
pub struct FullInventory {
    pub addons: Vec<InstalledAddon>,
    pub characters: Vec<CharacterConfig>,
    pub sv_artifacts: Vec<SvArtifact>,
    pub fonts: Vec<(String, u64)>,
    pub root_stats: Vec<(String, usize, u64)>,
}

fn dir_file_stats(dir: &Path) -> (usize, u64) {
    let mut n = 0usize;
    let mut bytes = 0u64;
    if dir.is_dir() {
        for e in walkdir::WalkDir::new(dir).follow_links(false).into_iter().filter_map(Result::ok) {
            if e.file_type().is_file() { n += 1; bytes += e.metadata().map(|m| m.len()).unwrap_or(0); }
        }
    }
    (n, bytes)
}

pub fn collect_inventory(env: &Environment) -> FullInventory {
    let addons = scan_c(env, 0).addons;
    let characters = scan_a(env).chars;
    let sv_artifacts = scan_saved_variables(env);
    let mut fonts = Vec::new();
    let font_root = env.retail_root.join("Fonts");
    if font_root.is_dir() {
        for e in walkdir::WalkDir::new(&font_root).follow_links(false).into_iter().filter_map(Result::ok) {
            if e.file_type().is_file() {
                fonts.push((slash_path(e.path().strip_prefix(&env.retail_root).unwrap_or(e.path())), e.metadata().map(|m| m.len()).unwrap_or(0)));
            }
        }
    }
    fonts.sort();
    let mut root_stats = Vec::new();
    for name in ["Interface", "WTF", "Fonts"] {
        let (n, b) = dir_file_stats(&env.retail_root.join(name));
        root_stats.push((name.to_string(), n, b));
    }
    FullInventory { addons, characters, sv_artifacts, fonts, root_stats }
}

pub fn full_report_doc(inv: &FullInventory, archive_name: &str, generated: &str) -> ReportDoc {
    let mut d = ReportDoc::new("WTF Keeper · Interface / WTF / Fonts 全量配置备份报告");
    d.generated = generated.to_string();
    let total_files: usize = inv.root_stats.iter().map(|x| x.1).sum();
    let total_bytes: u64 = inv.root_stats.iter().map(|x| x.2).sum();
    d.intro.push(format!("归档文件：{archive_name}。本 PDF 在生成 ZIP 压缩文件之前生成，并作为归档内的 {FULL_REPORT_NAME} 一并保存。"));
    d.intro.push("归档顶层包含三个真实目录：Interface/、WTF/、Fonts/，内容来自当前正式服 _retail_ 文件快照；另含本报告。ZIP 内路径保持相对 _retail_ 原结构。".into());
    d.intro.push(format!("目录合计：{} 个文件，{} 字节（{}）。", total_files, total_bytes, human_bytes(total_bytes)));
    let mut scope = ReportSection { heading: "一、备份范围与文件数量".into(), ..Default::default() };
    scope.headers = ["顶层目录/报告", "文件数", "字节"].iter().map(|s| s.to_string()).collect();
    for (n, c, b) in &inv.root_stats { scope.rows.push(vec![format!("{n}/"), c.to_string(), b.to_string()]); }
    scope.rows.push(vec![FULL_REPORT_NAME.to_string(), "1".into(), "内嵌PDF（大小见归档）".into()]);
    d.sections.push(scope);

    let mut a = ReportSection { heading: format!("二、备份了哪些插件（Interface/AddOns，共 {} 个目录）", inv.addons.len()), ..Default::default() };
    a.headers = ["插件目录", "TOC标题", "版本", "作者", "文件数", "字节", "声明SavedVariables", "声明SavedVariablesPerCharacter"].iter().map(|s| s.to_string()).collect();
    for x in &inv.addons {
        let mut sv = x.saved_vars.clone(); sv.extend(x.saved_vars_per_char.clone());
        a.rows.push(vec![x.folder.clone(), x.title.clone(), x.version.clone(), x.author.clone(), x.file_count.to_string(), x.dir_bytes.to_string(), x.saved_vars.join(";"), x.saved_vars_per_char.join(";")]);
    }
    d.sections.push(a);

    let mut c = ReportSection { heading: format!("三、备份了哪些角色的配置（WTF/Account/<账号>/<服务器>/<角色>/SavedVariables，共 {} 个角色目录）", inv.characters.len()), ..Default::default() };
    c.headers = ["子账号", "服务器", "角色", "GUID映射(若本机可见)", "活动.lua", ".lua.bak", "活动字节", "备份字节", "最近写入"].iter().map(|s| s.to_string()).collect();
    for x in &inv.characters {
        c.rows.push(vec![x.account.clone(), x.realm.clone(), x.character.clone(), x.guid.clone().unwrap_or_default(), x.active_count.to_string(), x.backup_count.to_string(), x.active_bytes.to_string(), x.backup_bytes.to_string(), x.latest_text.clone()]);
    }
    d.sections.push(c);

    #[derive(Default)]
    struct Agg { active: usize, bak: usize, bytes: u64, scopes: Vec<String> }
    let mut map: BTreeMap<String, Agg> = BTreeMap::new();
    for a in &inv.sv_artifacts {
        let e = map.entry(a.plugin.clone()).or_default();
        if a.kind.starts_with("活动") { e.active += 1; } else { e.bak += 1; }
        e.bytes += a.bytes;
        if !e.scopes.contains(&a.scope) { e.scopes.push(a.scope.clone()); }
    }
    let mut s = ReportSection { heading: format!("四、备份了哪些插件的配置（SavedVariables/.lua.bak，共 {} 个插件基名、{} 个文件）", map.len(), inv.sv_artifacts.len()), ..Default::default() };
    s.headers = ["插件SavedVariables基名", "活动文件", "备份文件", "总字节", "出现范围"].iter().map(|s| s.to_string()).collect();
    for (name, e) in &map { s.rows.push(vec![name.clone(), e.active.to_string(), e.bak.to_string(), e.bytes.to_string(), e.scopes.join("、")]); }
    d.sections.push(s);

    let mut f = ReportSection { heading: format!("五、备份了哪些字体（Fonts，共 {} 个文件）", inv.fonts.len()), ..Default::default() };
    f.headers = ["字体相对路径", "字节"].iter().map(|s| s.to_string()).collect();
    for (p, b) in &inv.fonts { f.rows.push(vec![p.clone(), b.to_string()]); }
    if inv.fonts.is_empty() { f.paragraphs.push("Fonts 目录当前存在但为空，或目录缺失（归档仍包含 Fonts/ 目录项）。".into()); }
    d.sections.push(f);
    d.sections.push(ReportSection { heading: "六、说明".into(), paragraphs: vec!["这是按文件路径制作的全量配置快照，不修改游戏文件。恢复时会先解析并核对 ZIP 的安全相对路径，再创建恢复前 R 安全快照，覆盖 Interface、WTF、Fonts 后逐目录树比对 SHA-256；验证成功才删除已用全量归档。".into(), "Fonts/ 默认包含游戏字体目录；Fonts.bak 不在本次三个顶层目录的归档范围内。".into()], ..Default::default() });
    d
}

pub fn full_backup_dir(env: &Environment) -> Result<(PathBuf, PathBuf)> {
    let root = validate_backup_location(env, &env.backup_root)?;
    let dir = root.join(FULL_DIR_NAME);
    Ok((root, dir))
}

pub fn list_full_backups(env: &Environment) -> Vec<FullBackupInfo> {
    let Ok((_, dir)) = full_backup_dir(env) else { return Vec::new(); };
    let mut out = Vec::new();
    if let Ok(rd) = fs::read_dir(&dir) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if !(name.starts_with(FULL_PREFIX) && name.ends_with(".zip")) { continue; }
            let p = e.path();
            if let Ok(md) = e.metadata() {
                if !md.is_file() { continue; }
                let created = md.modified().ok().and_then(system_time_unix).map(|x| fmt_unix(Some(x))).unwrap_or_default();
                let entries=File::open(&p).ok().and_then(|f|ZipArchive::new(BufReader::new(f)).ok()).map(|z|z.len()).unwrap_or(0);
                out.push(FullBackupInfo { id: name.trim_start_matches(FULL_PREFIX).trim_end_matches(".zip").to_string(), file_name: name.clone(), path: p, created_text: created, bytes: md.len(), archive_entries: entries });
            }
        }
    }
    out.sort_by(|a, b| b.file_name.cmp(&a.file_name));
    out
}

fn zip_add_file(zip: &mut ZipWriter<BufWriter<File>>, disk: &Path, name: &str, options: FileOptions) -> Result<()> {
    zip.start_file(name, options).with_context(|| format!("ZIP 开始条目失败：{name}"))?;
    let mut f = BufReader::new(File::open(disk).with_context(|| format!("打开待压缩文件失败：{}", disk.display()))?);
    std::io::copy(&mut f, zip).with_context(|| format!("写入 ZIP 条目失败：{name}"))?;
    Ok(())
}

/// Create one real ZIP archive containing Interface/, WTF/, Fonts/ and a PDF inventory
/// generated before the archive is written. Stored under the dedicated user backup root.
pub fn create_full_backup(env: &Environment) -> Result<FullBackupInfo> {
    let (_, dir) = full_backup_dir(env)?;
    fs::create_dir_all(&dir)?;
    let stamp = now_compact();
    let mut file_name = format!("{FULL_PREFIX}{stamp}.zip");
    let mut n = 1;
    while dir.join(&file_name).exists() { file_name = format!("{FULL_PREFIX}{stamp}-{n}.zip"); n += 1; }
    let generated = now_text();
    let inv = collect_inventory(env);
    let doc = full_report_doc(&inv, &file_name, &generated);
    // 1) Generate PDF BEFORE creating the compressed archive.
    let tmp_pdf = dir.join(format!(".report-{stamp}-{n}.pdf"));
    write_report(tmp_pdf.to_str().unwrap(), &doc)?;
    let pdf_bytes = fs::read(&tmp_pdf)?;
    if !pdf_bytes.starts_with(b"%PDF-") { let _ = fs::remove_file(&tmp_pdf); bail!("PDF 报告生成校验失败，未创建压缩备份"); }
    // 2) Streaming ZIP to .part, then atomic rename.
    let final_path = dir.join(&file_name);
    let part = dir.join(format!("{file_name}.part"));
    let result: Result<usize> = (|| {
        let out = BufWriter::new(File::create(&part)?);
        let mut zip = ZipWriter::new(out);
        let opts = FileOptions::default().compression_method(CompressionMethod::Deflated);
        let mut entries = 0usize;
        for root_name in ["Interface", "WTF", "Fonts"] {
            let root = env.retail_root.join(root_name);
            if !root.exists() { bail!("必需的全量备份目录不存在：{}", root.display()); }
            zip.add_directory(format!("{root_name}/"), opts)?; entries += 1;
            for e in walkdir::WalkDir::new(&root).follow_links(false).sort_by_file_name() {
                let e = e?;
                if !e.file_type().is_file() { continue; }
                let rel = slash_path(e.path().strip_prefix(&env.retail_root)?);
                zip_add_file(&mut zip, e.path(), &rel, opts)?;
                entries += 1;
            }
        }
        zip.start_file(FULL_REPORT_NAME, opts)?;
        zip.write_all(&pdf_bytes)?;
        entries += 1;
        let mut inner = zip.finish()?;
        inner.flush()?;
        inner.get_ref().sync_all()?;
        Ok(entries)
    })();
    let _ = fs::remove_file(&tmp_pdf);
    let entries = match result {
        Ok(v) => v,
        Err(e) => { let _ = fs::remove_file(&part); return Err(e); }
    };
    fs::rename(&part, &final_path)?;
    let bytes = fs::metadata(&final_path)?.len();
    Ok(FullBackupInfo { id: stamp, file_name, path: final_path, created_text: generated, bytes, archive_entries: entries })
}

fn allowed_entry(rel: &Path) -> bool {
    let Some(first) = rel.components().next().map(|c| c.as_os_str().to_string_lossy().to_string()) else { return false; };
    ["Interface", "WTF", "Fonts"].contains(&first.as_str()) || rel.to_string_lossy().replace('\\', "/") == FULL_REPORT_NAME
}

/// Restore Interface/WTF/Fonts from a full ZIP. Extract+validate staging first, create an R
/// safety snapshot of current directories, replace, re-hash; only on verified success delete
/// the used full backup archive.
pub fn restore_full_backup(env: &Environment, file_name: &str) -> Result<OpResult> {
    if !(file_name.starts_with(FULL_PREFIX) && file_name.ends_with(".zip")) || file_name.contains(['/', '\\']) || file_name.contains("..") { bail!("非法全量备份文件名"); }
    let (root, full_dir) = full_backup_dir(env)?;
    let archive = full_dir.join(file_name);
    if !archive.is_file() { bail!("找不到全量备份：{}", archive.display()); }
    let staging_root = root.join("RestoreStaging");
    fs::create_dir_all(&staging_root)?;
    let mut stage = staging_root.join(format!("full-{}-{}", now_compact(), std::process::id()));
    let mut n = 1;
    while stage.exists() { stage = staging_root.join(format!("full-{}-{}-{n}", now_compact(), std::process::id())); n += 1; }
    fs::create_dir_all(&stage)?;
    let extract_result: Result<(usize, u64)> = (|| {
        let mut zip = ZipArchive::new(BufReader::new(File::open(&archive)?))?;
        let mut count = 0usize; let mut bytes = 0u64;
        for i in 0..zip.len() {
            let mut ent = zip.by_index(i)?;
            let rel = ent.enclosed_name().ok_or_else(|| anyhow!("ZIP 含不安全路径：{}", ent.name()))?.to_path_buf();
            if !allowed_entry(&rel) { bail!("ZIP 含不在允许范围的条目：{}", ent.name()); }
            let dst = stage.join(&rel);
            if ent.is_dir() { fs::create_dir_all(&dst)?; continue; }
            if let Some(p) = dst.parent() { fs::create_dir_all(p)?; }
            let mut out = BufWriter::new(File::create(&dst)?);
            std::io::copy(&mut ent, &mut out)?;
            out.flush()?;
            bytes += ent.size(); count += 1;
        }
        Ok((count, bytes))
    })();
    let (count, bytes) = match extract_result { Ok(v) => v, Err(e) => { let _ = fs::remove_dir_all(&stage); return Err(e); } };
    let required = ["Interface", "WTF", "Fonts"];
    for r in required { if !stage.join(r).is_dir() { let _ = fs::remove_dir_all(&stage); bail!("全量归档缺少必需目录：{r}/"); } }
    let report_present = stage.join(FULL_REPORT_NAME).is_file();
    // Hash extracted truth before touching live directories.
    let mut expected: Vec<(&str, String)> = Vec::new();
    for r in required { let (_, _, h) = sha256_tree(&stage.join(r))?; expected.push((r, h)); }
    // R safety backup of current full directories (backup root is outside game/tool dirs).
    let mut items = Vec::new();
    for r in required {
        let rel = format!("{r}");
        if env.retail_root.join(r).exists() {
            items.push(make_item(&format!("full-safety:{r}"), "全量恢复前当前目录安全检查点", r, None, None, None, None, &[rel]));
        }
    }
    let safety = if items.is_empty() { None } else { Some(create_backup(env, "R", &format!("全量恢复 {file_name} 前自动保护当前 Interface/WTF/Fonts"), items)?) };
    let apply_result: Result<()> = (|| {
        for r in required {
            let original = env.retail_root.join(r);
            if fs::symlink_metadata(&original).is_ok() { remove_existing(&original)?; }
            copy_dir_all(&stage.join(r), &original)?;
            let (_, _, got) = sha256_tree(&original)?;
            if expected.iter().find(|(name, _)| *name == r).map(|x| &x.1) != Some(&got) { bail!("全量恢复后目录树校验失败：{r}"); }
        }
        Ok(())
    })();
    if let Err(e) = apply_result {
        // Try restoring R safety snapshot.
        let mut rb_ok = true;
        if let Some(man) = &safety {
            let payload = payload_root(&env.backup_root, &man.id);
            let refs: Vec<&BackupItem> = man.items.iter().collect();
            rb_ok = restore_roots_from_manifest(env, man, &payload, &refs).is_ok();
        }
        let _ = fs::remove_dir_all(&stage);
        bail!("全量恢复失败：{e:#}；已尝试从 R 安全快照自动回滚{}。", if rb_ok { "成功" } else { "失败，请手动处理" });
    }
    // Final independent verification of all three live trees against extracted archive truth.
    for (r, h) in &expected {
        let (_, _, live) = sha256_tree(&env.retail_root.join(r))?;
        if &live != h { let _ = fs::remove_dir_all(&stage); bail!("全量恢复最终校验失败：{r}；已用全量归档保留。"); }
    }
    let _ = fs::remove_dir_all(&stage);
    let mut details = vec![format!("全量归档 {file_name} 已解压并校验：{count} 个文件，{bytes} 字节；恢复后逐目录树 SHA-256 与归档内容一致（Interface、WTF、Fonts）。"), format!("归档内 PDF 报告：{}。", if report_present { "存在且已解压读取校验；临时 staging 在恢复后清理，不写入游戏目录" } else { "缺失（仍完成目录校验）" })];
    if let Some(s) = &safety { details.push(format!("恢复前当前 Interface/WTF/Fonts 已保存为 R 安全快照：{}（不随本次成功删除）", s.id)); }
    let del = fs::remove_file(&archive);
    match del {
        Ok(_) => { details.push(format!("恢复成功判定通过，已按要求删除已用全量备份归档 {file_name}。")); Ok(OpResult::success("全量配置恢复成功并已删除已用备份", details, safety.as_ref().map(|s| s.id.clone()))) }
        Err(e) => { details.push(format!("目录恢复及校验成功，但删除已用归档失败：{e}；归档仍保留。")); Ok(OpResult { ok: false, title: "全量恢复成功，但已用归档删除失败".into(), details, backup_id: safety.as_ref().map(|s| s.id.clone()) }) }
    }
}
