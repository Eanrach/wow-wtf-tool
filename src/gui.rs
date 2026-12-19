use crate::backup::{enforce_startup_retention, list_backups, restore_items, validate_backup_location};
use crate::full_backup::{create_full_backup, list_full_backups, restore_full_backup};
use crate::i18n::{set_language, tr, Lang};
use crate::model::*;
use crate::operations::*;
use crate::report::*;
use crate::scanner::*;
use crate::util::{fmt_unix, human_bytes};
use eframe::egui::{self, Align, Color32, FontData, FontDefinitions, FontFamily, Layout, RichText, TextStyle};
use egui_extras::{Column, TableBuilder};
use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

#[derive(Clone, Debug, PartialEq, Eq)]
enum Pending { A, B, C, D, Restore, SyncRoles, FullBackup, FullRestore(String) }

enum SyncMessage { Progress(SyncProgress), Done(Result<OpResult,String>) }

#[derive(Clone, Copy)]
struct Palette {
    bg: Color32, panel: Color32, card: Color32, status_bg: Color32,
    text: Color32, muted: Color32, heading: Color32,
    info_bg: Color32, info_fg: Color32,
    success_bg: Color32, success_fg: Color32,
    warning_bg: Color32, warning_fg: Color32,
    danger_bg: Color32, danger_fg: Color32,
    accent: Color32, accent_fg: Color32,
    danger_btn: Color32, danger_btn_fg: Color32,
    button: Color32, button_hover: Color32,
    top_bg: Color32, top_text: Color32, top_muted: Color32, link: Color32,
    border: Color32, stripe: Color32, input_bg: Color32,
}

fn palette(dark: bool) -> Palette {
    if dark {
        // Dark palette: light text on dark surfaces; action buttons use dark text on bright fills.
        Palette {
            bg: Color32::from_rgb(14, 21, 29), panel: Color32::from_rgb(23, 36, 49), card: Color32::from_rgb(24, 38, 52), status_bg: Color32::from_rgb(23, 36, 49),
            text: Color32::from_rgb(243, 247, 251), muted: Color32::from_rgb(185, 202, 218), heading: Color32::from_rgb(143, 220, 235),
            info_bg: Color32::from_rgb(23, 52, 74), info_fg: Color32::from_rgb(219, 242, 255),
            success_bg: Color32::from_rgb(22, 60, 44), success_fg: Color32::from_rgb(199, 244, 218),
            warning_bg: Color32::from_rgb(74, 52, 17), warning_fg: Color32::from_rgb(255, 228, 163),
            danger_bg: Color32::from_rgb(77, 34, 27), danger_fg: Color32::from_rgb(255, 215, 205),
            accent: Color32::from_rgb(57, 184, 205), accent_fg: Color32::from_rgb(4, 26, 32),
            danger_btn: Color32::from_rgb(231, 116, 63), danger_btn_fg: Color32::from_rgb(25, 12, 6),
            button: Color32::from_rgb(37, 57, 75), button_hover: Color32::from_rgb(49, 78, 100),
            top_bg: Color32::from_rgb(10, 32, 48), top_text: Color32::from_rgb(248, 252, 255), top_muted: Color32::from_rgb(199, 222, 237), link: Color32::from_rgb(111, 224, 250),
            border: Color32::from_rgb(58, 83, 104), stripe: Color32::from_rgb(20, 31, 43), input_bg: Color32::from_rgb(10, 17, 24),
        }
    } else {
        Palette {
            bg: Color32::from_rgb(246, 248, 251), panel: Color32::from_rgb(232, 240, 246), card: Color32::from_rgb(251, 253, 255), status_bg: Color32::from_rgb(227, 235, 241),
            text: Color32::from_rgb(23, 34, 46), muted: Color32::from_rgb(71, 88, 105), heading: Color32::from_rgb(26, 75, 98),
            info_bg: Color32::from_rgb(220, 234, 244), info_fg: Color32::from_rgb(25, 79, 105),
            success_bg: Color32::from_rgb(220, 239, 229), success_fg: Color32::from_rgb(32, 91, 58),
            warning_bg: Color32::from_rgb(255, 240, 201), warning_fg: Color32::from_rgb(118, 83, 13),
            danger_bg: Color32::from_rgb(252, 228, 214), danger_fg: Color32::from_rgb(131, 59, 25),
            accent: Color32::from_rgb(15, 107, 120), accent_fg: Color32::from_rgb(255, 255, 255),
            danger_btn: Color32::from_rgb(156, 68, 30), danger_btn_fg: Color32::from_rgb(255, 255, 255),
            button: Color32::from_rgb(225, 234, 241), button_hover: Color32::from_rgb(211, 225, 235),
            top_bg: Color32::from_rgb(22, 54, 78), top_text: Color32::from_rgb(255, 255, 255), top_muted: Color32::from_rgb(201, 222, 235), link: Color32::from_rgb(0, 78, 130),
            border: Color32::from_rgb(199, 212, 223), stripe: Color32::from_rgb(238, 243, 247), input_bg: Color32::from_rgb(255, 255, 255),
        }
    }
}

fn apply_theme(ctx: &egui::Context, p: Palette, dark: bool) {
    let mut v = if dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    v.override_text_color = Some(p.text);
    v.panel_fill = p.bg; v.window_fill = p.card; v.extreme_bg_color = p.input_bg;
    v.faint_bg_color = p.stripe;
    v.selection.bg_fill = p.accent; v.selection.stroke.color = p.accent_fg;
    v.hyperlink_color = p.link;
    v.window_stroke = egui::Stroke::new(1.0_f32, p.border);
    v.widgets.noninteractive.bg_fill = p.panel;
    v.widgets.noninteractive.fg_stroke.color = p.text;
    v.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0_f32, p.border);
    v.widgets.inactive.bg_fill = p.button; v.widgets.inactive.weak_bg_fill = p.button;
    v.widgets.inactive.fg_stroke.color = p.text;
    v.widgets.hovered.bg_fill = p.button_hover; v.widgets.hovered.weak_bg_fill = p.button_hover;
    v.widgets.hovered.fg_stroke.color = p.text;
    // `RichText::strong()` resolves through widgets.active.text_color(). Keep that
    // equal to the high-contrast body text; selected/action buttons set their own
    // explicit foreground so they remain readable on accent fills.
    v.widgets.active.bg_fill = p.button_hover; v.widgets.active.weak_bg_fill = p.button_hover;
    v.widgets.active.fg_stroke.color = p.text;
    v.widgets.open.bg_fill = p.button_hover; v.widgets.open.fg_stroke.color = p.text;
    ctx.set_visuals(v);
}

fn action_button<'a>(label: impl Into<String>, p: Palette, danger: bool) -> egui::Button<'a> {
    let (fill, fg) = if danger { (p.danger_btn, p.danger_btn_fg) } else { (p.accent, p.accent_fg) };
    egui::Button::new(RichText::new(label.into()).strong().color(fg)).fill(fill).corner_radius(6)
}

/// Case-insensitive fuzzy matching for filters. Each whitespace-separated token
/// must match as an ordered character subsequence; all tokens must match (AND).
/// This allows partial words, initials and Chinese characters without needing
/// exact contiguous spelling.
fn fuzzy_tokens_match(haystack_lower:&str, query:&str)->bool {
    let hay:Vec<char>=haystack_lower.chars().collect();
    query.split_whitespace().all(|token|{
        let mut pos=0usize;
        for want in token.to_lowercase().chars() {
            let mut found=false;
            while pos<hay.len() { let got=hay[pos];pos+=1;if got==want{found=true;break;} }
            if !found{return false;}
        }
        true
    })
}

fn fuzzy_hit(query:&str,fields:&[&str])->bool {
    if query.trim().is_empty(){return true;}
    fuzzy_tokens_match(&fields.join("\n").to_lowercase(),query)
}

fn filter_bar(ui:&mut egui::Ui,p:Palette,search:&mut String,filter:&mut usize,labels:&[&str],id:&str,hint:&str)->bool {
    let mut changed=false;
    ui.horizontal_wrapped(|ui|{
        ui.label(RichText::new(tr("模糊搜索")).strong().color(p.heading));
        if ui.add(egui::TextEdit::singleline(search).hint_text(hint).desired_width(300.0)).changed(){changed=true;}
        if !search.is_empty()&&ui.button(tr("清除")).clicked(){search.clear();changed=true;}
        ui.separator();
        ui.label(RichText::new(tr("筛选")).strong().color(p.heading));
        let current=labels.get(*filter).copied().unwrap_or(labels[0]);
        egui::ComboBox::from_id_salt(id).selected_text(current).width(250.0).show_ui(ui,|ui|{
            for(i,l)in labels.iter().enumerate(){if ui.selectable_value(filter,i,*l).changed(){changed=true;}}
        });
    });
    changed
}

pub struct WtfApp {
    env: Environment,
    wtf_field: String,
    backup_field: String,
    tab: Tab,
    scan_a: Option<ScanA>,
    scan_b: Option<ScanB>,
    scan_c: Option<ScanC>,
    scan_d: Option<ScanD>,
    threshold_days: u64,
    d_source: String,
    d_targets: HashSet<String>,
    d_writeback: bool,
    d_policy: usize,
    backups: Vec<BackupManifest>,
    full_backups: Vec<FullBackupInfo>,
    role_sync_source: String,
    role_sync_targets: HashSet<String>,
    restore_selected: HashSet<String>,
    pending: Option<Pending>,
    confirm_ok: bool,
    last_result: Option<OpResult>,
    status: String,
    dark_mode: bool,
    lang: Lang,
    search_a: String, filter_a: usize,
    search_roles: String, filter_roles: usize,
    search_full: String, filter_full: usize,
    search_b: String, filter_b: usize,
    search_c: String, filter_c: usize,
    search_d: String, filter_d: usize,
    search_restore: String, filter_restore: usize,
    search_help: String, filter_help: usize,
    plugin_selected: HashSet<String>, search_plugins: String, filter_plugins: usize,
    sync_task: Option<Receiver<SyncMessage>>, sync_progress: Option<SyncProgress>,
}

impl WtfApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        setup_fonts(&cc.egui_ctx);
        let mut style = (*cc.egui_ctx.style()).clone();
        style.text_styles.insert(TextStyle::Body, egui::FontId::new(14.5, FontFamily::Proportional));
        style.text_styles.insert(TextStyle::Button, egui::FontId::new(14.0, FontFamily::Proportional));
        style.text_styles.insert(TextStyle::Small, egui::FontId::new(12.0, FontFamily::Proportional));
        style.spacing.item_spacing = egui::vec2(8.0, 7.0);
        cc.egui_ctx.set_style(style);
        let env = Environment::detect();
        let startup_retention = enforce_startup_retention(&env);
        let mut app = Self {
            wtf_field: env.retail_root.to_string_lossy().to_string(),
            backup_field: env.backup_root.to_string_lossy().to_string(),
            env,
            tab: Tab::A,
            scan_a: None, scan_b: None, scan_c: None, scan_d: None,
            threshold_days: 180, d_source: String::new(), d_targets: HashSet::new(), d_writeback: true, d_policy: 0,
            backups: Vec::new(), full_backups: Vec::new(), role_sync_source: String::new(), role_sync_targets: HashSet::new(), restore_selected: HashSet::new(), pending: None, confirm_ok: false, last_result: None,
            status: tr("就绪。先只读扫描，勾选后才可执行清理/同步。").into(),
            dark_mode: true,
            lang:Lang::ZhCn,
            search_a:String::new(),filter_a:0,search_roles:String::new(),filter_roles:0,search_full:String::new(),filter_full:0,
            search_b:String::new(),filter_b:0,search_c:String::new(),filter_c:0,search_d:String::new(),filter_d:0,
            search_restore:String::new(),filter_restore:0,search_help:String::new(),filter_help:0,
            plugin_selected:HashSet::new(),search_plugins:String::new(),filter_plugins:0,sync_task:None,sync_progress:None,
        };
        app.rescan_all();
        match startup_retention {
            Ok(rep) if !rep.removed.is_empty() || !rep.errors.is_empty() => {
                let mut details = vec![format!("启动保留策略：{}", crate::backup::default_retention_note())];
                for id in &rep.removed { details.push(format!("已自动清理最旧快照：{id}")); }
                for e in &rep.errors { details.push(format!("警告：{e}")); }
                let title = if rep.errors.is_empty() { tr("启动自动清理旧备份完成") } else { tr("启动自动清理旧备份部分完成") };
                app.status = format!("已自动清理 {} 个最旧的同类型备份。", rep.removed.len());
                app.last_result = Some(OpResult { ok: rep.errors.is_empty(), title: title.into(), details, backup_id: None });
            }
            Err(e) => {
                app.status = format!("备份位置未通过安全校验：{e:#}");
                app.last_result = Some(OpResult::error(tr("备份位置不安全，写入/自动保留已禁用"), vec![format!("{e:#}"), format!("默认安全位置：{}", default_backup_root().display())]));
            }
            _ => {}
        }
        app
    }

    fn rescan_all(&mut self) {
        self.status = tr("正在只读扫描……").into();
        self.scan_a = Some(scan_a(&self.env));
        self.scan_b = Some(scan_b(&self.env));
        self.scan_c = Some(scan_c(&self.env, self.threshold_days));
        self.scan_d = Some(scan_d(&self.env));
        self.backups = list_backups(&self.env.backup_root);
        self.full_backups = list_full_backups(&self.env);
        if let Some(sa)=&self.scan_a {
            let first_wsv=sa.chars.iter().find(|c|c.active_count+c.backup_count>0).map(|c|crate::operations::char_key(c)).unwrap_or_else(||sa.chars.first().map(crate::operations::char_key).unwrap_or_default());
            if self.role_sync_source.is_empty() || !sa.chars.iter().any(|c| crate::operations::char_key(c)==self.role_sync_source) { self.role_sync_source=first_wsv; }
            self.role_sync_targets.retain(|k| sa.chars.iter().any(|c| &crate::operations::char_key(c)==k && crate::operations::char_key(c)!=self.role_sync_source && c.active_count+c.backup_count>0));
        }
        if self.d_source.is_empty() || !self.scan_d.as_ref().unwrap().accounts.iter().any(|a| a.account == self.d_source) {
            self.d_source = self.scan_d.as_ref().unwrap().accounts.first().map(|a| a.account.clone()).unwrap_or_default();
        }
        self.status = format!("扫描完成：{}。", now_text_simple());
    }

    fn refresh_backups(&mut self) { self.backups = list_backups(&self.env.backup_root); self.full_backups = list_full_backups(&self.env); }

    fn apply_paths(&mut self) {
        if self.sync_task.is_some(){self.status=tr("角色配置同步仍在后台运行，完成前不能切换扫描路径。").into();return;}
        let mut r = PathBuf::from(self.wtf_field.trim());
        if r.file_name().and_then(|s| s.to_str()) == Some("WTF") {
            if let Some(p) = r.parent() { r = p.to_path_buf(); }
        }
        let b = PathBuf::from(self.backup_field.trim());
        let candidate = Environment::from_retail(r, b).normalized();
        if let Err(e) = validate_backup_location(&candidate, &candidate.backup_root) {
            self.status = format!("备份目录不符合安全规则：{e:#}");
            self.last_result = Some(OpResult::error(tr("备份位置不安全（未应用新路径）"), vec![format!("{e:#}"), format!("建议使用专属默认目录：{}", default_backup_root().display())]));
            return;
        }
        self.env = candidate;
        self.d_source.clear(); self.d_targets.clear(); self.role_sync_source.clear(); self.role_sync_targets.clear(); self.restore_selected.clear(); self.pending = None;
        self.rescan_all();
    }

    fn selected_a(&self) -> Vec<String> {
        self.scan_a.as_ref().map(|s| s.chars.iter().filter(|c| c.candidate && c.checked).map(|c| format!("A:{}:{}:{}", c.account, c.realm, c.character)).collect()).unwrap_or_default()
    }
    fn selected_b(&self) -> Vec<String> { self.scan_b.as_ref().map(|s| s.residuals.iter().filter(|r| r.checked).map(|r| format!("B:{}", r.key)).collect()).unwrap_or_default() }
    fn selected_c(&self) -> Vec<String> { self.scan_c.as_ref().map(|s| s.addons.iter().filter(|a| a.checked).map(|a| format!("C:{}", a.folder)).collect()).unwrap_or_default() }
    fn selected_d(&self) -> Vec<String> { self.d_targets.iter().filter(|x| **x != self.d_source && self.d_source != "").cloned().collect() }

    fn execute_pending(&mut self, ctx: &egui::Context) {
        if self.sync_task.is_some(){self.status=tr("角色配置同步仍在后台运行，请等待进度完成后再执行其它写入操作。").into();return;}
        let Some(kind) = self.pending.take() else { return; };
        if !self.confirm_ok { self.pending = Some(kind); self.status = tr("必须先勾选确认项。").into(); return; }
        self.status = tr("正在执行备份/写入，请勿关闭游戏或本工具……").into();
        ctx.request_repaint();
        let result = match kind {
            Pending::A => cleanup_a(&self.env, self.scan_a.as_ref().unwrap(), &self.selected_a().into_iter().collect()),
            Pending::B => cleanup_b(&self.env, self.scan_b.as_ref().unwrap(), &self.selected_b().into_iter().collect()),
            Pending::C => cleanup_c(&self.env, self.scan_c.as_ref().unwrap(), &self.selected_c().into_iter().collect()),
            Pending::D => {
                let labels = ConflictPolicy::labels();
                sync_accounts_d(&self.env, &self.d_source, &self.selected_d(), self.d_writeback, ConflictPolicy::from_label(labels[self.d_policy % labels.len()]))
            }
            Pending::SyncRoles => {
                let mut targets:Vec<String>=self.role_sync_targets.iter().cloned().collect(); targets.sort();
                let Some(scan)=self.scan_a.as_ref() else{self.status=tr("角色扫描结果尚未准备好。").into();return;};
                let env=self.env.clone();let scan=scan.clone();let source_key=self.role_sync_source.clone();
                let (tx,rx)=mpsc::channel::<SyncMessage>();
                self.sync_task=Some(rx);self.sync_progress=Some(SyncProgress::indeterminate(tr("启动后台同步线程"),tr("正在准备源角色、目标角色与进度通道…")));self.confirm_ok=false;
                self.status=tr("角色配置同步正在后台运行：界面保持可响应，进度阶段与百分比显示在悬浮进度窗。").into();
                let repaint=ctx.clone();
                std::thread::spawn(move||{
                    let progress_tx=tx.clone();
                    let result=sync_characters_s_with_progress(&env,&scan,&source_key,&targets,|pg|{let _=progress_tx.send(SyncMessage::Progress(pg));repaint.request_repaint();});
                    let _=tx.send(SyncMessage::Done(result.map_err(|e|format!("{e:#}"))));repaint.request_repaint();
                });
                return;
            }
            Pending::FullBackup => create_full_backup(&self.env).map(|info| OpResult::success(tr("全量配置 ZIP 备份完成"),vec![format!("已生成单个 ZIP 归档：{}",info.path.display()),format!("归档大小 {}，共 {} 个条目；包含 Interface/、WTF/、Fonts/ 以及压缩前生成的 PDF 清单 {}。",human_bytes(info.bytes),info.archive_entries,crate::full_backup::FULL_REPORT_NAME)],Some(info.file_name))),
            Pending::FullRestore(ref file) => restore_full_backup(&self.env,file),
            Pending::Restore => {
                let mut by_session: std::collections::BTreeMap<String, Vec<String>> = Default::default();
                for k in &self.restore_selected {
                    if let Some((sid, iid)) = k.split_once("::") { by_session.entry(sid.to_string()).or_default().push(iid.to_string()); }
                }
                if by_session.is_empty() { Ok(OpResult::error(tr("没有勾选恢复项"), vec![tr("请到“备份恢复”页勾选角色、插件或账号项目。").into()])) }
                else {
                    let mut all_details = Vec::new(); let mut ok = true; let mut last_id = None;
                    for (sid, ids) in by_session { match restore_items(&self.env, &sid, &ids) { Ok(r) => { ok &= r.ok; all_details.extend(r.details); last_id=r.backup_id; }, Err(e)=>{ ok=false; all_details.push(format!("{sid}: {e:#}")); } } }
                    Ok(OpResult { ok, title: if ok { tr("恢复完成并已校验").into() } else { tr("部分恢复失败").into() }, details: all_details, backup_id: last_id })
                }
            }
        };
        match result {
            Ok(r) => { self.status = format!("{}：{}", if r.ok { tr("成功") } else { tr("未执行/需处理") }, r.title); self.last_result = Some(r); self.confirm_ok=false; self.restore_selected.clear(); self.rescan_all(); }
            Err(e) => { self.status = format!("操作失败：{e:#}"); self.last_result = Some(OpResult::error(tr("操作失败（备份已保留，请查看错误）"), vec![format!("{e:#}")])); self.confirm_ok=false; self.refresh_backups(); }
        }
    }

    /// Drain progress/done messages from the background role-sync worker. The worker
    /// never borrows GUI state; it owns cloned scan/environment values and sends plain
    /// progress records over a channel, so the egui event loop keeps repainting.
    fn poll_sync(&mut self,ctx:&egui::Context){
        if self.sync_task.is_none(){return;}
        let mut messages=Vec::new();
        if let Some(rx)=&self.sync_task{while let Ok(m)=rx.try_recv(){messages.push(m);}}
        let mut done:Option<Result<OpResult,String>>=None;
        for m in messages{match m{SyncMessage::Progress(pg)=>self.sync_progress=Some(pg),SyncMessage::Done(r)=>done=Some(r)}}
        if let Some(result)=done{
            self.sync_task=None;self.sync_progress=None;self.confirm_ok=false;
            match result{
                Ok(r)=>{self.status=format!("{}：{}",if r.ok{tr("成功")}else{tr("未执行/需处理")},r.title);self.last_result=Some(r);self.restore_selected.clear();self.rescan_all();}
                Err(e)=>{self.status=format!("操作失败：{e}");self.last_result=Some(OpResult::error(tr("角色配置同步失败（原备份保留，请查看恢复页）"),vec![e]));self.refresh_backups();}
            }
        }
        if self.sync_task.is_some(){ctx.request_repaint_after(Duration::from_millis(80));}
    }

    fn sync_progress_window(&self,ctx:&egui::Context){
        let Some(pg)=&self.sync_progress else{return;};
        let p=palette(self.dark_mode);
        egui::Window::new(tr("角色配置同步 · 后台运行")).title_bar(false).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER,[0.0,0.0]).fixed_size([620.0,230.0]).show(ctx,|ui|{
            ui.add_space(4.0);
            ui.label(RichText::new(tr("正在同步角色配置（后台线程）")).size(20.0).strong().color(p.heading));
            ui.add_space(4.0);
            ui.label(RichText::new(&pg.stage).size(16.0).strong().color(p.text));
            ui.add_space(6.0);
            if let Some(fraction)=pg.fraction(){
                ui.add(egui::ProgressBar::new(fraction).show_percentage().desired_width(590.0).fill(p.accent));
                ui.label(RichText::new(format!("{} / {}  ({:.1}%)",pg.current,pg.total,fraction*100.0)).color(p.text));
            }else{
                ui.add(egui::ProgressBar::new(0.5).animate(true).desired_width(590.0).fill(p.accent));
                ui.label(RichText::new(tr("该阶段工作量未知，进度条动态滚动；后台仍在处理，不是卡死。")).color(p.text));
            }
            ui.add_space(4.0);
            ui.label(RichText::new(&pg.detail).color(p.muted));
            ui.add_space(3.0);
            ui.label(RichText::new(tr("界面保持可响应；写入期间请勿关闭游戏/工具。S 备份完成前不会改动目标文件。")).small().color(p.muted));
        });
    }

    fn export(&mut self, format: &str, csv_kind: Option<(&str, &str)>) {
        if self.tab==Tab::Plugins&&self.plugin_selected.is_empty(){self.status=tr("请先在“已安装插件”页勾选要生成报表的插件项目（可全选当前筛选）。").into();return;}
        let selected_plugins=if self.tab==Tab::Plugins{self.selected_plugin_entries()}else{Vec::new()};
        let base = match self.tab { Tab::A=>tr("A_角色配置审计"), Tab::Plugins=>tr("P_已安装插件报表"), Tab::RoleSync=>tr("S_角色配置同步"), Tab::Full=>tr("F_全量配置备份"), Tab::B=>tr("B_已删除插件SV残留"), Tab::C=>tr("C_长期未用插件"), Tab::D=>tr("D_账号级SavedVariables"), Tab::Restore=>tr("备份与恢复事件明细"), Tab::Help=>tr("WTF_Keeper说明") };
        let ext = match format { "md"=>"md", "csv"=>"csv", _=>"pdf" };
        let filename = format!("{base}.{ext}");
        let Some(path) = rfd::FileDialog::new().set_file_name(&filename).add_filter(format.to_ascii_uppercase(), &[ext]).save_file() else { return; };
        let mut path = path.to_string_lossy().to_string();
        if !path.to_ascii_lowercase().ends_with(&format!(".{ext}")) { path.push('.'); path.push_str(ext); }
        let res = if format == "csv" {
            if let Some((kind, _)) = csv_kind {
                if kind=="R"||kind=="F" {
                    let (headers,rows)=csv_rows_restore(&self.backups,&self.full_backups);
                    write_csv(&path,&headers,&rows)
                } else {
                let (headers, rows) = match kind {
                    "A" => csv_rows_a(self.scan_a.as_ref().unwrap()), "B" => csv_rows_b(self.scan_b.as_ref().unwrap()),
                    "S" => csv_rows_a(self.scan_a.as_ref().unwrap()),
                    "P" => csv_rows_plugins(&selected_plugins),
                    "C" => csv_rows_c(self.scan_c.as_ref().unwrap()), "D" => csv_rows_d(self.scan_d.as_ref().unwrap()),
                    _ => (vec![], vec![]),
                };
                write_csv(&path, &headers, &rows)
                }
            } else { write_report(&path, &doc_restore(&self.backups,&self.full_backups)) }
        } else {
            let doc = match self.tab { Tab::A=>doc_a(self.scan_a.as_ref().unwrap()), Tab::Plugins=>doc_plugins(&selected_plugins), Tab::RoleSync=>{let mut d=doc_a(self.scan_a.as_ref().unwrap());d.title=tr("S · 角色配置同步 · 当前角色配置清单").into();d}, Tab::Full=>doc_restore(&self.backups,&self.full_backups), Tab::B=>doc_b(self.scan_b.as_ref().unwrap()), Tab::C=>doc_c(self.scan_c.as_ref().unwrap()), Tab::D=>doc_d(self.scan_d.as_ref().unwrap()), Tab::Restore=>doc_restore(&self.backups,&self.full_backups), Tab::Help=>help_doc() };
            write_report(&path, &doc)
        };
        match res { Ok(_)=>self.status=format!("报告已导出：{path}"), Err(e)=>self.status=format!("导出失败：{e:#}") }
    }

    fn selected_plugin_entries(&self)->Vec<PluginCatalogEntry>{
        let Some(scan)=&self.scan_c else{return Vec::new();};
        plugin_catalog(scan).into_iter().filter(|p|self.plugin_selected.contains(&p.key)).collect()
    }
}

fn now_text_simple() -> String { chrono::Local::now().format("%H:%M:%S").to_string() }

fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    for p in ["C:\\Windows\\Fonts\\msyh.ttc", "C:\\Windows\\Fonts\\simhei.ttf", "C:\\Windows\\Fonts\\Deng.ttf", "C:\\Windows\\Fonts\\simsun.ttc"] {
        if let Ok(bytes) = fs::read(p) {
            fonts.font_data.insert("wtf_cjk".to_owned(), Arc::new(FontData::from_owned(bytes)));
            fonts.families.entry(FontFamily::Proportional).or_default().insert(0, "wtf_cjk".to_owned());
            fonts.families.entry(FontFamily::Monospace).or_default().push("wtf_cjk".to_owned());
            break;
        }
    }
    ctx.set_fonts(fonts);
}

fn badge(ui: &mut egui::Ui, text: &str, bg: Color32, fg: Color32) {
    egui::Frame::new().fill(bg).corner_radius(6).inner_margin(egui::Margin::symmetric(9, 4)).show(ui, |ui| { ui.label(RichText::new(text).color(fg).strong()); });
}

fn card(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    let p=palette(ui.visuals().dark_mode);
    egui::Frame::group(ui.style()).fill(p.card).stroke(egui::Stroke::new(1.0_f32,p.border)).corner_radius(8).inner_margin(12.0).show(ui, |ui| { ui.set_width(ui.available_width()); add(ui); });
}

fn small_note(ui: &mut egui::Ui, text: &str) { let p=palette(ui.visuals().dark_mode); ui.label(RichText::new(text).size(12.5).color(p.muted)); }

impl eframe::App for WtfApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        set_language(self.lang);
        self.poll_sync(ctx);
        let p=palette(self.dark_mode); apply_theme(ctx,p,self.dark_mode);
        egui::TopBottomPanel::top("top").frame(egui::Frame::new().fill(p.top_bg).inner_margin(egui::Margin::symmetric(18, 10))).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("WTF KEEPER").size(24.0).strong().color(p.top_text));
                ui.label(RichText::new(tr("  魔兽世界正式服 · 配置审计 / 选择性清理 / 可逆恢复 / 角色与账号同步 / 全量备份")).size(14.0).color(p.top_muted));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button(RichText::new(if self.dark_mode {tr("切换浅色模式")} else {tr("切换暗色模式")}).strong()).clicked() { self.dark_mode=!self.dark_mode; }
                    if ui.add_enabled(self.sync_task.is_none(),egui::Button::new(RichText::new(tr("↻ 重新扫描全部")).strong().color(p.top_bg)).fill(p.top_muted)).clicked() { self.rescan_all(); }
                    egui::ComboBox::from_id_salt("interface_language").selected_text(self.lang.native_name()).width(118.0).show_ui(ui,|ui|{for lang in Lang::ALL{ui.selectable_value(&mut self.lang,lang,lang.native_name());}});
                    ui.label(RichText::new(tr("界面语言")).strong().color(p.top_muted));
                    ui.label(RichText::new(format!("v{} · 本地离线 · 写入前双重确认", APP_VERSION)).small().color(p.top_muted));
                });
            });
        });
        egui::TopBottomPanel::top("paths").frame(egui::Frame::new().fill(p.panel).inner_margin(egui::Margin::symmetric(18, 8))).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(tr("正式服 _retail_ 路径")).strong());
                ui.add(egui::TextEdit::singleline(&mut self.wtf_field).desired_width(410.0));
                if ui.button(tr("选择…")).clicked() { if let Some(p)=rfd::FileDialog::new().pick_folder() { self.wtf_field=p.to_string_lossy().to_string(); } }
                ui.separator();
                ui.label(RichText::new(tr("备份根目录")).strong());
                ui.add(egui::TextEdit::singleline(&mut self.backup_field).desired_width(390.0)).on_hover_text(tr("默认 %LOCALAPPDATA%\\WTFKeeper\\Backups；禁止游戏安装目录、工具EXE所在目录及其子目录。"));
                if ui.button(tr("选择…")).clicked() { if let Some(p)=rfd::FileDialog::new().pick_folder() { self.backup_field=p.to_string_lossy().to_string(); } }
                if ui.button(tr("应用并扫描")).clicked() { self.apply_paths(); }
            });
            ui.horizontal(|ui| {
                let ok = self.env.wtf_root.is_dir();
                if ok {badge(ui,tr("WTF 已连接"),p.success_bg,p.success_fg);}else{badge(ui,tr("WTF 未找到"),p.danger_bg,p.danger_fg);}
                ui.label(RichText::new(format!("WTF: {}", self.env.wtf_root.display())).small());
                ui.label(RichText::new(format!("备份: {}", self.env.backup_root.display())).small());
            });
        });
        egui::TopBottomPanel::bottom("status").frame(egui::Frame::new().fill(p.status_bg).inner_margin(egui::Margin::symmetric(16, 7))).show(ctx, |ui| {
            ui.horizontal(|ui| { ui.label(RichText::new(tr("状态")).strong()); ui.label(&self.status); });
            if let Some(r)=self.last_result.clone() {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(if r.ok {"✔"} else {"!"} ).color(if r.ok {p.success_fg} else {p.danger_fg}).strong());
                    ui.label(RichText::new(&r.title).strong());
                    if let Some(id)=&r.backup_id { ui.label(RichText::new(format!("备份 {id}")).monospace().small()); }
                    ui.label(RichText::new(format!("（{} 条详情，报告页/下方可看）", r.details.len())).small());
                });
            }
        });
        egui::CentralPanel::default().frame(egui::Frame::new().fill(p.bg).inner_margin(egui::Margin::symmetric(18, 12))).show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                for (tab,label) in [(Tab::A,tr("A  角色配置与失效角色")),(Tab::Plugins,tr("P  已安装插件列表")),(Tab::RoleSync,tr("S  角色配置同步")),(Tab::Full,tr("F  全量配置备份")),(Tab::B,tr("B  已删除插件残留")),(Tab::C,tr("C  长期未用插件")),(Tab::D,tr("D  账号级SV同步")),(Tab::Restore,tr("备份与恢复")),(Tab::Help,tr("说明 / 安全边界"))] {
                    let selected = self.tab == tab;
                    let b = egui::Button::new(RichText::new(label).strong().color(if selected {p.accent_fg} else {p.text})).fill(if selected {p.accent} else {p.button}).corner_radius(7);
                    if ui.add(b).clicked() { self.tab = tab; }
                }
            });
            ui.add_space(7.0);
            ui.separator();
            ui.add_space(5.0);
            match self.tab { Tab::A=>self.view_a(ui), Tab::Plugins=>self.view_plugins(ui), Tab::RoleSync=>self.view_role_sync(ui), Tab::Full=>self.view_full(ui), Tab::B=>self.view_b(ui), Tab::C=>self.view_c(ui), Tab::D=>self.view_d(ui), Tab::Restore=>self.view_restore(ui), Tab::Help=>self.view_help(ui) }
            ui.add_space(12.0);
            if let Some(r)=&self.last_result {
                egui::CollapsingHeader::new(format!("最近一次操作结果：{}", r.title)).default_open(!r.ok).show(ui, |ui| {
                    egui::ScrollArea::vertical().max_height(150.0).show(ui, |ui| { for d in &r.details { ui.label(RichText::new(d).monospace().small()); } });
                });
            }
        });
        self.modal(ctx);
        if self.sync_task.is_some(){self.sync_progress_window(ctx);}
    }
}

impl WtfApp {
    fn export_bar(&mut self, ui: &mut egui::Ui, csv: Option<(&str,&str)>) {
        ui.horizontal(|ui| {
            ui.label(RichText::new(tr("导出报告（仅允许）")).small().strong());
            if ui.button("Markdown").clicked() { self.export("md", None); }
            if ui.button("CSV").clicked() { self.export("csv", csv); }
            if ui.button("PDF").clicked() { self.export("pdf", None); }
            ui.label(RichText::new(tr("不输出 docx/xlsx/html，只生成 .md / .csv / .pdf")).small().color(palette(ui.visuals().dark_mode).muted));
        });
    }
    fn view_a(&mut self, ui: &mut egui::Ui) {
        let p=palette(self.dark_mode);
        let Some(snapshot)=self.scan_a.as_ref() else { return; };
        let total=snapshot.chars.len(); let candidates=snapshot.chars.iter().filter(|c|c.candidate).count(); let active:usize=snapshot.chars.iter().map(|c|c.active_count).sum(); let baks:usize=snapshot.chars.iter().map(|c|c.backup_count).sum(); let bytes:u64=snapshot.chars.iter().map(|c|c.active_bytes+c.backup_bytes).sum();
        ui.horizontal_wrapped(|ui| { badge(ui,&format!("角色目录 {total}"),p.info_bg,p.info_fg); badge(ui,&format!("活动 .lua {active}"),p.success_bg,p.success_fg); badge(ui,&format!(".lua.bak {baks}"),p.info_bg,p.info_fg); badge(ui,&format!("疑似失效候选 {candidates}"),if candidates>0 {p.danger_bg} else {p.success_bg},if candidates>0 {p.danger_fg} else {p.success_fg}); ui.label(RichText::new(format!("逐角色总占用 {}",human_bytes(bytes))).color(p.text)); });
        ui.add_space(4.0);
        self.export_bar(ui, Some(("A","role_configs")));
        small_note(ui,tr("每一步：只读扫描 → 你核对并勾选候选 → 点击清理 → 再次确认 → 先备份校验再删除 → 失败自动回滚。未勾选的现存角色永远不会被删。"));
        filter_bar(ui,p,&mut self.search_a,&mut self.filter_a,&[tr("全部角色"),tr("仅疑似失效候选"),tr("现存 / 可能现存"),tr("不确定 / 名册异常"),tr("无 SavedVariables"),tr("已勾选")],"filter_a",tr("角色名、子账号、服务器、状态、证据、GUID…"));
        ui.add_space(5.0);
        let Some(scan)=self.scan_a.as_mut() else { return; };
        let visible:Vec<usize>=scan.chars.iter().enumerate().filter(|(_,c)|{
            let status_ok=match self.filter_a {1=>c.candidate,2=>c.status.starts_with("现存")||c.status.starts_with("可能现存"),3=>!c.candidate&&!c.status.starts_with("现存")&&!c.status.starts_with("可能现存")&&c.active_count+c.backup_count>0,4=>c.active_count+c.backup_count==0,5=>c.checked,_=>true};
            status_ok&&fuzzy_hit(&self.search_a,&[&c.account,&c.realm,&c.character,&c.status,&c.evidence,c.guid.as_deref().unwrap_or(""),&c.latest_text])
        }).map(|(i,_)|i).collect();
        ui.horizontal_wrapped(|ui|{ui.label(RichText::new(format!("显示 {} / {} 个角色",visible.len(),total)).strong().color(p.text));if visible.is_empty(){small_note(ui,tr("当前搜索/筛选没有匹配项；可清除搜索或切回“全部角色”。"));}});
        let mut do_clean=false;
        let table_max_h=(ui.available_height()-170.0).max(150.0);
        egui::ScrollArea::horizontal().id_salt("outer_a").auto_shrink([false,true]).show(ui,|ui|{
            let table=TableBuilder::new(ui).id_salt("sticky_table_a").striped(true).resizable(false).vscroll(true).max_scroll_height(table_max_h).auto_shrink([false,false]).cell_layout(Layout::left_to_right(Align::Center))
                .column(Column::exact(42.0)).column(Column::exact(104.0)).column(Column::exact(86.0)).column(Column::exact(112.0)).column(Column::exact(400.0)).column(Column::exact(112.0)).column(Column::exact(46.0)).column(Column::exact(46.0)).column(Column::exact(74.0)).column(Column::exact(136.0)).column(Column::exact(136.0))
                .header(34.0,|mut header|{for h in [tr("选择"),tr("子账号"),tr("服务器"),tr("角色"),tr("状态 / 判定证据"),"GUID","活动",tr("备份"),tr("大小"),tr("最近写入"),tr("最后Seen")]{header.col(|ui|{ui.label(RichText::new(h).strong().color(p.heading));});}});
            table.body(|body|{
                let n=visible.len();
                body.heterogeneous_rows(std::iter::repeat(84.0).take(n),|mut row|{
                    let c=&mut scan.chars[visible[row.index()]];
                    row.col(|ui|{ui.add_enabled(c.candidate,egui::Checkbox::new(&mut c.checked,""));});
                    row.col(|ui|{ui.label(RichText::new(&c.account).color(p.text));});
                    row.col(|ui|{ui.label(RichText::new(&c.realm).color(p.text));});
                    row.col(|ui|{ui.label(RichText::new(&c.character).strong().color(p.text));});
                    row.col(|ui|{ui.vertical(|ui|{let color=if c.candidate {p.danger_fg} else if c.status.starts_with("现存") {p.success_fg} else {p.warning_fg};ui.label(RichText::new(&c.status).color(color).strong());ui.label(RichText::new(&c.evidence).small().color(p.muted));});});
                    row.col(|ui|{ui.label(RichText::new(c.guid.clone().unwrap_or_else(||"-".into())).color(p.text));});
                    row.col(|ui|{ui.label(RichText::new(c.active_count.to_string()).color(p.text));});
                    row.col(|ui|{ui.label(RichText::new(c.backup_count.to_string()).color(p.text));});
                    row.col(|ui|{ui.label(RichText::new(human_bytes(c.active_bytes+c.backup_bytes)).color(p.text));});
                    row.col(|ui|{ui.label(RichText::new(&c.latest_text).color(p.text));});
                    row.col(|ui|{ui.label(RichText::new(fmt_unix(c.last_seen)).color(p.text));});
                });
            });
        });
        let selected=self.selected_counts();
        ui.horizontal(|ui|{ ui.label(format!("已勾选 {} 个候选角色",selected.0)); if ui.add_enabled(selected.0>0,action_button(tr("备份并清理所选角色…"),p,true)).clicked() { do_clean=true; } small_note(ui,tr("将删除所选角色的整个逐角色目录（含其中的 .lua 与 .lua.bak）")); });
        if do_clean { self.pending=Some(Pending::A); self.confirm_ok=false; }
    }

    fn selected_counts(&self)->(usize,usize,usize){ (self.selected_a().len()+self.selected_b().len()+self.selected_c().len(),self.selected_b().len(),self.selected_c().len()) }

    fn view_b(&mut self, ui:&mut egui::Ui) {
        let p=palette(self.dark_mode);
        let (groups,total,claimed,builtin)=(self.scan_b.as_ref().map(|s|s.residuals.len()).unwrap_or(0),self.scan_b.as_ref().map(|s|s.total_artifacts).unwrap_or(0),self.scan_b.as_ref().map(|s|s.claimed_artifacts).unwrap_or(0),self.scan_b.as_ref().map(|s|s.builtin_artifacts).unwrap_or(0));
        ui.horizontal_wrapped(|ui|{ badge(ui,&format!("疑似已删/未安装分组 {groups}"),p.danger_bg,p.danger_fg); badge(ui,&format!("全部SV类文件 {total}"),p.info_bg,p.info_fg); ui.label(format!("已由已安装插件认领 {claimed} · Blizzard内置 {builtin} · 未认领 {}",total-claimed-builtin)); });
        self.export_bar(ui,Some(("B","residual_sv"))); small_note(ui,tr("B 检查文件基名找不到同名/同前缀已安装 AddOns 目录的 SavedVariables 与 .lua.bak（排除 Blizzard_* 内置）。未认领可能来自已删除/停用/改名插件或非惯例命名，始终由你判断。"));
        filter_bar(ui,p,&mut self.search_b,&mut self.filter_b,&[tr("全部残留分组"),tr("含活动 .lua"),tr("含 .lua.bak"),tr("涉及账号级"),tr("涉及逐角色"),tr("涉及全局"),tr("已勾选")],"filter_b",tr("插件 / SV 基名、文件名、路径、范围、说明…"));
        let Some(scan)=self.scan_b.as_mut() else {return;};
        let visible:Vec<usize>=scan.residuals.iter().enumerate().filter(|(_,r)|{
            let ok=match self.filter_b{1=>r.artifacts.iter().any(|a|a.kind.starts_with("活动")),2=>r.artifacts.iter().any(|a|a.kind.contains(".lua.bak")),3=>r.artifacts.iter().any(|a|a.scope=="账号级"),4=>r.artifacts.iter().any(|a|a.scope=="逐角色"),5=>r.artifacts.iter().any(|a|a.scope=="全局"),6=>r.checked,_=>true};
            if !ok{return false;}
            if self.search_b.trim().is_empty(){return true;}
            let mut fields:Vec<&str>=vec![&r.label,&r.note];for a in &r.artifacts{fields.push(&a.plugin);fields.push(&a.relative_path);fields.push(&a.scope);}
            fuzzy_hit(&self.search_b,&fields)
        }).map(|(i,_)|i).collect();
        ui.horizontal_wrapped(|ui|{ui.label(RichText::new(format!("显示 {} / {} 组残留",visible.len(),groups)).strong().color(p.text));if visible.is_empty(){small_note(ui,tr("当前搜索/筛选没有匹配项；可清除搜索或切回“全部残留分组”。"));}});
        let mut do_clean=false;
        let table_max_h=(ui.available_height()-170.0).max(150.0);
        egui::ScrollArea::horizontal().id_salt("outer_b").auto_shrink([false,true]).show(ui,|ui|{
            let table=TableBuilder::new(ui).id_salt("sticky_table_b").striped(true).resizable(false).vscroll(true).max_scroll_height(table_max_h).auto_shrink([false,false]).cell_layout(Layout::left_to_right(Align::Center))
                .column(Column::exact(48.0)).column(Column::exact(250.0)).column(Column::exact(54.0)).column(Column::exact(54.0)).column(Column::exact(92.0)).column(Column::exact(148.0)).column(Column::exact(140.0)).column(Column::exact(400.0))
                .header(34.0,|mut header|{for h in [tr("清理"),tr("插件 / SavedVariables 基名"),"活动",tr("备份"),tr("总字节"),tr("最近写入"),tr("涉及范围"),tr("说明")]{header.col(|ui|{ui.label(RichText::new(h).strong().color(p.heading));});}});
            table.body(|body|{
                let n=visible.len();
                body.heterogeneous_rows(std::iter::repeat(64.0).take(n),|mut row|{
                    let r=&mut scan.residuals[visible[row.index()]];
                    row.col(|ui|{ui.checkbox(&mut r.checked,"");});
                    row.col(|ui|{ui.label(RichText::new(&r.label).strong().color(p.text));});
                    row.col(|ui|{ui.label(RichText::new(r.active_count.to_string()).color(p.text));});
                    row.col(|ui|{ui.label(RichText::new(r.backup_count.to_string()).color(p.text));});
                    row.col(|ui|{ui.label(RichText::new(human_bytes(r.bytes)).color(p.text));});
                    row.col(|ui|{ui.label(RichText::new(&r.latest_text).color(p.text));});
                    row.col(|ui|{let mut scopes=Vec::new();for a in &r.artifacts{if !scopes.contains(&a.scope){scopes.push(a.scope.clone());}}ui.label(RichText::new(scopes.join("、")).color(p.text));});
                    row.col(|ui|{ui.label(RichText::new(&r.note).small().color(p.muted));});
                });
            });
        });
        let n=scan.residuals.iter().filter(|r|r.checked).count();
        ui.horizontal(|ui|{ ui.label(format!("已勾选 {n} 组残留插件")); if ui.add_enabled(n>0,action_button(tr("备份并清理所选残留…"),p,true)).clicked(){do_clean=true;} small_note(ui,tr("将按插件备份并删除其列出的账号级/逐角色/全局 SavedVariables 与备份文件")); });
        if do_clean {self.pending=Some(Pending::B);self.confirm_ok=false;}
    }

    fn view_c(&mut self, ui:&mut egui::Ui) {
        let p=palette(self.dark_mode);
        let mut threshold_changed=false;
        ui.horizontal(|ui|{ ui.label(tr("闲置阈值：至少")); if ui.add(egui::DragValue::new(&mut self.threshold_days).range(1..=3650).suffix(tr(" 天"))).changed(){threshold_changed=true;} ui.label(tr("未有 SavedVariables 写入")); });
        if threshold_changed { self.scan_c=Some(scan_c(&self.env,self.threshold_days)); }
        let (installed,cand,dirbytes)=(self.scan_c.as_ref().map(|s|s.total_installed).unwrap_or(0),self.scan_c.as_ref().map(|s|s.addons.iter().filter(|a|a.candidate).count()).unwrap_or(0),self.scan_c.as_ref().map(|s|s.addons.iter().filter(|a|a.candidate).map(|a|a.dir_bytes+a.config_bytes).sum::<u64>()).unwrap_or(0));
        ui.horizontal_wrapped(|ui|{badge(ui,&format!("已安装 {installed}"),p.info_bg,p.info_fg);badge(ui,&format!("≥{}天未观测到写入的候选 {}",self.threshold_days,cand),p.danger_bg,p.danger_fg);ui.label(format!("候选可释放约 {}",human_bytes(dirbytes)));});
        self.export_bar(ui,Some(("C","unused_addons"))); small_note(ui,tr("长期未用是最近 SavedVariables 写入时间代理，不是游戏内启用记录。清理 C 会备份并移除整个插件目录（Interface/AddOns/<目录>）及其全部已声明 SV 配置；按插件恢复可整体还原。"));
        filter_bar(ui,p,&mut self.search_c,&mut self.filter_c,&[tr("闲置候选（默认）"),tr("全部已安装插件"),tr("仅已勾选"),tr("无归属SV：按目录时间代理"),tr("闲置 ≥ 365 天"),tr("有归属SV的候选")],"filter_c",tr("插件目录、标题、版本、作者、SV名、活动依据…"));
        let Some(scan)=self.scan_c.as_mut() else{return;};
        let visible:Vec<usize>=scan.addons.iter().enumerate().filter(|(_,a)|{
            let ok=match self.filter_c{0=>a.candidate,1=>true,2=>a.candidate&&a.checked,3=>a.candidate&&a.artifacts.is_empty(),4=>a.candidate&&a.days_idle>=365,5=>a.candidate&&!a.artifacts.is_empty(),_=>a.candidate};
            if !ok{return false;}
            if self.search_c.trim().is_empty(){return true;}
            let mut fields:Vec<&str>=vec![&a.folder,&a.relative_dir,&a.title,&a.version,&a.author,&a.latest_text,&a.latest_source];for v in &a.saved_vars{fields.push(v);}for v in &a.saved_vars_per_char{fields.push(v);}for s in &a.artifacts{fields.push(&s.plugin);fields.push(&s.relative_path);fields.push(&s.scope);}
            fuzzy_hit(&self.search_c,&fields)
        }).map(|(i,_)|i).collect();
        ui.horizontal_wrapped(|ui|{ui.label(RichText::new(format!("显示 {} / {} 个已安装插件（闲置候选 {} 个）",visible.len(),installed,cand)).strong().color(p.text));if visible.is_empty(){small_note(ui,tr("当前搜索/筛选没有匹配项；可清除搜索或切回“闲置候选（默认）”。"));}});
        let mut do_clean=false;
        let table_max_h=(ui.available_height()-170.0).max(150.0);
        egui::ScrollArea::horizontal().id_salt("outer_c").auto_shrink([false,true]).show(ui,|ui|{
            let table=TableBuilder::new(ui).id_salt("sticky_table_c").striped(true).resizable(false).vscroll(true).max_scroll_height(table_max_h).auto_shrink([false,false]).cell_layout(Layout::left_to_right(Align::Center))
                .column(Column::exact(48.0)).column(Column::exact(170.0)).column(Column::exact(220.0)).column(Column::exact(88.0)).column(Column::exact(78.0)).column(Column::exact(244.0)).column(Column::exact(58.0)).column(Column::exact(58.0)).column(Column::exact(92.0)).column(Column::exact(92.0))
                .header(34.0,|mut header|{for h in [tr("清理"),tr("插件目录"),tr("标题"),tr("版本"),tr("闲置天数"),tr("最近活动依据"),tr("活动SV"),tr("备份SV"),tr("插件大小"),tr("配置大小")]{header.col(|ui|{ui.label(RichText::new(h).strong().color(p.heading));});}});
            table.body(|body|{
                let n=visible.len();
                body.heterogeneous_rows(std::iter::repeat(66.0).take(n),|mut row|{
                    let a=&mut scan.addons[visible[row.index()]];
                    row.col(|ui|{ui.add_enabled(a.candidate,egui::Checkbox::new(&mut a.checked,""));});
                    row.col(|ui|{ui.label(RichText::new(&a.folder).strong().color(p.text));});
                    row.col(|ui|{ui.label(RichText::new(&a.title).color(p.text));});
                    row.col(|ui|{ui.label(RichText::new(&a.version).color(p.text));});
                    row.col(|ui|{ui.label(RichText::new(a.days_idle.to_string()).strong().color(if a.candidate{p.danger_fg}else{p.muted}));});
                    row.col(|ui|{ui.vertical(|ui|{ui.label(RichText::new(&a.latest_text).color(p.text));ui.label(RichText::new(&a.latest_source).small().color(p.muted));});});
                    let ac=a.artifacts.iter().filter(|x|x.kind.starts_with("活动")).count();
                    row.col(|ui|{ui.label(RichText::new(ac.to_string()).color(p.text));});
                    row.col(|ui|{ui.label(RichText::new((a.artifacts.len()-ac).to_string()).color(p.text));});
                    row.col(|ui|{ui.label(RichText::new(human_bytes(a.dir_bytes)).color(p.text));});
                    row.col(|ui|{ui.label(RichText::new(human_bytes(a.config_bytes)).color(p.text));});
                });
            });
        });
        let n=scan.addons.iter().filter(|a|a.candidate&&a.checked).count();
        ui.horizontal(|ui|{ui.label(format!("已勾选 {n} 个闲置插件"));if ui.add_enabled(n>0,action_button(tr("备份并卸载所选插件…"),p,true)).clicked(){do_clean=true;}small_note(ui,tr("仅候选可勾选；先备份插件全目录 + SV，再删除，可按插件恢复"));});
        if do_clean{self.pending=Some(Pending::C);self.confirm_ok=false;}
    }

    fn view_d(&mut self, ui:&mut egui::Ui) {
        let p=palette(self.dark_mode);
        let Some(snapshot)=self.scan_d.as_ref() else{return;};
        let accounts=snapshot.accounts.clone();
        let linked=accounts.iter().filter(|a|a.link_kind!="普通目录").count(); let same=accounts.iter().filter(|a|a.sync_status.contains("完全相同")).count();
        ui.horizontal_wrapped(|ui|{badge(ui,&format!("子账号 {}",accounts.len()),p.info_bg,p.info_fg);badge(ui,&format!("链接 {}",linked),p.info_bg,p.info_fg);badge(ui,&format!("同文但未链接 {}",same),p.warning_bg,p.warning_fg);});
        self.export_bar(ui,Some(("D","account_sv"))); small_note(ui,tr("D 只处理 Account/<子账号>/SavedVariables。可选一个主账号作真实共享目录，其他目标账号改为指向它的 NTFS 目录联接（junction；无需管理员）。若目标已是其他位置的链接，本工具拒绝修改，先按账号恢复。"));
        filter_bar(ui,p,&mut self.search_d,&mut self.filter_d,&[tr("全部子账号"),tr("主账号（当前源）"),tr("已链接 / 非普通目录"),tr("同文但未链接"),tr("普通目录：独立内容"),tr("已选同步目标")],"filter_d",tr("子账号、目录类型、链接状态、指纹、实际路径…"));
        let visible:Vec<usize>=accounts.iter().enumerate().filter(|(_,a)|{
            let ok=match self.filter_d{1=>self.d_source==a.account,2=>a.link_kind!="普通目录",3=>a.link_kind=="普通目录"&&a.sync_status.contains("完全相同"),4=>a.link_kind=="普通目录"&&!a.sync_status.contains("完全相同"),5=>self.d_targets.contains(&a.account),_=>true};
            let path=a.resolved_path.to_string_lossy();ok&&fuzzy_hit(&self.search_d,&[&a.account,&a.link_kind,&a.sync_status,&a.fingerprint,&path])
        }).map(|(i,_)|i).collect();
        ui.horizontal_wrapped(|ui|{ui.label(RichText::new(format!("显示 {} / {} 个子账号",visible.len(),accounts.len())).strong().color(p.text));if visible.is_empty(){small_note(ui,tr("当前搜索/筛选没有匹配项；可清除搜索或切回“全部子账号”。"));}});
        let mut refresh=false;
        let table_max_h=(ui.available_height()-205.0).max(100.0);
        egui::ScrollArea::horizontal().id_salt("outer_d").auto_shrink([false,true]).show(ui,|ui|{
            let table=TableBuilder::new(ui).id_salt("sticky_table_d").striped(true).resizable(false).vscroll(true).max_scroll_height(table_max_h).auto_shrink([false,false]).cell_layout(Layout::left_to_right(Align::Center))
                .column(Column::exact(42.0)).column(Column::exact(48.0)).column(Column::exact(108.0)).column(Column::exact(124.0)).column(Column::exact(56.0)).column(Column::exact(94.0)).column(Column::exact(152.0)).column(Column::exact(320.0)).column(Column::exact(520.0))
                .header(34.0,|mut header|{for h in [tr("主"),tr("同步目标"),tr("子账号"),tr("目录类型"),tr("文件数"),tr("总字节"),tr("指纹前16"),tr("同步 / 链接状态"),tr("实际解析路径")]{header.col(|ui|{ui.label(RichText::new(h).strong().color(p.heading));});}});
            table.body(|body|{
                let n=visible.len();
                body.heterogeneous_rows(std::iter::repeat(68.0).take(n),|mut row|{
                    let a=&accounts[visible[row.index()]];
                    row.col(|ui|{ui.radio_value(&mut self.d_source,a.account.clone(),"");});
                    row.col(|ui|{let is_src=self.d_source==a.account;let mut target=self.d_targets.contains(&a.account);ui.add_enabled(!is_src,egui::Checkbox::new(&mut target,""));if target&&!is_src{self.d_targets.insert(a.account.clone());}else if is_src||!target{self.d_targets.remove(&a.account);}});
                    row.col(|ui|{ui.label(RichText::new(&a.account).strong().color(p.text));});
                    row.col(|ui|{ui.label(RichText::new(&a.link_kind).color(p.text));});
                    row.col(|ui|{ui.label(RichText::new(a.file_count.to_string()).color(p.text));});
                    row.col(|ui|{ui.label(RichText::new(human_bytes(a.bytes)).color(p.text));});
                    row.col(|ui|{ui.label(RichText::new(a.fingerprint.chars().take(16).collect::<String>()).monospace().color(p.text));});
                    row.col(|ui|{ui.label(RichText::new(&a.sync_status).color(p.text));});
                    row.col(|ui|{ui.label(RichText::new(a.resolved_path.to_string_lossy()).small().color(p.muted));});
                });
            });
        });
        ui.add_space(5.0);
        card(ui,|ui|{
            ui.horizontal(|ui|{ui.label(RichText::new(tr("同步选项")).strong());ui.checkbox(&mut self.d_writeback,tr("把所选目标账号原有活动 .lua 设置写回共享 SavedVariables"));});
            ui.horizontal(|ui|{ui.label(tr("文件冲突策略："));let labels=ConflictPolicy::labels();egui::ComboBox::from_id_salt("policy").selected_text(labels[self.d_policy%labels.len()]).width(270.0).show_ui(ui,|ui|{for(i,l)in labels.iter().enumerate(){ui.selectable_value(&mut self.d_policy,i,*l);}});});
            small_note(ui,tr("写回只比较/补充顶层活动 .lua（不含 .bak）。Newer：目标文件修改时间比当前共享文件新才覆盖；Target：按目标顺序覆盖；Source/只补缺失：冲突不覆盖。所有涉及主账号与目标的原目录先完整备份，链接失败自动回滚。"));
        });
        ui.add_space(5.0);
        let src=self.d_source.clone(); let targets=self.selected_d();
        ui.horizontal(|ui|{ ui.label(format!("主账号：{}    已选目标 {} 个",if src.is_empty(){tr("（未选择）")}else{&src},targets.len())); let enabled=!src.is_empty()&&!targets.is_empty(); if ui.add_enabled(enabled,action_button(tr("备份并链接同步所选账号…"),p,false)).clicked(){self.pending=Some(Pending::D);self.confirm_ok=false;} if ui.button(tr("刷新账号状态")).clicked(){refresh=true;} });
        if refresh { self.scan_d=Some(scan_d(&self.env)); }
    }

    fn view_plugins(&mut self, ui:&mut egui::Ui) {
        let p=palette(self.dark_mode);
        let Some(scan)=self.scan_c.as_ref() else{return;};
        let entries=plugin_catalog(scan);
        let total_folders=scan.addons.len();let merged=entries.iter().filter(|e|e.folders.len()>1).count();let extra_folders=total_folders.saturating_sub(entries.len());
        self.plugin_selected.retain(|k|entries.iter().any(|e|&e.key==k));
        ui.horizontal_wrapped(|ui|{badge(ui,&format!("已安装插件目录 {total_folders}"),p.info_bg,p.info_fg);badge(ui,&format!("按CurseForge项目/插件组 {} 个",entries.len()),p.success_bg,p.success_fg);badge(ui,&format!("多目录合并项目 {merged} 个（合并了 {extra_folders} 个额外目录）"),p.warning_bg,p.warning_fg);badge(ui,&format!("已勾选生成报表 {} 个",self.plugin_selected.len()),p.accent,p.accent_fg);});
        self.export_bar(ui,Some(("P","installed_plugins")));
        small_note(ui,tr("每个 CurseForge 项目只列一行：相同 X-Curse-Project-ID 的不同插件目录/模块会自动合并；无ID的子模块通过 RequiredDeps/Dependencies 继承主项目ID。简介优先 Notes-zhCN/Notes；类型优先 Category-zhCN/Category，缺失时用 Group 或加载/依赖属性推断。没有项目ID的项目给出 CurseForge 搜索链接并标注依据，不等于该插件不存在于 CurseForge。国内平台：本地TOC没有其插件编号，新手盒子用官方站内名称搜索链接；黑盒工坊打开官网（客户端内按插件名搜索）；网易DD打开官方插件库（内按插件名搜索），不冒充直达详情页。勾选项目后，上方 Markdown/CSV/PDF 仅导出所选插件。"));
        filter_bar(ui,p,&mut self.search_plugins,&mut self.filter_plugins,&[tr("全部插件项目"),tr("有 CurseForge 项目 ID（含继承）"),tr("无项目 ID / 搜索链接"),tr("多目录合并的同一项目"),tr("已勾选"),tr("TOC 未提供简介")],"filter_plugins",tr("插件名、目录/模块名、类型、简介、作者、版本、项目ID、CurseForge链接…"));
        let visible:Vec<usize>=entries.iter().enumerate().filter(|(_,e)|{
            let ok=match self.filter_plugins{1=>e.project_id.is_some(),2=>e.project_id.is_none(),3=>e.folders.len()>1,4=>self.plugin_selected.contains(&e.key),5=>e.description.starts_with("（TOC 未提供简介）"),_=>true};
            if !ok{return false;}
            let mut fields:Vec<&str>=vec![&e.name,&e.plugin_type,&e.description,&e.curseforge_url,&e.curseforge_status,&e.version,&e.author];if let Some(id)=&e.project_id{fields.push(id);}for f in &e.folders{fields.push(f);}for t in &e.title_variants{fields.push(t);}
            fuzzy_hit(&self.search_plugins,&fields)
        }).map(|(i,_)|i).collect();
        let visible_keys:Vec<String>=visible.iter().map(|i|entries[*i].key.clone()).collect();
        ui.horizontal_wrapped(|ui|{
            ui.label(RichText::new(format!("显示 {} / {} 个插件项目",visible.len(),entries.len())).strong().color(p.text));
            if ui.add_enabled(!visible_keys.is_empty(),action_button(format!("全选当前筛选项目（{}）",visible_keys.len()),p,false)).clicked(){for k in &visible_keys{self.plugin_selected.insert(k.clone());}}
            if ui.add_enabled(!self.plugin_selected.is_empty(),egui::Button::new(tr("清空已选项目"))).clicked(){self.plugin_selected.clear();}
            if ui.button(tr("反选当前筛选项目")).clicked(){for k in &visible_keys{if !self.plugin_selected.remove(k){self.plugin_selected.insert(k.clone());}}}
            if visible.is_empty(){small_note(ui,tr("当前搜索/筛选没有匹配的插件项目。"));}
        });
        let display_desc:Vec<String>=visible.iter().map(|i|{let e=&entries[*i];if e.description.chars().count()>170{format!("{}…",e.description.chars().take(170).collect::<String>())}else{e.description.clone()}}).collect();
        let heights:Vec<f32>=display_desc.iter().map(|d|{let chars=d.chars().count();let lines=((chars+29)/30).max(1) as f32;(lines*17.0+18.0).clamp(40.0,124.0)}).collect();
        let table_max_h=(ui.available_height()-140.0).max(120.0);
        egui::ScrollArea::horizontal().id_salt("outer_plugins").auto_shrink([false,true]).show(ui,|ui|{
            let table=TableBuilder::new(ui).id_salt("sticky_table_plugins").striped(true).resizable(false).vscroll(true).max_scroll_height(table_max_h).auto_shrink([false,false]).cell_layout(Layout::left_to_right(Align::Center))
                .column(Column::exact(50.0)).column(Column::exact(210.0)).column(Column::exact(145.0)).column(Column::exact(370.0)).column(Column::exact(175.0)).column(Column::exact(175.0)).column(Column::exact(175.0)).column(Column::exact(165.0)).column(Column::exact(320.0))
                .header(34.0,|mut header|{for h in [tr("选择导出"),tr("插件项目名称"),tr("插件类型"),tr("插件简介"),tr("CurseForge 链接"),tr("新手盒子链接"),tr("黑盒工坊链接"),tr("网易DD链接"),tr("包含的已安装目录 / 模块")]{header.col(|ui|{ui.label(RichText::new(h).strong().color(p.heading));});}});
            table.body(|body|{
                body.heterogeneous_rows(heights.iter().copied(),|mut row|{
                    let vi=row.index();let e=&entries[visible[vi]];let desc=&display_desc[vi];
                    row.col(|ui|{let mut sel=self.plugin_selected.contains(&e.key);if ui.checkbox(&mut sel,"").changed(){if sel{self.plugin_selected.insert(e.key.clone());}else{self.plugin_selected.remove(&e.key);}}});
                    row.col(|ui|{ui.label(RichText::new(&e.name).strong().color(p.text)).on_hover_text(format!("版本：{}\n作者：{}\nCurseForge依据：{}",if e.version.is_empty(){"—"}else{&e.version},if e.author.is_empty(){"—"}else{&e.author},e.curseforge_status));});
                    row.col(|ui|{ui.label(RichText::new(&e.plugin_type).color(p.text));});
                    row.col(|ui|{ui.label(RichText::new(desc).color(p.text)).on_hover_text(&e.description);});
                    row.col(|ui|{let is_search=e.curseforge_url.contains("?search=");let label=if is_search{tr("CurseForge 搜索 ↗")}else{tr("CurseForge 项目页 ↗")};ui.hyperlink_to(RichText::new(label).color(p.link).underline(),&e.curseforge_url).on_hover_text(format!("{}\n{}",e.curseforge_url,e.curseforge_status));});
                    row.col(|ui|{ui.hyperlink_to(RichText::new(tr("新手盒子搜索 ↗")).color(p.link).underline(),&e.newbiebox_url).on_hover_text(format!("{}\n官方站内按插件名称搜索；本地TOC不含新手盒子ID，不伪造直达详情页。",e.newbiebox_url));});
                    row.col(|ui|{ui.hyperlink_to(RichText::new(tr("黑盒工坊官网 ↗")).color(p.link).underline(),&e.xiaoheihe_url).on_hover_text(format!("{}\n插件库在客户端内，请按插件名“{}”搜索。",e.xiaoheihe_url,e.name));});
                    row.col(|ui|{ui.hyperlink_to(RichText::new(tr("网易DD插件库 ↗")).color(p.link).underline(),&e.netease_dd_url).on_hover_text(format!("{}\n网易DD官方魔兽插件库/客户端内按插件名“{}”搜索。",e.netease_dd_url,e.name));});
                    row.col(|ui|{let text=if e.folders.len()>1{format!("{} 个目录合并：{}",e.folders.len(),e.folders.join("、"))}else{e.folders.first().cloned().unwrap_or_default()};ui.label(RichText::new(text).color(p.text)).on_hover_text(format!("包含的标题：{}\n{}",e.title_variants.join(" / "),e.curseforge_status));});
                });
            });
        });
    }

    fn view_role_sync(&mut self, ui:&mut egui::Ui) {
        let p=palette(self.dark_mode);
        let chars=self.scan_a.as_ref().map(|s|s.chars.clone()).unwrap_or_default();
        if !chars.iter().any(|c| char_key(c)==self.role_sync_source) { self.role_sync_source=chars.iter().find(|c|c.active_count+c.backup_count>0).map(char_key).unwrap_or_default(); }
        let eligible:Vec<String>=chars.iter().filter(|c| c.active_count+c.backup_count>0).map(char_key).collect();
        let all_target_candidates:Vec<String>=eligible.iter().filter(|k| **k!=self.role_sync_source).cloned().collect();
        self.role_sync_targets.retain(|k| all_target_candidates.contains(k));
        let src_name=chars.iter().find(|c|char_key(c)==self.role_sync_source).map(|c|format!("{} / {} / {}",c.account,c.realm,c.character)).unwrap_or_else(||tr("（未选择）").into());
        ui.horizontal_wrapped(|ui|{badge(ui,&format!("可选角色 {}",eligible.len()),p.info_bg,p.info_fg);badge(ui,&format!("源角色 {src_name}"),p.success_bg,p.success_fg);badge(ui,&format!("已选目标 {}",self.role_sync_targets.len()),p.accent,p.accent_fg);});
        self.export_bar(ui,Some(("S","role_sync")));
        filter_bar(ui,p,&mut self.search_roles,&mut self.filter_roles,&[tr("全部角色"),tr("有 SavedVariables"),tr("无 SavedVariables"),tr("已选为目标"),tr("当前源角色"),tr("有活动 .lua")],"filter_roles",tr("角色名、子账号、服务器、状态…"));
        let visible:Vec<usize>=chars.iter().enumerate().filter(|(_,c)|{
            let has_sv=c.active_count+c.backup_count>0;let key=char_key(c);
            let ok=match self.filter_roles{1=>has_sv,2=>!has_sv,3=>self.role_sync_targets.contains(&key),4=>self.role_sync_source==key,5=>c.active_count>0,_=>true};
            ok&&fuzzy_hit(&self.search_roles,&[&c.account,&c.realm,&c.character,&c.status,&c.evidence])
        }).map(|(i,_)|i).collect();
        let visible_targets:Vec<String>=visible.iter().map(|i|&chars[*i]).filter(|c|c.active_count+c.backup_count>0).map(char_key).filter(|k|k!=&self.role_sync_source).collect();
        ui.horizontal_wrapped(|ui|{ui.label(RichText::new(format!("显示 {} / {} 个角色；当前筛选可选目标 {} 个",visible.len(),chars.len(),visible_targets.len())).strong().color(p.text));if visible.is_empty(){small_note(ui,tr("当前搜索/筛选没有匹配项；可清除搜索或切回“全部角色”。"));}});
        small_note(ui,tr("S 是语义配置同步，不是链接、不是保留源名字的原样复制：把源角色每个插件的活动配置内容复制到目标，并将其中源角色名/服务器/已映射GUID改为目标相应值；账号级标准 profileKeys 中目标角色的方案选择也改为源角色所选方案。仅覆盖源拥有的插件活动 .lua，保留目标独有插件与 .bak。先备份每个目标整个角色目录（SavedVariables之外如 AddOns.txt、config-cache、chat-cache、嵌套子目录也全部备份；同步不改这些运行时缓存）及涉及的账号级映射文件。同步在后台线程运行并显示阶段/百分比进度，界面保持可响应。"));
        ui.add_space(5.0);
        ui.horizontal_wrapped(|ui|{
            if ui.add_enabled(!visible_targets.is_empty(),action_button(format!("全选当前筛选目标（{}）",visible_targets.len()),p,false)).clicked(){for k in &visible_targets{self.role_sync_targets.insert(k.clone());}}
            if ui.add_enabled(!self.role_sync_targets.is_empty(),egui::Button::new(tr("清空已选目标"))).clicked(){self.role_sync_targets.clear();}
            if ui.button(tr("反选当前筛选目标")).clicked(){for k in &visible_targets{if !self.role_sync_targets.remove(k){self.role_sync_targets.insert(k.clone());}}}
            ui.label(format!("总已选 {} / 全部可选 {}",self.role_sync_targets.len(),all_target_candidates.len()));
        });
        ui.add_space(4.0);
        let mut new_src:Option<String>=None;
        let table_max_h=(ui.available_height()-190.0).max(150.0);
        egui::ScrollArea::horizontal().id_salt("outer_role_sync").auto_shrink([false,true]).show(ui,|ui|{
            let table=TableBuilder::new(ui).id_salt("sticky_table_role_sync").striped(true).resizable(false).vscroll(true).max_scroll_height(table_max_h).auto_shrink([false,false]).cell_layout(Layout::left_to_right(Align::Center))
                .column(Column::exact(54.0)).column(Column::exact(58.0)).column(Column::exact(108.0)).column(Column::exact(86.0)).column(Column::exact(112.0)).column(Column::exact(58.0)).column(Column::exact(62.0)).column(Column::exact(112.0)).column(Column::exact(400.0))
                .header(34.0,|mut header|{for h in [tr("选为源"),tr("选为目标"),tr("子账号"),tr("服务器"),tr("角色"),tr("活动.lua"),".lua.bak",tr("活动+备份字节"),tr("角色状态")]{header.col(|ui|{ui.label(RichText::new(h).strong().color(p.heading));});}});
            table.body(|body|{
                let n=visible.len();
                body.heterogeneous_rows(std::iter::repeat(40.0).take(n),|mut row|{
                    let c=&chars[visible[row.index()]];let key=char_key(c);let has_sv=c.active_count+c.backup_count>0;let is_src=self.role_sync_source==key;let mut is_tgt=self.role_sync_targets.contains(&key);
                    row.col(|ui|{ui.add_enabled_ui(has_sv,|ui|{if ui.add(egui::RadioButton::new(is_src,"")).clicked(){new_src=Some(key.clone());}});});
                    row.col(|ui|{let tr=ui.add_enabled(has_sv&&!is_src,egui::Checkbox::new(&mut is_tgt,""));if tr.changed(){if is_tgt{self.role_sync_targets.insert(key.clone());}else{self.role_sync_targets.remove(&key);}}});
                    row.col(|ui|{ui.label(RichText::new(&c.account).color(p.text));});
                    row.col(|ui|{ui.label(RichText::new(&c.realm).color(p.text));});
                    row.col(|ui|{ui.label(RichText::new(&c.character).strong().color(p.text));});
                    row.col(|ui|{ui.label(RichText::new(c.active_count.to_string()).color(p.text));});
                    row.col(|ui|{ui.label(RichText::new(c.backup_count.to_string()).color(p.text));});
                    row.col(|ui|{ui.label(RichText::new(human_bytes(c.active_bytes+c.backup_bytes)).color(p.text));});
                    row.col(|ui|{ui.label(if is_src {RichText::new(tr("源角色（设置来源，不改）")).color(p.success_fg).strong()} else if !has_sv {RichText::new(tr("无SavedVariables，不可选")).color(p.muted)} else if is_tgt {RichText::new(tr("目标：复制设置并改名为本角色")).color(p.warning_fg)} else {RichText::new(&c.status).color(p.muted)});});
                });
            });
        });
        if let Some(s)=new_src { self.role_sync_targets.remove(&s); self.role_sync_source=s; }
        ui.horizontal(|ui|{let enabled=eligible.iter().any(|k|k==&self.role_sync_source)&&!self.role_sync_targets.is_empty();if ui.add_enabled(enabled,action_button(tr("备份目标并语义同步角色配置…"),p,false)).clicked(){self.pending=Some(Pending::SyncRoles);self.confirm_ok=false;}ui.label(format!("源：{src_name}    →    目标 {} 个",self.role_sync_targets.len()));small_note(ui,tr("目标原目录与涉及的账号级映射先备份；目标是源设置的个人化副本而非相同字节或链接"));});
    }

    fn view_full(&mut self, ui:&mut egui::Ui) {
        let p=palette(self.dark_mode);
        let fulls=self.full_backups.clone();
        let total:u64=fulls.iter().map(|f|f.bytes).sum();
        ui.horizontal_wrapped(|ui|{badge(ui,tr("范围：Interface + WTF + Fonts"),p.info_bg,p.info_fg);badge(ui,&format!("全量归档 {} 份",fulls.len()),p.success_bg,p.success_fg);ui.label(format!("占用 {} · 启动时保留最新5份",human_bytes(total)));});
        self.export_bar(ui,Some(("F","full_backups")));
        small_note(ui,tr("F 全量配置备份：先生成 PDF 清单报告（已备份的插件、角色配置、各插件 SavedVariables、字体），再生成单个 ZIP，内含 Interface/、WTF/、Fonts/ 与该 PDF。ZIP 默认保存在专属备份目录的 FullBackups/ 下。"));
        filter_bar(ui,p,&mut self.search_full,&mut self.filter_full,&[tr("全部全量归档"),tr("最近 7 天"),tr("最近 30 天"),tr("大归档 ≥ 100 MiB"),tr("小归档 < 100 MiB"),tr("条目数 > 0")],"filter_full",tr("归档文件名、生成时间、大小…"));
        let now=chrono::Local::now().naive_local();
        let visible:Vec<usize>=fulls.iter().enumerate().filter(|(_,f)|{
            let dt=chrono::NaiveDateTime::parse_from_str(&f.created_text,"%Y-%m-%d %H:%M:%S").ok();
            let age_days=dt.map(|d|now.signed_duration_since(d).num_days());
            let ok=match self.filter_full{1=>age_days.map(|d|d<=7).unwrap_or(false),2=>age_days.map(|d|d<=30).unwrap_or(false),3=>f.bytes>=100*1024*1024,4=>f.bytes<100*1024*1024,5=>f.archive_entries>0,_=>true};
            let size=human_bytes(f.bytes);ok&&fuzzy_hit(&self.search_full,&[&f.file_name,&f.created_text,&size])
        }).map(|(i,_)|i).collect();
        ui.label(RichText::new(format!("显示 {} / {} 份全量归档",visible.len(),fulls.len())).strong().color(p.text));
        ui.add_space(5.0);
        let mut ask=false;
        if ui.add(action_button(tr("生成全量配置 ZIP 备份（含PDF清单）…"),p,false)).clicked(){ask=true;}
        small_note(ui,tr("全量备份体积较大，生成时界面会暂时忙碌；请先关闭游戏。全量恢复会先创建 R 安全快照，成功后再次核对三棵目录树 SHA-256，并删除已用 ZIP。"));
        if ask {self.pending=Some(Pending::FullBackup);self.confirm_ok=false;}
        ui.add_space(6.0);
        ui.label(RichText::new(tr("已保留的全量 ZIP 归档")).strong().color(p.heading));
        let mut ask_restore:Option<String>=None;
        let table_max_h=(ui.available_height()-140.0).max(110.0);
        egui::ScrollArea::horizontal().id_salt("outer_full").auto_shrink([false,true]).show(ui,|ui|{
            let table=TableBuilder::new(ui).id_salt("sticky_table_full").striped(true).resizable(false).vscroll(true).max_scroll_height(table_max_h).auto_shrink([false,false]).cell_layout(Layout::left_to_right(Align::Center))
                .column(Column::exact(320.0)).column(Column::exact(160.0)).column(Column::exact(110.0)).column(Column::exact(90.0)).column(Column::exact(250.0)).column(Column::exact(190.0))
                .header(34.0,|mut header|{for h in [tr("归档文件名"),tr("生成时间"),tr("大小"),tr("条目数"),tr("内容"),tr("操作")]{header.col(|ui|{ui.label(RichText::new(h).strong().color(p.heading));});}});
            table.body(|body|{
                let n=visible.len();
                body.heterogeneous_rows(std::iter::repeat(40.0).take(n),|mut row|{
                    let f=&fulls[visible[row.index()]];
                    row.col(|ui|{ui.label(RichText::new(&f.file_name).strong().monospace().color(p.text));});
                    row.col(|ui|{ui.label(RichText::new(&f.created_text).color(p.text));});
                    row.col(|ui|{ui.label(RichText::new(human_bytes(f.bytes)).color(p.text));});
                    row.col(|ui|{ui.label(RichText::new(if f.archive_entries>0{f.archive_entries.to_string()}else{"—".into()}).color(p.text));});
                    row.col(|ui|{ui.label(RichText::new("Interface + WTF + Fonts + PDF").color(p.text));});
                    row.col(|ui|{if ui.add(action_button(tr("恢复此全量归档…"),p,true)).clicked(){ask_restore=Some(f.file_name.clone());}});
                });
            });
        });
        if fulls.is_empty(){small_note(ui,tr("还没有全量 ZIP 归档。点击上方按钮创建第一份。"));}else if visible.is_empty(){small_note(ui,tr("当前搜索/筛选没有匹配的全量归档；可清除搜索或切回“全部全量归档”。"));}
        if let Some(file)=ask_restore{self.pending=Some(Pending::FullRestore(file));self.confirm_ok=false;}
    }

    fn view_restore(&mut self, ui:&mut egui::Ui) {
        let p=palette(self.dark_mode);
        ui.horizontal(|ui|{ui.label(RichText::new(tr("备份与按项恢复（事件明细报告）")).heading().color(p.heading));ui.label(format!("逐项快照 {} 个 · 全量ZIP归档 {} 个 · 启动保留每类最新5份",self.backups.len(),self.full_backups.len()));if ui.button(tr("刷新备份列表")).clicked(){self.refresh_backups();}});
        self.export_bar(ui,Some(("R","backups")));
        small_note(ui,tr("A→按角色恢复逐角色目录；S→按目标角色恢复同步前配置；B→按插件恢复残留 SV；C→按插件恢复插件目录和全部 SV；D→按账号恢复同步前目录。恢复前自动保存 R 安全快照；校验成功后自动删已用备份。这里导出 Markdown/CSV/PDF 均包含每次事件总览、逐项目路径/大小/哈希及 D 写回日志；全量 ZIP 恢复在 F 页。"));
        filter_bar(ui,p,&mut self.search_restore,&mut self.filter_restore,&[tr("全部备份事件"),tr("清理事件 A / B / C"),tr("账号同步 D"),tr("角色同步 S"),tr("恢复前安全快照 R"),tr("含已勾选恢复项目")],"filter_restore",tr("事件ID、时间、类型、备注、项目标签、路径、SV/插件名、写回日志…"));
        let query=self.search_restore.trim().to_string();
        let visible:Vec<(usize,Vec<usize>)>=self.backups.iter().enumerate().filter_map(|(bi,b)|{
            let selected_here=b.items.iter().any(|it|self.restore_selected.contains(&format!("{}::{}",b.id,it.id)));
            let ok=match self.filter_restore{1=>matches!(b.operation.as_str(),"A"|"B"|"C"),2=>b.operation=="D",3=>b.operation=="S",4=>b.operation=="R",5=>selected_here,_=>true};
            if !ok{return None;}
            if query.is_empty(){return Some((bi,(0..b.items.len()).collect()));}
            let mut fields:Vec<&str>=vec![&b.id,&b.created_at,&b.operation,&b.note,&b.status];if let Some(s)=&b.sync_source{fields.push(s);}for t in &b.sync_targets{fields.push(t);}for l in &b.writeback_log{fields.push(&l.relative_file);fields.push(&l.outcome);fields.push(&l.source);}
            let event_hit=fuzzy_hit(&query,&fields);
            let mut ids=Vec::new();
            for (ii,it) in b.items.iter().enumerate(){
                let bytes=human_bytes(it.roots.iter().map(|r|r.bytes).sum());let mut f:Vec<&str>=vec![&it.category,&it.label,&bytes];if let Some(v)=&it.account{f.push(v);}if let Some(v)=&it.realm{f.push(v);}if let Some(v)=&it.character{f.push(v);}if let Some(v)=&it.plugin{f.push(v);}for r in &it.roots{f.push(&r.relative_path);f.push(&r.original_kind);if let Some(v)=&r.link_target{f.push(v);}if let Some(v)=&r.sha256{f.push(v);}}
                if event_hit||fuzzy_hit(&query,&f){ids.push(ii);}
            }
            if event_hit||!ids.is_empty(){Some((bi,ids))}else{None}
        }).collect();
        ui.horizontal_wrapped(|ui|{ui.label(RichText::new(format!("显示 {} / {} 个备份事件",visible.len(),self.backups.len())).strong().color(p.text));if visible.is_empty()&&!self.backups.is_empty(){small_note(ui,tr("当前搜索/筛选没有匹配的备份事件；可清除搜索或切回“全部备份事件”。"));}});
        let mut confirm=false;
        egui::ScrollArea::vertical().auto_shrink([false,false]).max_height((ui.available_height()-140.0).max(100.0)).show(ui,|ui|{
            for (bi,item_ids) in &visible {let b=&self.backups[*bi];let op=if b.operation=="C"{tr("闲置插件")}else if b.operation=="S"{tr("角色配置同步")}else if b.operation=="B"{tr("删除插件残留")}else if b.operation=="D"{tr("账号同步")}else if b.operation=="R"{tr("恢复前安全快照")}else{tr("角色配置")};let match_note=if item_ids.len()==b.items.len(){String::new()}else{format!(" · 匹配 {}/{} 项",item_ids.len(),b.items.len())};egui::CollapsingHeader::new(format!("{} · {} · {} · {} 项{} · {}",b.id,b.created_at,op,b.items.len(),match_note,b.status)).id_salt(&b.id).show(ui,|ui|{
                ui.label(RichText::new(&b.note).small()); if let Some(src)=&b.sync_source{ui.label(format!("源 {src} → 目标 {}",b.sync_targets.join("、")));}
                if !b.writeback_log.is_empty(){egui::CollapsingHeader::new(format!("写回日志 {} 条",b.writeback_log.len())).show(ui,|ui|{for l in &b.writeback_log{ui.label(RichText::new(format!("{} · {}",l.relative_file,l.outcome)).small());}});}
                for ii in item_ids {let it=&b.items[*ii];let key=format!("{}::{}",b.id,it.id);let mut sel=self.restore_selected.contains(&key);let bytes:u64=it.roots.iter().map(|r|r.bytes).sum();if ui.checkbox(&mut sel,&format!("[{}] {}  · {}  · {}",it.category,it.label,human_bytes(bytes),it.roots.iter().map(|r|r.relative_path.clone()).collect::<Vec<_>>().join(" ; "))).changed(){if sel{self.restore_selected.insert(key);}else{self.restore_selected.remove(&key);}}}
            });}
        });
        let n=self.restore_selected.len();
        ui.horizontal(|ui|{ui.label(format!("已选 {n} 个恢复项目"));if ui.add_enabled(n>0,action_button(tr("恢复所选备份…"),p,false)).clicked(){confirm=true;}small_note(ui,tr("恢复会覆盖现有同名文件/目录，但先自动保存当前状态为新的 R 备份；成功后复核并删除已用备份"));});
        if confirm{self.pending=Some(Pending::Restore);self.confirm_ok=false;}
    }

    fn view_help(&mut self, ui:&mut egui::Ui) {
        let p=palette(self.dark_mode);
        filter_bar(ui,p,&mut self.search_help,&mut self.filter_help,&[tr("全部说明"),tr("工作流 A–F"),tr("备份 / 恢复 / 报告"),tr("主题 / 界面 / 搜索"),tr("离线 / 隐私 / 限制")],"filter_help",tr("搜索 A/B/C/D/S/F、备份恢复、暗色、隐私等说明…"));
        let w_all=help_lines();let s_all=safety_lines();
        let cat_ok=|h:&str,is_safety:bool|match self.filter_help{1=>!is_safety,2=>h.contains(tr("备份"))||h.contains(tr("恢复"))||h.contains(tr("报告"))||h.contains(tr("保留"))||h.starts_with('F'),3=>h.contains(tr("暗色"))||h.contains(tr("主题"))||h.contains(tr("对比度"))||h.contains(tr("表头"))||h.contains(tr("搜索")),4=>is_safety&&(h.contains(tr("离线"))||h.contains(tr("不要同时"))||h.contains(tr("便携"))||h.contains(tr("限制"))), _=>true};
        // Body text also participates in fuzzy search; headings are retained if either matches.
        let keep_pair=|h:&str,t:&str,is_safety:bool|cat_ok(h,is_safety)&&(fuzzy_hit(&self.search_help,&[h])||fuzzy_hit(&self.search_help,&[t]));
        let workflows:Vec<(&str,&str)>=w_all.into_iter().filter(|(h,t)|keep_pair(h,t,false)).collect();
        let safety:Vec<(&str,&str)>=s_all.into_iter().filter(|(h,t)|keep_pair(h,t,true)).collect();
        ui.label(RichText::new(format!("显示 {} / {} 条说明（工作流 {}，安全/限制 {}）",workflows.len()+safety.len(),help_lines().len()+safety_lines().len(),workflows.len(),safety.len())).strong().color(p.text));
        egui::ScrollArea::vertical().auto_shrink([false,false]).show(ui,|ui|{
            if workflows.is_empty()&&safety.is_empty(){small_note(ui,tr("当前搜索/筛选没有匹配的说明；可清除搜索或切回“全部说明”。"));}
            if !workflows.is_empty(){ui.heading(tr("工作流"));for(h,t)in &workflows{ui.label(RichText::new(*h).strong().color(p.heading));ui.label(*t);ui.add_space(5.0);}}
            if !workflows.is_empty()&&!safety.is_empty(){ui.separator();}
            if !safety.is_empty(){ui.heading(tr("安全设计与限制"));for(h,t)in &safety{ui.label(RichText::new(*h).strong());ui.label(*t);ui.add_space(4.0);}}
        });
    }

    fn modal(&mut self, ctx:&egui::Context) {
        if self.sync_task.is_some(){return;}
        let Some(kind)=self.pending.clone() else{return;};
        let p=palette(self.dark_mode);
        let mut do_it=false;let mut cancel=false;
        egui::Window::new(tr("确认操作 · 先备份，后写入")).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER,[0.0,0.0]).min_width(560.0).max_width(680.0).show(ctx,|ui|{
            let (title,lines,button)=match &kind {
                Pending::A=>{let ids=self.selected_a();(tr("清理所选失效角色目录"),vec![format!("将备份并删除 {} 个角色的整个逐角色目录（含 SavedVariables 与其 .bak）。",ids.len()),tr("现存角色、账号级 SavedVariables、插件目录均不会被此操作改动。").into(),tr("备份写入所选备份根目录并逐个 SHA-256 校验；任何删除失败将尝试自动回滚。").into()],tr("确认：备份并清理这些角色"))},
                Pending::B=>{let ids=self.selected_b();(tr("清理所选已删除插件残留"),vec![format!("将按 {} 组插件备份并删除它们所有列出的 SavedVariables / .lua.bak。",ids.len()),tr("不删除任何 Interface/AddOns 目录；清理后可用“备份与恢复”按插件恢复。").into()],tr("确认：备份并清理这些残留"))},
                Pending::C=>{let ids=self.selected_c();(tr("卸载所选长期未用插件"),vec![format!("将备份并移除 {} 个已安装插件的完整目录以及其声明的全部 SavedVariables。",ids.len()),tr("这是对插件目录和配置的删除操作；可用“备份与恢复”按插件整体还原。").into()],tr("确认：备份并卸载这些插件"))},
                Pending::D=>{let t=self.selected_d();(tr("链接同步账号级 SavedVariables"),vec![format!("主账号：{}；目标账号：{}",self.d_source,t.join("、")),format!("写回所选原有设置：{}；冲突策略：{}",if self.d_writeback{tr("是")}else{tr("否")},ConflictPolicy::labels()[self.d_policy%4]),tr("将完整备份主账号与所有目标原目录；合并顶层活动 .lua 后把目标目录替换为指向主账号的 junction。").into()],tr("确认：备份并创建链接同步"))},
                Pending::Restore=>{(tr("从选中的备份项目恢复"),vec![format!("已选 {} 个备份项目。恢复会覆盖其原路径的当前状态。",self.restore_selected.len()),tr("覆盖前会自动把当前存在的原路径保存为新的 R 安全快照；完成后逐文件哈希校验。").into()],tr("确认：恢复所选备份"))},
                Pending::SyncRoles=>{let src=self.scan_a.as_ref().and_then(|s|s.chars.iter().find(|c|char_key(c)==self.role_sync_source)).map(|c|format!("{} / {} / {}",c.account,c.realm,c.character)).unwrap_or_default();(tr("以源角色语义同步目标角色配置"),vec![format!("源角色：{src}；目标角色 {} 个。",self.role_sync_targets.len()),tr("对每个插件：复制源角色的活动 SavedVariables 配置到目标（目标从未加载、尚无.lua的插件也创建），把源角色名/服务器/GUID替换为目标角色的值（单遍替换，设置一致但角色标识不同）。账号级标准profileKeys也会把目标角色选中的方案改为源角色所选方案。").into(),tr("先备份所有目标整个角色目录（含 SavedVariables、AddOns.txt、config-cache、chat-cache、嵌套子目录等全部文件）及涉及的账号级映射文件。不改源角色；保留目标独有插件活动配置和.bak。").into(),tr("确认后在后台线程执行，界面保持可响应并显示同步阶段/百分比进度；完成后才解除写入锁定。").into()],tr("确认：备份目标并语义同步角色配置"))},
                Pending::FullBackup=>{(tr("生成 Interface + WTF + Fonts 全量配置备份"),vec![tr("将先扫描并生成包含已备份插件、角色配置、插件SavedVariables和字体清单的 PDF 报告，再把 Interface/、WTF/、Fonts/ 与该报告打进一个 ZIP。").into(),tr("全量归档保存在独立用户备份目录 FullBackups/，不会放进游戏或工具目录；同类型保留最新5份。").into(),tr("备份只读取游戏文件，不会改动 Interface/WTF/Fonts。归档可能较大，请耐心等待完成提示。").into()],tr("确认：生成 PDF 后创建全量 ZIP 备份"))},
                Pending::FullRestore(file)=>{(tr("从全量 ZIP 恢复 Interface / WTF / Fonts"),vec![format!("将使用全量归档：{file}"),tr("先安全解压并核对内容，再自动把当前 Interface/WTF/Fonts 保存为 R 安全快照，随后整体替换三个目录并逐目录树复核 SHA-256。").into(),tr("恢复成功且复核通过后会删除已用的这份全量 ZIP 归档；R 安全快照另行保留。").into()],tr("确认：全量恢复这三个目录"))},
            };
            ui.label(RichText::new(title).size(18.0).strong().color(p.heading));
            ui.add_space(6.0);for l in lines{ui.label(l);}ui.add_space(8.0);
            if kind==Pending::D {ui.label(RichText::new(tr("请确保魔兽世界、CurseForge 等没有正在写这些账号文件。同步后这些账号会实时共享同一目录，任何账号的插件保存都会影响同一份数据。")).color(p.warning_fg));ui.add_space(5.0);}
            if matches!(&kind,Pending::SyncRoles|Pending::FullBackup|Pending::FullRestore(_)){ui.label(RichText::new(tr("请先关闭魔兽世界与CurseForge等可能写入这些目录的程序；操作期间不要强制结束工具。")).color(p.warning_fg));ui.add_space(5.0);}
            ui.checkbox(&mut self.confirm_ok,tr("我已核对范围和备份位置，理解这是写入/删除操作，确认继续。"));ui.add_space(8.0);
            ui.horizontal(|ui|{if ui.add_enabled(self.confirm_ok,action_button(button,p,!matches!(&kind,Pending::FullBackup))).clicked(){do_it=true;}if ui.button(tr("取消")).clicked(){cancel=true;}});
        });
        if cancel{self.pending=None;self.confirm_ok=false;} if do_it{self.execute_pending(ctx);}
    }
}

fn help_lines()->Vec<(&'static str,&'static str)> {vec![
    (tr("A｜逐角色配置 / 不存在角色"),tr("扫描 Account/<子账号>/<服务器>/<角色>/SavedVariables 下全部 .lua 与 .lua.bak。用本机名册 character-list-order.txt、SavedInstances 的 GUID/LastSeen 和最近写入推断现存/疑似失效。你只勾选候选；确认后先完整备份角色目录再删。恢复时选备份项目即整目录还原。")),
    (tr("P｜已安装插件列表与平台链接"),tr("列出本地 Interface/AddOns 的每个插件项目：名称、类型（优先 Category-zhCN/Category，其次 Group/加载属性）、简介（优先 Notes-zhCN/Notes）、版本、作者、CurseForge项目ID与链接。相同 X-Curse-Project-ID 的不同插件目录合并为一个项目；无ID的必需子模块通过 RequiredDeps/Dependencies 递归继承主项目ID。也提供新手盒子官方站内按名称搜索、黑盒工坊官网（客户端内按名称搜索）和网易DD官方魔兽插件库链接；本地TOC没有这三家平台的ID，所以明确标为搜索/平台入口，不伪造直达页。可模糊搜索/筛选/全选当前筛选；勾选的项目可单独导出 Markdown/CSV/PDF，包含组内全部目录。")),
    (tr("S｜角色配置语义同步"),tr("选择一个源角色、可多选目标（全选/清空/反选）。不是链接/硬链接、不是原样复制：逐插件复制源角色的活动 .lua 设置到目标，并将源角色名/服务器/已映射GUID单遍替换为目标值；同时把账号级标准profileKeys中每个目标选中的配置方案改成源所选方案。目标独有插件配置与.bak保留，源不改。写入前备份每个目标整个角色目录（不只SavedVariables；还包括AddOns.txt、config-cache、chat-cache、嵌套子目录等全部文件）及涉及的账号级映射文件。若多个子账号的账号级SavedVariables是junction指向同一物理目录，工具按真实文件身份合并计划并只备份/写入一次，不再误报并发修改。同步在后台线程执行并显示阶段/百分比进度，界面保持可响应。恢复页S快照列目标角色与账号级映射，成功后自动删已用备份。")),
    (tr("F｜全量配置备份"),tr("点击生成后先扫描并写出 PDF 清单：备份了哪些 Interface/AddOns 插件、哪些角色的配置、哪些插件的 SavedVariables、哪些 Fonts 字体；随后把 Interface/、WTF/、Fonts/ 与该 PDF 流式压缩成一个 ZIP 存入专属备份目录的 FullBackups/。F 页列出现有 ZIP，可恢复指定归档。恢复前自动生成 R 安全快照，成功后复核三棵目录树并删除已用 ZIP。")),
    (tr("B｜已删除插件残留"),tr("读取 Interface/AddOns 已安装插件目录名，与 WTF 中账号级、逐角色、全局 SavedVariables 文件名匹配（含 <主插件>_<模块> 同前缀）。排除 Blizzard_* 内置变量；找不到已安装归属的按插件文件基名分组，可能来自已删除/停用/改名插件。未认领≠绝对删除，需你判断。清理仅移除这些配置/备份，按插件恢复。")),
    (tr("C｜长期未用插件"),tr("按已安装插件的 SavedVariables 最近写入时间计算闲置天数（可调阈值，默认180天）。没有任何声明的 SV 时退回插件目录时间并明确标注。候选才可勾选；确认后备份整个 Interface/AddOns/插件目录+所有归属 SV，再移除。")),
    (tr("D｜账号级 SavedVariables 链接同步"),tr("列出每个子账号的账号级 SV 目录，判断普通目录/链接、链接目标、文件SHA-256指纹是否相同。选择一个主账号和若干普通目录目标，可把目标原有活动 .lua 按冲突策略写回共享目录，再把目标改为指向主账号的NTFS目录联接。完整备份所有涉及账号；按账号恢复会复原原目录。")),
]}
fn safety_lines()->Vec<(&'static str,&'static str)> {vec![
    (tr("先备份，再执行"),tr("备份固定放在独立的当前用户专属目录（默认 %LOCALAPPDATA%\\WTFKeeper\\Backups），程序拒绝游戏安装目录和工具EXE所在目录。每次清理/同步/恢复都创建时间戳快照（manifest.json + payload原文件），复制后重新 SHA-256/整目录树校验，成功才删除或链接；失败自动尝试回滚。")),
    (tr("恢复后校验，成功即删除已用备份"),tr("恢复前先给当前状态创建 R 安全快照。恢复后逐根检查存在性、类型并复核 SHA-256/目录树/链接目标；全部通过才删除备份数据：整份恢复删整个已用快照；部分恢复只删已恢复项及payload并保留其余项。复核或删除失败则备份保留。")),
    (tr("下次启动保留最新5份"),tr("启动时自动按 A/B/C/D/R/S 快照类型及 F 全量 ZIP 归档各自独立统计；每种保留最新5份，超过5份即从最旧开始清理直到只剩5份。只在启动自动执行一次，底部显示清理明细；无关/损坏文件不删。")),
    (tr("备份与恢复报告明细"),tr("备份与恢复页导出的 Markdown/CSV/PDF 包含每次事件总览、逐项目类别/标签/关联账号角色插件/原根类型/相对路径/文件数/字节/SHA-256/链接目标，以及 D 的逐文件写回日志；全量归档也列入报告。")),
    (tr("暗色模式与对比度"),tr("默认高对比暗色主题，可在右上角切换浅色/暗色。背景、卡片、输入框、文字、表头、徽章、危险/普通按钮使用成对配色；文字与背景按WCAG对比度目标设计，避免灰字压暗底或亮字压亮底。")),
    (tr("固定表头与模糊搜索"),tr("A/S/F/B/C/D 六个数据表滚动时表头固定在顶部；各界面提供模糊搜索与筛选。搜索忽略英文大小写，支持部分字符与按顺序的子序列（如输入 bdg 可匹配 Bartender4DB），空格分隔多个关键词时为全部命中。筛选会显示当前可见/总数量，不会自动改变已勾选项目；S 的“全选当前筛选目标/反选当前筛选目标”只作用于当前可见目标，“清空已选目标”仍清空全部。")),
    (tr("角色同步备份范围与后台进度"),tr("S 写入前备份的是每个目标的整个角色目录，不只 SavedVariables：包含角色目录下 AddOns.txt、config-cache.*、chat-cache.*、click-bindings-cache.*、macros-cache.*、layout-local.txt、嵌套子目录等全部文件；恢复按整个原角色目录回滚。同步只写插件活动 .lua 与账号级 profileKeys，不改写运行时缓存。若账号级 SavedVariables 是 junction，按 canonical 物理文件去重，避免别名间误报并发修改。同步由后台线程执行，界面定时刷新，提交后显示阶段/百分比进度：分析 profileKeys、创建完整备份（不确定阶段动态进度条）、逐插件同步、更新账号级选择、独立回读校验。")),
    (tr("报告格式"),tr("仅 Markdown(.md)、CSV(.csv)、PDF(.pdf)。PDF 使用 Windows 自带中文字体（Deng/SimHei/Segoe UI）排版；若系统不存在会在 PDF 标注字体警告。")),
    (tr("离线局限"),tr("不连接暴雪，不知道角色在线状态/游戏内插件启用状态。A 的名称↔GUID映射依赖本机 SavedInstances；名册损坏或缺失时仅列证据不作强删。B 的未认领可能受命名惯例/停用影响。C 的闲置是 mtime 代理。S 是文件/标准profileKeys级语义转换，不解析任意Lua表或非标准插件私有格式；非UTF8账号级文件会跳过并提示，GUID替换仅在源与目标GUID都已知时进行。请始终人工核对。")),
    (tr("不要同时让游戏写 WTF"),tr("执行清理、恢复、尤其 D 同步前关闭游戏与插件管理器。工具不停止这些程序，也不负责合并 Lua 内部跨账号状态；D 回写按文件粒度，不解析 SavedVariables 内容。")),
    (tr("便携与隐私"),tr("单个 WTFKeeper.exe，无需安装/无需联网；所有扫描/备份在本地。路径与备份选择仅存在内存，不写注册表/不上传。默认备份在 %LOCALAPPDATA%\\WTFKeeper\\Backups；绝不自动放到游戏目录或工具目录。")),
]}
fn help_doc()->ReportDoc{let mut d=ReportDoc::new(tr("WTF Keeper 使用说明"));for(h,t)in help_lines(){d.sections.push(ReportSection{heading:h.into(),paragraphs:vec![t.into()],..Default::default()});}for(h,t)in safety_lines(){d.sections.push(ReportSection{heading:h.into(),paragraphs:vec![t.into()],..Default::default()});}d}

pub fn run() -> eframe::Result<()> {
    let opts=eframe::NativeOptions{viewport:egui::ViewportBuilder::default().with_inner_size([1420.0,900.0]).with_min_inner_size([1050.0,650.0]).with_title(tr("WTF Keeper · 魔兽世界正式服 WTF 工具")),..Default::default()};
    eframe::run_native("WTF Keeper",opts,Box::new(|cc|Ok(Box::new(WtfApp::new(cc)))))
}

#[cfg(test)]
mod contrast_tests {
    use super::*;
    fn lin(c:u8)->f64{let s=c as f64/255.0;if s<=0.04045{s/12.92}else{((s+0.055)/1.055).powf(2.4)}}
    fn lum(c:Color32)->f64{0.2126*lin(c.r())+0.7152*lin(c.g())+0.0722*lin(c.b())}
    fn ratio(a:Color32,b:Color32)->f64{let x=lum(a);let y=lum(b);(x.max(y)+0.05)/(x.min(y)+0.05)}
    #[test]
    fn dark_and_light_palettes_have_readable_text_and_buttons() {
        for dark in [true,false]{
            let p=palette(dark);
            let pairs=[
                ("正文/页面背景",p.text,p.bg,if dark{7.0}else{7.0}),
                ("正文/面板",p.text,p.panel,7.0),
                ("正文/卡片",p.text,p.card,7.0),
                ("次要说明/背景",p.muted,p.bg,4.5),
                ("次要说明/面板",p.muted,p.panel,4.5),
                ("次要说明/卡片",p.muted,p.card,4.5),
                ("表头/背景",p.heading,p.bg,4.5),
                ("表头/卡片",p.heading,p.card,4.5),
                ("按钮文字/普通按钮",p.text,p.button,4.5),
                ("按钮文字/按钮悬停或按下",p.text,p.button_hover,4.5),
                ("强调按钮文字/填充",p.accent_fg,p.accent,4.5),
                ("危险按钮文字/填充",p.danger_btn_fg,p.danger_btn,4.5),
                ("信息徽章",p.info_fg,p.info_bg,4.5),
                ("成功徽章",p.success_fg,p.success_bg,4.5),
                ("警告徽章",p.warning_fg,p.warning_bg,4.5),
                ("危险徽章",p.danger_fg,p.danger_bg,4.5),
                ("顶栏标题",p.top_text,p.top_bg,7.0),
                ("顶栏次要文字",p.top_muted,p.top_bg,4.5),
                ("链接/页面背景",p.link,p.bg,4.5),
                ("链接/卡片",p.link,p.card,4.5),
                ("输入框文字/底色",p.text,p.input_bg,7.0),
            ];
            for (name,fg,bg,minimum) in pairs { let r=ratio(fg,bg); assert!(r>=minimum,"{} dark={} contrast {:.2} < {:.1}",name,dark,r,minimum); }
            // Regression: egui `RichText::strong()` uses widgets.active.text_color(), not
            // override_text_color. Verify the actual configured Visuals return high-contrast
            // text for ordinary labels and `.strong()` labels on every surface.
            let ctx=egui::Context::default(); apply_theme(&ctx,p,dark);
            let v=ctx.style().visuals.clone();
            for (surface_name,bg) in [("页面背景",p.bg),("面板",p.panel),("卡片",p.card)] {
                let normal=ratio(v.text_color(),bg); let strong=ratio(v.strong_text_color(),bg);
                assert!(normal>=7.0,"actual normal label contrast dark={} {} {:.2}",dark,surface_name,normal);
                assert!(strong>=7.0,"actual STRONG label contrast dark={} {} {:.2} color={:?}",dark,surface_name,strong,v.strong_text_color());
                assert_eq!(v.strong_text_color(),p.text,"strong labels must use primary high-contrast text color dark={dark}");
            }
        }
        // Explicitly ensure dark mode is genuinely dark / high-contrast, not a light palette with a dark title.
        let d=palette(true); assert!(lum(d.bg)<0.02 && lum(d.text)>0.8); assert!(ratio(d.text,d.bg)>14.0);
    }
    #[test]
    fn every_scrollable_data_view_uses_tablebuilder_sticky_header() {
        let source=include_str!("gui.rs");
        for view in ["sticky_table_a","sticky_table_plugins","sticky_table_b","sticky_table_c","sticky_table_d","sticky_table_role_sync","sticky_table_full"] {
            assert!(source.contains(&format!(".id_salt(\"{view}\")")),"missing sticky header table {view}");
        }
        // TableBuilder draws `.header(...)` before its separately v-scrolled body; old Grid
        // tables put the header row inside the same scroll content and scrolled it away.
        assert_eq!(source.matches(concat!("egui::","Grid::new(")).count(),0,"no data table should revert to a non-sticky Grid");
        assert!(source.matches(".header(34.0,").count()>=7);
    }
    #[test]
    fn fuzzy_search_is_case_insensitive_subsequence_and_and_across_tokens() {
        assert!(fuzzy_tokens_match(&"bartender4db".to_lowercase(),"btd"),"ordered initials/subsequence match");
        assert!(fuzzy_tokens_match(&"Bartender4DB".to_lowercase(),"BTD"),"case-insensitive");
        assert!(fuzzy_tokens_match(&"WTF/Account/111#1/角色/SavedVariables/示例.lua".to_lowercase(),"wtf sv 示例"),"multiple whitespace tokens all match in order within the haystack");
        assert!(!fuzzy_tokens_match(&"WTF/Account".to_lowercase(),"wtf 不存在"),"every token required");
        assert!(!fuzzy_tokens_match(&"Bartender4DB".to_lowercase(),"ggg"),"too many occurrences must not match");
        assert!(fuzzy_hit("", &["任意角色","任意服务器"]),"empty query shows everything");
        assert!(fuzzy_hit("目二", &["目标二 - 白银之手"]),"Chinese fuzzy filtering");
        assert!(fuzzy_hit("目标二 白银", &["目标二 - 白银之手"]),"Chinese multi-token filter");
    }
    #[test]
    fn every_data_page_exposes_search_and_filter_controls() {
        let source=include_str!("gui.rs");
        for field in ["search_a","search_plugins","search_roles","search_full","search_b","search_c","search_d","search_restore","search_help"] {
            assert!(source.contains(&format!("&mut self.{field}")),"missing per-page fuzzy search field {field}");
        }
        assert!(source.matches("filter_bar(ui,p,&mut self.search_").count()>=9,"all data pages and help must render a filter bar");
    }
}
