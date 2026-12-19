use crate::model::*;
use crate::util::{fmt_unix, now_text};
use anyhow::{Context, Result};
use printpdf::{BuiltinFont, Mm, PdfDocument};
use std::fs::{self, File};
use std::io::{BufWriter, Write};

#[derive(Clone, Debug, Default)]
pub struct ReportSection {
    pub heading: String,
    pub paragraphs: Vec<String>,
    pub headers: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

#[derive(Clone, Debug, Default)]
pub struct ReportDoc {
    pub title: String,
    pub generated: String,
    pub intro: Vec<String>,
    pub sections: Vec<ReportSection>,
}

impl ReportDoc {
    pub fn new(title: &str) -> Self {
        Self { title: title.to_string(), generated: now_text(), intro: Vec::new(), sections: Vec::new() }
    }
}

pub fn md_escape(s: &str) -> String { s.replace('|', "\\|").replace('\n', "<br>") }
pub fn csv_field(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.to_string() }
}
pub fn csv_text(headers: &[String], rows: &[Vec<String>]) -> String {
    let mut s = String::new();
    s.push_str(&headers.iter().map(|x| csv_field(x)).collect::<Vec<_>>().join(","));
    s.push_str("\r\n");
    for r in rows { s.push_str(&r.iter().map(|x| csv_field(x)).collect::<Vec<_>>().join(",")); s.push_str("\r\n"); }
    s
}

pub fn markdown(doc: &ReportDoc) -> String {
    let mut s = String::new();
    s.push_str(&format!("# {}\n\n- 生成时间：{}\n", doc.title, doc.generated));
    for p in &doc.intro { s.push_str(&format!("- {p}\n")); }
    s.push('\n');
    for sec in &doc.sections {
        s.push_str(&format!("## {}\n\n", sec.heading));
        for p in &sec.paragraphs { s.push_str(&format!("{p}\n\n")); }
        if !sec.headers.is_empty() {
            s.push_str("| "); s.push_str(&sec.headers.iter().map(|x| md_escape(x)).collect::<Vec<_>>().join(" | ")); s.push_str(" |\n");
            s.push_str("| "); s.push_str(&sec.headers.iter().map(|_| "---").collect::<Vec<_>>().join(" | ")); s.push_str(" |\n");
            for row in &sec.rows {
                s.push_str("| "); s.push_str(&row.iter().map(|x| md_escape(x)).collect::<Vec<_>>().join(" | ")); s.push_str(" |\n");
            }
            s.push('\n');
        }
    }
    s
}

pub fn write_report(path: &str, doc: &ReportDoc) -> Result<()> {
    let lower = path.to_ascii_lowercase();
    if lower.ends_with(".md") || lower.ends_with(".markdown") {
        fs::write(path, markdown(doc))?;
    } else if lower.ends_with(".pdf") {
        pdf(path, doc)?;
    } else if lower.ends_with(".csv") {
        // For reports with several tables, CSV contains the largest/primary table; one section may be selected in GUI.
        let sec = doc.sections.iter().rev().find(|s| !s.headers.is_empty()).context("没有可写入 CSV 的表格")?;
        let mut text = String::new();
        for p in &doc.intro { text.push_str(&format!("# {p}\r\n")); }
        text.push_str(&csv_text(&sec.headers, &sec.rows));
        fs::write(path, text)?;
    } else { anyhow::bail!("仅允许导出 .md / .csv / .pdf 报告"); }
    Ok(())
}

pub fn write_csv(path: &str, headers: &[String], rows: &[Vec<String>]) -> Result<()> {
    fs::write(path, csv_text(headers, rows))?;
    Ok(())
}

fn wrap_line(s: &str, max_units: f32) -> Vec<String> {
    if s.is_empty() { return vec![String::new()]; }
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut units = 0.0f32;
    for ch in s.chars() {
        if ch == '\n' { out.push(std::mem::take(&mut cur)); units = 0.0; continue; }
        let w = if ch.is_ascii() { 0.55 } else { 1.0 };
        if units + w > max_units && !cur.is_empty() { out.push(std::mem::take(&mut cur)); units = 0.0; }
        cur.push(if ch == '\t' { ' ' } else { ch });
        units += w;
    }
    if !cur.is_empty() { out.push(cur); }
    out
}

fn find_pdf_font() -> Option<&'static str> {
    ["C:\\Windows\\Fonts\\Deng.ttf", "C:\\Windows\\Fonts\\simhei.ttf", "C:\\Windows\\Fonts\\segoeui.ttf"]
        .into_iter().find(|p| std::path::Path::new(p).is_file())
}

fn pdf(path: &str, doc: &ReportDoc) -> Result<()> {
    let (doc_pdf, first_page, first_layer) = PdfDocument::new(&doc.title, Mm(210.0), Mm(297.0), "Report");
    let mut used_external = false;
    let font = if let Some(font_path) = find_pdf_font().filter(|_| !doc.title.is_ascii() || doc.sections.iter().any(|s| s.rows.iter().any(|r| r.iter().any(|x| !x.is_ascii())))) {
        match File::open(font_path).map_err(anyhow::Error::from).and_then(|f| doc_pdf.add_external_font(f).map_err(anyhow::Error::from)) {
            Ok(f) => { used_external = true; f }
            Err(_) => doc_pdf.add_builtin_font(BuiltinFont::Helvetica)?,
        }
    } else { doc_pdf.add_builtin_font(BuiltinFont::Helvetica)? };
    let _ = (first_page, first_layer);
    let left = 13.0f32;
    let bottom = 12.0f32;
    let top = 283.0f32;
    let mut y = top;
    let mut lines: Vec<(String, f32, (f32, f32, f32))> = Vec::new();
    lines.push((doc.title.clone(), 18.0, (0.09, 0.24, 0.39)));
    lines.push((format!("生成时间：{}", doc.generated), 8.5, (0.35, 0.35, 0.35)));
    lines.push((format!("WTF Keeper {} · 仅 Markdown / CSV / PDF 报表", APP_VERSION), 8.5, (0.35, 0.35, 0.35)));
    lines.push((String::new(), 5.0, (0.1, 0.1, 0.1)));
    for p in &doc.intro { lines.push((format!("• {p}"), 9.0, (0.15, 0.15, 0.15))); }
    for sec in &doc.sections {
        lines.push((String::new(), 4.0, (0.1, 0.1, 0.1)));
        lines.push((sec.heading.clone(), 13.0, (0.06, 0.36, 0.43)));
        for p in &sec.paragraphs { for s in p.lines() { lines.push((s.to_string(), 9.0, (0.15, 0.15, 0.15))); } }
        if !sec.headers.is_empty() {
            lines.push((sec.headers.join("  |  "), 8.3, (0.07, 0.25, 0.38)));
            for r in &sec.rows { lines.push((r.join("  |  "), 8.0, (0.1, 0.1, 0.1))); }
        }
    }
    if !used_external { lines.push(("字体提示：未找到中文 TTF 字体，PDF 回退 Helvetica，中文可能无法显示；请用 Markdown/CSV 或安装 Windows 字体。".into(), 8.0, (0.55, 0.2, 0.05))); }
    type PdfLine = (String, f32, (f32, f32, f32));
    let mut pages: Vec<Vec<PdfLine>> = vec![Vec::new()];
    for (line, size, color) in lines {
        let line_h = size * 0.3528 * 1.38 + 1.25;
        let units = ((210.0 - 2.0 * left) / (size * 0.3528)).max(10.0);
        for part in wrap_line(&line, units) {
            if y - line_h < bottom {
                pages.push(Vec::new());
                y = top;
            }
            y -= line_h;
            pages.last_mut().unwrap().push((part, size, color));
        }
    }
    // Keep each layer reference scoped so the document can be mutably extended for the next page.
    for (idx, page_lines) in pages.iter().enumerate() {
        let (p, l) = if idx == 0 { (first_page, first_layer) } else { doc_pdf.add_page(Mm(210.0), Mm(297.0), "Report") };
        let page_layer = doc_pdf.get_page(p).get_layer(l);
        let mut page_y = top;
        for (part, size, color) in page_lines {
            let line_h = size * 0.3528 * 1.38 + 1.25;
            page_y -= line_h;
            page_layer.set_fill_color(printpdf::Color::Rgb(printpdf::Rgb::new(color.0, color.1, color.2, None)));
            page_layer.use_text(part, *size, Mm(left), Mm(page_y), &font);
        }
    }
    let file = File::create(path).with_context(|| format!("无法创建 PDF：{path}"))?;
    let mut writer = BufWriter::new(file);
    doc_pdf.save(&mut writer)?;
    writer.flush()?;
    Ok(())
}

pub fn doc_a(scan: &ScanA) -> ReportDoc {
    let mut d = ReportDoc::new("A · 正式服 WTF 逐角色插件配置审计");
    let total_chars = scan.chars.len();
    let candidates = scan.chars.iter().filter(|c| c.candidate).count();
    let active: usize = scan.chars.iter().map(|c| c.active_count).sum();
    let bak: usize = scan.chars.iter().map(|c| c.backup_count).sum();
    d.intro.push(format!("扫描角色目录 {total_chars} 个；活动逐角色 .lua {active} 个；.lua.bak {bak} 个；疑似失效候选 {candidates} 个。"));
    d.intro.push("只有候选且被你勾选的角色才会备份并清理；清理前绝不自动删除。".into());
    let mut sec = ReportSection { heading: "角色配置与疑似失效候选".into(), ..Default::default() };
    sec.headers = ["子账号","服务器","角色","状态","活动.lua",".bak","总字节","最近写入","最后Seen","证据"].iter().map(|s| s.to_string()).collect();
    for c in &scan.chars {
        sec.rows.push(vec![c.account.clone(), c.realm.clone(), c.character.clone(), c.status.clone(), c.active_count.to_string(), c.backup_count.to_string(), (c.active_bytes+c.backup_bytes).to_string(), c.latest_text.clone(), fmt_unix(c.last_seen), c.evidence.clone()]);
    }
    d.sections.push(sec);
    let mut note = ReportSection { heading: "判定口径与名册".into(), ..Default::default() };
    for n in &scan.notes { note.paragraphs.push(n.clone()); }
    for (a, cur, old) in &scan.roster_counts { note.paragraphs.push(format!("{a}：当前名册 GUID {cur} 个，.old GUID {old} 个。")); }
    d.sections.push(note);
    d
}

pub fn csv_rows_a(scan: &ScanA) -> (Vec<String>, Vec<Vec<String>>) {
    let headers = ["子账号","服务器","角色","状态","是否候选","角色GUID(若映射)","最后Seen","插件文件","类型","字节","修改时间","相对路径"].iter().map(|s| s.to_string()).collect();
    let mut rows = Vec::new();
    for c in &scan.chars {
        if c.files.is_empty() { rows.push(vec![c.account.clone(),c.realm.clone(),c.character.clone(),c.status.clone(),c.candidate.to_string(),c.guid.clone().unwrap_or_default(),fmt_unix(c.last_seen),"".into(),"".into(),"0".into(),"".into(),"".into()]); }
        for f in &c.files { rows.push(vec![c.account.clone(),c.realm.clone(),c.character.clone(),c.status.clone(),c.candidate.to_string(),c.guid.clone().unwrap_or_default(),fmt_unix(c.last_seen),f.plugin_file.clone(),f.kind.clone(),f.bytes.to_string(),fmt_unix(f.modified),f.relative_path.clone()]); }
    }
    (headers, rows)
}

pub fn doc_b(scan: &ScanB) -> ReportDoc {
    let mut d = ReportDoc::new("B · 已删除/未安装插件的 SavedVariables 残留");
    d.intro.push(format!("WTF 中 .lua / .lua.bak 类 SavedVariables 文件 {} 个；已安装插件声明认领 {} 个；Blizzard 内置 {} 个；未认领残留分组 {} 个。", scan.total_artifacts, scan.claimed_artifacts, scan.builtin_artifacts, scan.residuals.len()));
    d.intro.push("归属按已安装目录名与 SavedVariables 文件基名匹配（含 <主插件>_<模块> 同前缀）。未认领不等于绝对已删除：也可能是临时停用、非惯例命名或复制文件。仅勾选项目会备份并清理。".into());
    let mut sec = ReportSection { heading: "疑似已删除插件的配置残留".into(), ..Default::default() };
    sec.headers = ["插件名/SavedVariables基名","活动文件","备份文件","总字节","最近写入","范围","说明"].iter().map(|s|s.to_string()).collect();
    for r in &scan.residuals {
        let scopes: Vec<String> = r.artifacts.iter().map(|a| a.scope.clone()).collect(); let mut us=Vec::new(); for s in scopes { if !us.contains(&s){us.push(s);} }
        sec.rows.push(vec![r.label.clone(),r.active_count.to_string(),r.backup_count.to_string(),r.bytes.to_string(),r.latest_text.clone(),us.join("、"),r.note.clone()]);
    }
    d.sections.push(sec);
    let mut n = ReportSection { heading: "扫描口径".into(), ..Default::default() }; n.paragraphs=scan.notes.clone(); d.sections.push(n); d
}
pub fn csv_rows_b(scan:&ScanB)->(Vec<String>,Vec<Vec<String>>){
    let h=["插件文件名","子账号","角色","范围","类型","字节","修改时间","相对路径","未认领说明"].iter().map(|s|s.to_string()).collect();
    let mut rows=Vec::new(); for r in &scan.residuals { for a in &r.artifacts { rows.push(vec![r.label.clone(),a.account.clone(),a.character.clone(),a.scope.clone(),a.kind.clone(),a.bytes.to_string(),a.modified_text.clone(),a.relative_path.clone(),r.note.clone()]); }}
    (h,rows)
}

pub fn doc_c(scan:&ScanC)->ReportDoc{
    let mut d=ReportDoc::new("C · 长时间未使用的插件候选");
    let cand:Vec<&InstalledAddon>=scan.addons.iter().filter(|a|a.candidate).collect();
    d.intro.push(format!("阈值：≥ {} 天未观测到写入。已安装插件 {} 个，候选 {} 个。",scan.threshold_days,scan.total_installed,cand.len()));
    d.intro.push("闲置依据是 SavedVariables 最近写入时间（无声明变量时退回插件目录时间），不是游戏内实际启用状态；仅勾选项目会连同插件目录与配置备份清理。".into());
    let mut sec=ReportSection{heading:"候选插件".into(),..Default::default()};
    sec.headers=["插件目录","标题","版本","闲置天数","最近活动依据","活动SV","备份SV","插件目录字节","配置字节","作者"].iter().map(|s|s.to_string()).collect();
    for a in &cand { let ac=a.artifacts.iter().filter(|x|x.kind.starts_with("活动")).count(); sec.rows.push(vec![a.folder.clone(),a.title.clone(),a.version.clone(),a.days_idle.to_string(),format!("{}：{}",a.latest_source,a.latest_text),ac.to_string(),(a.artifacts.len()-ac).to_string(),a.dir_bytes.to_string(),a.config_bytes.to_string(),a.author.clone()]); }
    d.sections.push(sec); let mut n=ReportSection{heading:"口径".into(),..Default::default()}; n.paragraphs=scan.notes.clone(); d.sections.push(n); d
}
pub fn csv_rows_c(scan:&ScanC)->(Vec<String>,Vec<Vec<String>>){
    let h=["插件目录","标题","版本","候选","闲置天数","最近活动","最近活动时间","最近活动依据","活动SV数","备份SV数","插件文件数","插件目录字节","配置字节","作者","关联SavedVariables","关联文件相对路径"].iter().map(|s|s.to_string()).collect();
    let mut rows=Vec::new(); for a in scan.addons.iter().filter(|a|a.candidate){
        let sv:Vec<String>=a.artifacts.iter().map(|x|x.relative_path.clone()).collect();
        let mut names=a.saved_vars.clone(); names.extend(a.saved_vars_per_char.clone());
        rows.push(vec![a.folder.clone(),a.title.clone(),a.version.clone(),"是".into(),a.days_idle.to_string(),a.latest_text.clone(),a.latest_text.clone(),a.latest_source.clone(),a.artifacts.iter().filter(|x|x.kind.starts_with("活动")).count().to_string(),a.artifacts.iter().filter(|x|x.kind.starts_with("自动")).count().to_string(),a.file_count.to_string(),a.dir_bytes.to_string(),a.config_bytes.to_string(),a.author.clone(),names.join(";"),sv.join(";")]);
    } (h,rows)
}
pub fn doc_d(scan:&ScanD)->ReportDoc{
    let mut d=ReportDoc::new("D · 账号级 SavedVariables 与链接同步");
    d.intro.push("账号级目录：WTF/Account/<子账号>/SavedVariables。链接判断读取目录重解析点（junction/symlink）；同步判断比较目录内文件集合、大小和 SHA-256 指纹。".into());
    d.intro.push("创建链接前会备份所有涉及账号。可把所选目标账号原有活动 .lua 设置写回共享目录，再以目录联接同步。".into());
    let mut sec=ReportSection{heading:"子账号账号级 SavedVariables".into(),..Default::default()};
    sec.headers=["子账号","类型","链接目标/实际解析路径","文件数","总字节","内容指纹前16","同步状态"].iter().map(|s|s.to_string()).collect();
    for a in &scan.accounts { sec.rows.push(vec![a.account.clone(),a.link_kind.clone(),a.resolved_path.to_string_lossy().to_string(),a.file_count.to_string(),a.bytes.to_string(),a.fingerprint.chars().take(16).collect(),a.sync_status.clone()]); }
    d.sections.push(sec); let mut n=ReportSection{heading:"口径与限制".into(),..Default::default()}; n.paragraphs=scan.notes.clone(); d.sections.push(n); d
}
pub fn csv_rows_d(scan:&ScanD)->(Vec<String>,Vec<Vec<String>>){
    let h=["子账号","相对路径","存在","类型","链接目标","实际解析路径","文件数","总字节","指纹","同步状态"].iter().map(|s|s.to_string()).collect();
    (h,scan.accounts.iter().map(|a|vec![a.account.clone(),a.relative_path.clone(),a.exists.to_string(),a.link_kind.clone(),a.link_target.as_ref().map(|p|p.to_string_lossy().to_string()).unwrap_or_default(),a.resolved_path.to_string_lossy().to_string(),a.file_count.to_string(),a.bytes.to_string(),a.fingerprint.clone(),a.sync_status.clone()]).collect())
}

fn plugin_report_rows(entries:&[PluginCatalogEntry])->(Vec<String>,Vec<Vec<String>>){
    let headers=["插件项目名称","插件类型","插件简介","CurseForge链接","新手盒子链接（按名称搜索）","黑盒工坊链接（官网/客户端）","网易DD链接（官方插件库）","CurseForge项目ID","已安装目录 / 模块数","包含的已安装目录（同一CurseForge项目合并）","版本","作者","占用字节","文件数","链接依据"].iter().map(|s|s.to_string()).collect();
    let rows=entries.iter().map(|p|vec![p.name.clone(),p.plugin_type.clone(),p.description.clone(),p.curseforge_url.clone(),p.newbiebox_url.clone(),p.xiaoheihe_url.clone(),p.netease_dd_url.clone(),p.project_id.clone().unwrap_or_default(),p.folders.len().to_string(),p.folders.join("、"),p.version.clone(),p.author.clone(),p.total_bytes.to_string(),p.file_count.to_string(),p.curseforge_status.clone()]).collect();
    (headers,rows)
}

/// Report for the selected installed plugins. Multiple installed folders that belong
/// to one CurseForge project are already merged into one PluginCatalogEntry.
pub fn doc_plugins(entries:&[PluginCatalogEntry])->ReportDoc{
    let mut d=ReportDoc::new("WTF Keeper · 已安装插件报表");
    d.intro.push(format!("本报表仅包含在“已安装插件”页勾选导出的插件项目：{} 个 CurseForge 项目 / 插件组。",entries.len()));
    d.intro.push("同一 CurseForge 项目在本地拆成多个插件目录/模块时合并为一行；包含的已安装目录列会全部列出，不会因为文件夹名不同而误当作两个 CurseForge 插件。无 X-Curse-Project-ID 的必需子模块按必需依赖链继承主项目ID；未声明ID时给出该名称的 CurseForge 搜索链接，并明确标注链接依据。".into());
    d.intro.push("国内平台：本地 TOC 不包含新手盒子/黑盒工坊/网易DD的插件编号，无法离线可靠换算成它们的站内详情页。新手盒子链接打开该插件名称的官方站内搜索结果；黑盒工坊链接打开官网（插件库在客户端内，请按“插件项目名称”搜索）；网易DD链接打开官方魔兽插件库页面（在页面/客户端内按“插件项目名称”搜索）。这三类链接均明确是平台入口/搜索链接，不冒充直达详情页。".into());
    let (headers,rows)=plugin_report_rows(entries);
    d.sections.push(ReportSection{heading:"一、所选已安装插件明细".into(),headers,rows,..Default::default()});
    if entries.is_empty(){d.sections[0].paragraphs.push("未勾选任何插件项目。".into());}
    d
}

pub fn csv_rows_plugins(entries:&[PluginCatalogEntry])->(Vec<String>,Vec<Vec<String>>){plugin_report_rows(entries)}

pub fn doc_restore(backups:&[BackupManifest], fulls:&[FullBackupInfo])->ReportDoc{
    let mut d=ReportDoc::new("WTF Keeper · 备份与恢复事件明细报告");
    d.intro.push(format!("生成时间：{}。备份目录中共有 {} 个可逐项恢复的快照，以及 {} 个全量 ZIP 归档。",d.generated,backups.len(),fulls.len()));
    d.intro.push("本报告包含每次备份事件的总览、每个项目的根路径/大小/哈希、D账号同步的写回日志与S角色同步的逐文件/逐profileKeys变更日志。恢复成功后已用备份会被自动删除，因此已删备份不再出现在此列表。".into());
    d.intro.push("启动保留策略：A/B/C/D/R/S 每种快照保留最新5份，超过5份清理最旧；FullBackups 全量 ZIP 同样保留最新5份。".into());
    let mut sec=ReportSection{heading:"一、备份事件总览".into(),..Default::default()}; sec.headers=["备份ID","创建时间","操作类型","状态","项目数","总备份字节","备注"].iter().map(|s|s.to_string()).collect();
    for b in backups { let bytes:u64=b.items.iter().flat_map(|i|i.roots.iter()).map(|r|r.bytes).sum(); sec.rows.push(vec![b.id.clone(),b.created_at.clone(),b.operation.clone(),b.status.clone(),b.items.len().to_string(),bytes.to_string(),b.note.clone()]); }
    d.sections.push(sec);
    let mut fs=ReportSection{heading:"二、全量ZIP备份归档（Interface/WTF/Fonts + PDF清单）".into(),..Default::default()}; fs.headers=["归档文件","归档ID","生成时间","ZIP字节","内部条目数","内含清单"].iter().map(|s|s.to_string()).collect();
    for f in fulls { fs.rows.push(vec![f.file_name.clone(),f.id.clone(),f.created_text.clone(),f.bytes.to_string(),f.archive_entries.to_string(),FULL_REPORT_NAME_IN_REPORT.into()]); }
    d.sections.push(fs);
    let mut det=ReportSection{heading:"三、每次备份事件的逐项目明细".into(),..Default::default()};
    det.headers=["备份ID","创建时间","类型","事件备注","项目类别","项目标签","账号","服务器","角色","插件","原根类型","相对_retail_路径","文件数","字节","SHA-256","链接目标"].iter().map(|s|s.to_string()).collect();
    for b in backups { for it in &b.items { for r in &it.roots {
        det.rows.push(vec![b.id.clone(),b.created_at.clone(),b.operation.clone(),b.note.clone(),it.category.clone(),it.label.clone(),it.account.clone().unwrap_or_default(),it.realm.clone().unwrap_or_default(),it.character.clone().unwrap_or_default(),it.plugin.clone().unwrap_or_default(),r.original_kind.clone(),r.relative_path.clone(),r.file_count.to_string(),r.bytes.to_string(),r.sha256.clone().unwrap_or_default(),r.link_target.clone().unwrap_or_default()]);
    }}}
    d.sections.push(det);
    let mut logs=ReportSection{heading:"四、D账号同步 / S角色语义同步 逐项变更日志".into(),..Default::default()}; logs.headers=["备份ID","日期","来源快照","处理对象账号/目标","相对文件","处理结果"].iter().map(|s|s.to_string()).collect();
    for b in backups { for l in &b.writeback_log { logs.rows.push(vec![b.id.clone(),b.created_at.clone(),b.sync_source.clone().unwrap_or_default(),l.source.clone(),l.relative_file.clone(),l.outcome.clone()]); } }
    if logs.rows.is_empty() { logs.paragraphs.push("当前保留的备份事件没有 D/S 类型逐项变更日志。".into()); }
    d.sections.push(logs);
    d
}
const FULL_REPORT_NAME_IN_REPORT:&str="WTFKeeper_全量备份报告.pdf";

pub fn csv_rows_restore(backups:&[BackupManifest],fulls:&[FullBackupInfo])->(Vec<String>,Vec<Vec<String>>){
    let headers=["事件类型","备份ID或归档文件","创建时间","操作","状态","事件备注","项目类别","项目标签","账号","服务器","角色","插件","原根类型","相对路径或归档路径","文件数","字节","SHA256或归档路径","链接目标或归档ID","D写回日志数","D写回日志内容"].iter().map(|s|s.to_string()).collect();
    let mut rows=Vec::new();
    for b in backups { let logs=b.writeback_log.iter().map(|l|format!("[{}] {} => {}",l.source,l.relative_file,l.outcome)).collect::<Vec<_>>().join(" | ");
        if b.items.is_empty(){rows.push(vec!["备份事件".into(),b.id.clone(),b.created_at.clone(),b.operation.clone(),b.status.clone(),b.note.clone(),"（无项目）".into(),"".into(),"".into(),"".into(),"".into(),"".into(),"".into(),"".into(),"0".into(),"0".into(),"".into(),"".into(),b.writeback_log.len().to_string(),logs.clone()]);}
        for it in &b.items { for r in &it.roots { rows.push(vec!["逐项快照".into(),b.id.clone(),b.created_at.clone(),b.operation.clone(),b.status.clone(),b.note.clone(),it.category.clone(),it.label.clone(),it.account.clone().unwrap_or_default(),it.realm.clone().unwrap_or_default(),it.character.clone().unwrap_or_default(),it.plugin.clone().unwrap_or_default(),r.original_kind.clone(),r.relative_path.clone(),r.file_count.to_string(),r.bytes.to_string(),r.sha256.clone().unwrap_or_default(),r.link_target.clone().unwrap_or_default(),b.writeback_log.len().to_string(),logs.clone()]); }}
    }
    for f in fulls { rows.push(vec!["全量ZIP归档".into(),f.file_name.clone(),f.created_text.clone(),"F".into(),"已归档".into(),"Interface + WTF + Fonts + 内嵌PDF清单".into(),"全量配置".into(),f.file_name.clone(),"".into(),"".into(),"".into(),"".into(),"ZIP文件".into(),f.path.to_string_lossy().to_string(),"".into(),f.bytes.to_string(),"".into(),f.id.clone(),"0".into(),"".into()]); }
    (headers,rows)
}
