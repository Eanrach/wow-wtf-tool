use crate::backup::*;
use crate::model::*;
use crate::scanner::list_account_dirs;
use crate::util::*;
use anyhow::{anyhow, bail, Context, Result};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

fn rel_account_char(env: &Environment, account: &str, realm: &str, character: &str) -> String {
    slash_path(&env.wtf_root.join("Account").join(account).join(realm).join(character).strip_prefix(&env.retail_root).unwrap_or(&env.wtf_root))
}

pub fn cleanup_a(env: &Environment, scan: &ScanA, checked: &HashSet<String>) -> Result<OpResult> {
    let selected: Vec<&CharacterConfig> = scan.chars.iter().filter(|c| c.candidate && checked.contains(&format!("A:{}:{}:{}", c.account, c.realm, c.character))).collect();
    if selected.is_empty() { return Ok(OpResult::error("没有勾选待清理角色", vec!["只有标为候选的角色可以勾选；请先判断并勾选。".into()])); }
    let mut items = Vec::new();
    for c in &selected {
        let rel = rel_account_char(env, &c.account, &c.realm, &c.character);
        let id = format!("char:{}:{}:{}", c.account, c.realm, c.character);
        items.push(make_item(&id, "角色逐角色配置目录", &format!("{} / {} / {}", c.account, c.realm, c.character), None, Some(&c.account), Some(&c.realm), Some(&c.character), &[rel]));
    }
    let mut man = create_backup(env, "A", "按角色清理逐角色 SavedVariables 目录", items)?;
    delete_after_backup(env, &mut man)
}

pub fn cleanup_b(env: &Environment, scan: &ScanB, checked: &HashSet<String>) -> Result<OpResult> {
    let selected: Vec<&ResidualPlugin> = scan.residuals.iter().filter(|r| checked.contains(&format!("B:{}", r.key))).collect();
    if selected.is_empty() { return Ok(OpResult::error("没有勾选待清理的插件残留", vec!["请先核对外观为“未安装/已删除”的 SavedVariables 分组并勾选。".into()])); }
    let mut items = Vec::new();
    for r in &selected {
        let roots: Vec<String> = r.artifacts.iter().map(|a| a.relative_path.clone()).collect();
        items.push(make_item(&format!("residual:{}", r.key), "已删除插件残留 SavedVariables/配置备份", &r.label, Some(&r.label), None, None, None, &roots));
    }
    let mut man = create_backup(env, "B", "按插件清理未安装插件的 SavedVariables 残留", items)?;
    delete_after_backup(env, &mut man)
}

pub fn cleanup_c(env: &Environment, scan: &ScanC, checked: &HashSet<String>) -> Result<OpResult> {
    let selected: Vec<&InstalledAddon> = scan.addons.iter().filter(|a| a.candidate && checked.contains(&format!("C:{}", a.folder))).collect();
    if selected.is_empty() { return Ok(OpResult::error("没有勾选待清理的闲置插件", vec!["请先核对候选并勾选；非候选不会执行。".into()])); }
    let mut items = Vec::new();
    for a in &selected {
        let mut roots = vec![format!("Interface/AddOns/{}", a.folder)];
        for art in &a.artifacts {
            if !roots.iter().any(|x| x.eq_ignore_ascii_case(&art.relative_path)) { roots.push(art.relative_path.clone()); }
        }
        items.push(make_item(&format!("addon:{}", a.folder.to_ascii_lowercase()), "闲置插件目录及其 SavedVariables", &format!("{}（{}）", a.folder, a.title), Some(&a.folder), None, None, None, &roots));
    }
    let mut man = create_backup(env, "C", &format!("清理≥{}天未写入的已安装插件及其配置", scan.threshold_days), items)?;
    delete_after_backup(env, &mut man)
}

pub fn char_key(c: &CharacterConfig) -> String { format!("char:{}:{}:{}", c.account, c.realm, c.character) }

fn char_dir_relative(env: &Environment, c: &CharacterConfig) -> String {
    // Backup the WHOLE per-character directory, not only its SavedVariables
    // subdirectory: WoW also keeps AddOns.txt, cache/config files, chat cache,
    // click-bindings cache, macros-cache, layout-local.txt etc. here.
    slash_path(&env.wtf_root.join("Account").join(&c.account).join(&c.realm).join(&c.character).strip_prefix(&env.retail_root).unwrap_or(&env.wtf_root))
}

fn norm_profile_key(raw:&str)->String {
    let s=raw.trim();
    if s.starts_with("Player-") && s.matches('-').count()==2 && s[7..].bytes().all(|b|b.is_ascii_hexdigit()||b==b'-') { return s.to_string(); }
    if let Some((a,b))=s.rsplit_once(" - ") { return format!("{} - {}",a.trim(),b.trim()); }
    if let Some((a,b))=s.rsplit_once('-') { return format!("{} - {}",a.trim(),b.trim()); }
    s.to_string()
}

fn parse_pk_entry(line:&str)->Option<(String,String)> {
    let t=line.trim_end_matches('\n').trim_end_matches('\r');
    let rest=t.strip_prefix("[\"")?;
    let (rawk,rest)=rest.split_once("\"] = \"")?;
    let rawv=rest.strip_suffix("\",")?;
    Some((rawk.to_string(),rawv.to_string()))
}

fn pk_block_ranges(lines:&[String])->Vec<(usize,usize)> {
    let mut out=Vec::new(); let mut i=0usize;
    while i<lines.len() {
        if lines[i].trim_end_matches(['\r','\n'])=="[\"profileKeys\"] = {" {
            let start=i; i+=1;
            while i<lines.len() && lines[i].trim_end_matches(['\r','\n']).trim()!="}," { i+=1; }
            if i<lines.len(){out.push((start,i));}
        }
        i+=1;
    }
    out
}

fn lines_from_text(s:&str)->Vec<String>{s.split_inclusive('\n').map(str::to_string).collect()}
fn lua_escape(s:&str)->String{s.replace('\\',"\\\\").replace('"',"\\\"")}

/// Semantically personalize source character config for a target: full "Name - Realm",
/// compact "Name-Realm", GUID and standalone source-name tokens are emitted as their
/// target equivalents in one non-recursive pass (so target names containing source name
/// are not rewritten twice).
fn personalize_bytes(mut bytes:Vec<u8>,src:&CharacterConfig,tgt:&CharacterConfig)->(Vec<u8>,usize) {
    let mut pairs:Vec<(Vec<u8>,Vec<u8>)>=Vec::new();
    let src_full=format!("{} - {}",src.character,src.realm); let tgt_full=format!("{} - {}",tgt.character,tgt.realm);
    let src_compact=format!("{}-{}",src.character,src.realm); let tgt_compact=format!("{}-{}",tgt.character,tgt.realm);
    for (a,b) in [(&src_full,&tgt_full),(&src_compact,&tgt_compact),(&src.character,&tgt.character)] {
        if a!=b { pairs.push((a.as_bytes().to_vec(),b.as_bytes().to_vec())); }
    }
    if let (Some(sg),Some(tg))=(&src.guid,&tgt.guid) {let a=format!("Player-{sg}");let b=format!("Player-{tg}");if a!=b{pairs.push((a.into_bytes(),b.into_bytes()));}}
    pairs.sort_by(|a,b|b.0.len().cmp(&a.0.len()));
    let mut out=Vec::with_capacity(bytes.len()); let mut i=0usize; let mut count=0usize;
    while i<bytes.len() {
        let mut matched=false;
        for (a,b) in &pairs { if bytes[i..].starts_with(a) {out.extend_from_slice(b);i+=a.len();count+=1;matched=true;break;} }
        if !matched {out.push(bytes[i]);i+=1;}
    }
    bytes.clear();
    (out,count)
}

fn replace_file_checked(path:&Path,new_bytes:&[u8],expected_old:&[u8])->Result<()> {
    let now=if path.exists(){fs::read(path)?}else{Vec::new()};
    if now!=expected_old {bail!("并发修改检测：{} 在同步过程中发生变化",path.display());}
    let tmp=path.with_file_name(format!("{}.wtfkeeper_sync_tmp_{}",path.file_name().unwrap_or_default().to_string_lossy(),std::process::id()));
    if tmp.exists(){let _=fs::remove_file(&tmp);}
    let mut f=fs::OpenOptions::new().write(true).create_new(true).open(&tmp)?;
    f.write_all(new_bytes)?;f.sync_all()?;drop(f);
    if path.exists(){fs::remove_file(path)?;}
    fs::rename(&tmp,path)?;
    if fs::read(path)?!=new_bytes {bail!("写入后回读不一致：{}",path.display());}
    Ok(())
}

struct PlannedTextEdit {path:PathBuf,relative:String,account:String,file_name:String,before:Vec<u8>,after:Vec<u8>,changes:Vec<String>,}

#[derive(Clone, Debug)]
pub struct SyncProgress {
    pub stage: String,
    /// `total == 0` means an indeterminate stage (for example copying the safety backup).
    pub current: usize,
    pub total: usize,
    pub detail: String,
}

impl SyncProgress {
    pub fn indeterminate(stage: impl Into<String>, detail: impl Into<String>) -> Self {
        Self { stage: stage.into(), current: 0, total: 0, detail: detail.into() }
    }
    pub fn determinate(stage: impl Into<String>, current: usize, total: usize, detail: impl Into<String>) -> Self {
        Self { stage: stage.into(), current, total, detail: detail.into() }
    }
    pub fn fraction(&self) -> Option<f32> {
        (self.total > 0).then(|| (self.current as f32 / self.total as f32).clamp(0.0, 1.0))
    }
}

/// S is a semantic configuration transfer, NOT a junction/link and NOT a byte-identical
/// mirror. Per-character active SavedVariables from source are personalized for each
/// target (same settings, target name/realm/GUID), and standard account-level
/// `profileKeys` selections are changed for each target to the profile selected by source.
pub fn sync_characters_s(env: &Environment, scan: &ScanA, source_key: &str, target_keys: &[String]) -> Result<OpResult> {
    sync_characters_s_with_progress(env, scan, source_key, target_keys, |_| {})
}

/// Same semantic sync with a progress callback for the GUI worker thread. The callback
/// receives coarse stages and per-file/per-target determinate progress updates.
pub fn sync_characters_s_with_progress<F: FnMut(SyncProgress)>(env: &Environment, scan: &ScanA, source_key: &str, target_keys: &[String], mut progress: F) -> Result<OpResult> {
    progress(SyncProgress::indeterminate("校验源角色与目标","检查源配置、目标目录与所选目标角色…"));
    let source=scan.chars.iter().find(|c|char_key(c)==source_key).ok_or_else(||anyhow!("源角色不在扫描列表中"))?;
    let source_sv=env.wtf_root.join("Account").join(&source.account).join(&source.realm).join(&source.character).join("SavedVariables");
    if !source_sv.is_dir()||source.active_count==0 {bail!("源角色没有活动 SavedVariables 配置，不能作为同步源。");}
    let mut targets:Vec<&CharacterConfig>=Vec::new();
    for k in target_keys {
        if k==source_key{continue;}
        let Some(c)=scan.chars.iter().find(|c|&char_key(c)==k) else{bail!("目标角色不在列表中：{k}");};
        let tsv=env.wtf_root.join("Account").join(&c.account).join(&c.realm).join(&c.character).join("SavedVariables");
        if !tsv.is_dir(){bail!("目标角色 {} - {} 没有 SavedVariables 目录，不能作为同步目标。",c.character,c.realm);}
        if !targets.iter().any(|x|char_key(x)==char_key(c)){targets.push(c);}
    }
    if targets.is_empty(){return Ok(OpResult::error("没有可同步的目标角色",vec!["请选择至少一个除源角色外、且已有 SavedVariables 目录的目标角色。".into()]));}
    targets.sort_by(|a,b|char_key(a).cmp(&char_key(b)));
    let src_active:Vec<&CharArtifact>=source.files.iter().filter(|f|f.kind.starts_with("活动")&&f.plugin_file.ends_with(".lua")).collect();
    if src_active.is_empty(){bail!("源角色没有可同步的活动 .lua 配置。");}
    // ---- Plan standard AceDB profileKeys selection edits in account-level SavedVariables ----
    let mut current_texts:HashMap<PathBuf,String>=HashMap::new();
    let mut original_bytes:HashMap<PathBuf,Vec<u8>>=HashMap::new();
    // Physical file identity -> first path used to edit it. D-style junctions can make
    // several account directories resolve to one physical account-level SV directory.
    let mut edit_paths:HashMap<PathBuf,PathBuf>=HashMap::new();
    let mut account_for_path:HashMap<PathBuf,String>=HashMap::new();
    let mut file_for_path:HashMap<PathBuf,String>=HashMap::new();
    let mut change_log:HashMap<PathBuf,Vec<String>>=HashMap::new();
    let mut account_notes:Vec<String>=Vec::new();
    let src_acct_sv=env.wtf_root.join("Account").join(&source.account).join("SavedVariables");
    let mut source_files:Vec<PathBuf>=fs::read_dir(&src_acct_sv).into_iter().flatten().flatten().map(|e|e.path()).filter(|p|p.is_file()&&p.file_name().and_then(|x|x.to_str()).map(|n|n.ends_with(".lua")).unwrap_or(false)).collect();
    source_files.sort();
    let plan_total=source_files.len()*targets.len();
    let mut plan_done=0usize;
    progress(SyncProgress::determinate("分析账号级所选配置方案（profileKeys）",0,plan_total,format!("扫描源账号级 {} 个 .lua，对 {} 个目标比对所选方案…",source_files.len(),targets.len())));
    for (sf_idx,sf) in source_files.iter().enumerate() {
        let fname=sf.file_name().unwrap_or_default().to_string_lossy().to_string();
        let Ok(src_raw)=fs::read(&sf) else{continue;};
        let Ok(src_text)=std::str::from_utf8(&src_raw) else{continue;};
        if !src_text.contains("[\"profileKeys\"]"){continue;}
        let src_lines=lines_from_text(src_text); let src_ranges=pk_block_ranges(&src_lines);
        if src_ranges.is_empty(){continue;}
        let mut src_blocks:Vec<Vec<(String,String)>>=Vec::new();
        for (a,b) in &src_ranges {src_blocks.push(src_lines[a+1..*b].iter().filter_map(|l|parse_pk_entry(l)).map(|(k,v)|(norm_profile_key(&k),v)).collect());}
        if src_blocks.iter().all(|b|b.is_empty()){continue;}
        for tgt in &targets {
            let target_file=env.wtf_root.join("Account").join(&tgt.account).join("SavedVariables").join(&fname);
            if !target_file.is_file(){account_notes.push(format!("跳过账号级 profileKeys / {fname}：目标账号 {} 文件不存在",tgt.account));continue;}
            // Resolve junctions/symlinks so linked account-level directories are planned
            // and written as ONE physical file. Otherwise the second alias would fail
            // with a false "concurrent modification": the first alias' successful write
            // is actually visible through the second path too.
            let file_key=fs::canonicalize(&target_file).unwrap_or_else(|_|target_file.clone());
            if !current_texts.contains_key(&file_key) {
                let Ok(raw)=fs::read(&target_file) else{continue;};
                let Ok(text)=String::from_utf8(raw.clone()) else{account_notes.push(format!("跳过账号级 profileKeys / {fname}：目标账号 {} 非UTF-8，未做字节风险修改",tgt.account));continue;};
                original_bytes.insert(file_key.clone(),raw);current_texts.insert(file_key.clone(),text);account_for_path.insert(file_key.clone(),tgt.account.clone());file_for_path.insert(file_key.clone(),fname.clone());edit_paths.insert(file_key.clone(),target_file.clone());
            }
            let mut lines=lines_from_text(current_texts.get(&file_key).unwrap());
            let tranges=pk_block_ranges(&lines);
            let mut applied_here=0usize;
            for bi in (0..src_blocks.len().min(tranges.len())).rev() {
                let (start,end)=tranges[bi]; let mut pending:Vec<String>=Vec::new();
                for (src_norm,rawval) in &src_blocks[bi] {
                    let want:Option<String>=if *src_norm==format!("{} - {}",source.character,source.realm){Some(format!("{} - {}",tgt.character,tgt.realm))}else if source.guid.as_ref().map(|g|*src_norm==format!("Player-{g}")).unwrap_or(false){tgt.guid.as_ref().map(|g|format!("Player-{g}"))}else{None};
                    let Some(want_norm)=want else{continue;};
                    let (_,blk_end)=tranges[bi];
                    if let Some((idx,(rawk,_)))=((start+1)..blk_end).filter_map(|j|parse_pk_entry(&lines[j]).map(|(k,v)|(j,(k,v)))).find(|(_,(k,_))|norm_profile_key(k)==want_norm) {
                        if parse_pk_entry(&lines[idx]).map(|(_,v)|v!=*rawval).unwrap_or(false) {let nl=if lines[idx].ends_with("\r\n"){"\r\n"}else if lines[idx].ends_with('\n'){"\n"}else{""};lines[idx]=format!("[\"{}\"] = \"{}\",{}",lua_escape(&rawk),rawval,nl);applied_here+=1;change_log.entry(file_key.clone()).or_default().push(format!("profileKeys {} / {}：改为选择源配置方案「{}」",fname,want_norm,rawval));}
                    } else {
                        let nl=if end<lines.len()&&lines[end].ends_with("\r\n"){"\r\n"}else{"\n"};pending.push(format!("[\"{}\"] = \"{}\",{}",lua_escape(&want_norm),rawval,nl));applied_here+=1;change_log.entry(file_key.clone()).or_default().push(format!("profileKeys {} / {}：新增选择源配置方案「{}」",fname,want_norm,rawval));
                    }
                }
                if !pending.is_empty(){lines.splice(end..end,pending);}
            }
            if applied_here>0{current_texts.insert(file_key.clone(),lines.concat());}
        }
        plan_done+=targets.len();
        progress(SyncProgress::determinate("分析账号级所选配置方案（profileKeys）",plan_done,plan_total,format!("已分析 {} / {} 个源账号级文件",sf_idx+1,source_files.len())));
    }
    let mut account_edits:Vec<PlannedTextEdit>=Vec::new();
    for (key,orig) in &original_bytes {
        let after=current_texts.get(key).map(|s|s.as_bytes().to_vec()).unwrap_or_else(||orig.clone());
        if &after!=orig {let path=edit_paths.get(key).unwrap_or(key);account_edits.push(PlannedTextEdit{path:path.clone(),relative:slash_path(path.strip_prefix(&env.retail_root).unwrap_or(path)),account:account_for_path.get(key).cloned().unwrap_or_default(),file_name:file_for_path.get(key).cloned().unwrap_or_default(),before:orig.clone(),after,changes:change_log.remove(key).unwrap_or_default()});}
    }
    account_edits.sort_by(|a,b|a.relative.cmp(&b.relative));
    // ---- Build backup items: target character SV dirs + every account-level file that will be edited ----
    progress(SyncProgress::indeterminate("创建 S 完整备份（可回滚）",format!("复制并校验 {} 个目标的整个角色目录（含 SavedVariables 及其他文件），以及 {} 个账号级映射文件；此阶段可能较慢，进度条会循环显示。",targets.len(),account_edits.len())));
    let label_src=format!("{} / {} / {}",source.account,source.realm,source.character);
    let mut items=Vec::new();
    for c in &targets {items.push(make_item(&format!("role-sync:{}",char_key(c)),"角色配置同步：目标原整个角色目录（含SavedVariables及其他配置/缓存文件）",&format!("{} / {} / {}",c.account,c.realm,c.character),None,Some(&c.account),Some(&c.realm),Some(&c.character),&[char_dir_relative(env,c)]));}
    for e in &account_edits {items.push(make_item(&format!("role-sync-account|{}|{}",e.account,e.file_name),"角色配置同步：目标账号级所选配置映射（profileKeys）",&format!("{} / {}",e.account,e.file_name),Some(&e.file_name),Some(&e.account),None,None,&[e.relative.clone()]));}
    let mut man=create_backup(env,"S",&format!("语义角色同步：源 {label_src} → {} 个目标（复制各插件配置、改名/服务器/GUID、同步profileKeys选择）",targets.len()),items)?;
    let payload=payload_root(&env.backup_root,&man.id);
    // ---- Write personalized per-character active settings and account-level selected-profile edits ----
    let mut expected_writes:Vec<(PathBuf,Vec<u8>)>=Vec::new();
    let mut per_target_logs:Vec<String>=Vec::new();
    let mut sync_records:Vec<WritebackRecord>=Vec::new();
    let mut total_replacements=0usize;
    let apply_total=targets.len()*src_active.len()+account_edits.len();
    let mut apply_done=0usize;
    let apply:Result<()>=(||{
        for tgt in &targets {
            let tsv=env.wtf_root.join("Account").join(&tgt.account).join(&tgt.realm).join(&tgt.character).join("SavedVariables");
            let mut written=0usize; let mut unchanged=0usize; let mut reps=0usize;
            for art in &src_active {
                let src_path=source_sv.join(&art.plugin_file); let src_raw=fs::read(&src_path)?;
                let (new_bytes,n)=personalize_bytes(src_raw,source,tgt); reps+=n;
                let dst=tsv.join(&art.plugin_file); let old=if dst.exists(){fs::read(&dst)?}else{Vec::new()};
                if old!=new_bytes {
                    replace_file_checked(&dst,&new_bytes,&old)?;written+=1;
                    sync_records.push(WritebackRecord{relative_file:slash_path(dst.strip_prefix(&env.retail_root).unwrap_or(&dst)),outcome:format!("角色语义同步：按源角色配置创建/覆盖活动.lua并个人化为目标身份（{} 处名字/服务器/GUID替换）",n),source:format!("{} / {} / {}",source.account,source.realm,source.character)});
                } else {unchanged+=1;}
                expected_writes.push((dst,new_bytes));
                apply_done+=1;
                progress(SyncProgress::determinate("逐插件语义同步角色配置",apply_done,apply_total,format!("{} / {} / {} ← 源配置 {}（{} 个文件已处理）",tgt.account,tgt.realm,tgt.character,art.plugin_file,apply_done)));
            }
            let source_names:HashSet<String>=src_active.iter().map(|a|a.plugin_file.clone()).collect();
            let target_only=fs::read_dir(&tsv).into_iter().flatten().flatten().filter(|e|e.file_type().map(|t|t.is_file()).unwrap_or(false)).filter_map(|e|{let n=e.file_name().to_string_lossy().to_string();(n.ends_with(".lua")&&!source_names.contains(&n)).then_some(n)}).count();
            total_replacements+=reps;
            per_target_logs.push(format!("{} / {} / {}：写入并校验 {} 个插件配置；{} 个与源转换结果已相同；共替换 {} 处名字/服务器/GUID；保留目标独有的 {} 个活动 .lua 与全部 .lua.bak。",tgt.account,tgt.realm,tgt.character,written,unchanged,reps,target_only));
        }
        for e in &account_edits {replace_file_checked(&e.path,&e.after,&e.before)?;expected_writes.push((e.path.clone(),e.after.clone()));for ch in &e.changes{sync_records.push(WritebackRecord{relative_file:e.relative.clone(),outcome:ch.clone(),source:e.account.clone()});}apply_done+=1;progress(SyncProgress::determinate("更新账号级 profileKeys 选择",apply_done,apply_total,format!("{} / {} 个目标插件文件已处理；正在写入账号级 {}",apply_done,apply_total,e.file_name)));}
        Ok(())
    })();
    if let Err(e)=apply {
        progress(SyncProgress::indeterminate("同步失败，正在自动回滚","正从本次 S 备份恢复所有目标原角色目录与账号级映射文件…"));
        let refs:Vec<&BackupItem>=man.items.iter().collect();let rb=restore_roots_from_manifest(env,&man,&payload,&refs);
        man.status=if rb.is_ok(){"failed_rolled_back".into()}else{"failed_rollback_failed".into()};man.note=format!("{}；应用阶段失败并{}自动回滚：{e:#}",man.note,if rb.is_ok(){""}else{"未能完全"});let _=save_manifest(&env.backup_root,&man);
        bail!("角色配置同步失败：{e:#}；已尝试自动回滚{}；原目标备份 {}。",if rb.is_ok(){"成功"}else{"失败，请用备份手动恢复"},man.id);
    }
    // ---- Independent post-write byte comparison ----
    progress(SyncProgress::determinate("独立回读校验",0,expected_writes.len(),format!("重新读取 {} 个已写入文件并逐字节比对…",expected_writes.len())));
    let mut verify_failed:Option<String>=None;
    for (vi,(p,expected)) in expected_writes.iter().enumerate() {match fs::read(p){Ok(got) if &got==expected=>{},Ok(_)=>verify_failed=Some(format!("写入后内容与预期不一致：{}",p.display())),Err(e)=>verify_failed=Some(format!("写入后无法回读 {}：{e}",p.display()))};if verify_failed.is_some(){break;}progress(SyncProgress::determinate("独立回读校验",vi+1,expected_writes.len(),format!("校验 {}/{}：{}",vi+1,expected_writes.len(),p.display())));}
    if let Some(err)=verify_failed {progress(SyncProgress::indeterminate("校验失败，正在自动回滚","正从本次 S 备份恢复所有目标原角色目录与账号级映射文件…"));let refs:Vec<&BackupItem>=man.items.iter().collect();let rb=restore_roots_from_manifest(env,&man,&payload,&refs);man.status=if rb.is_ok(){"failed_rolled_back".into()}else{"failed_rollback_failed".into()};man.note=format!("{}；回读校验失败并{}自动回滚：{err}",man.note,if rb.is_ok(){""}else{"未能完全"});let _=save_manifest(&env.backup_root,&man);bail!("角色配置同步校验失败：{err}；已尝试自动回滚{}。",if rb.is_ok(){"成功"}else{"失败，请用备份手动恢复"});}
    progress(SyncProgress::indeterminate("保存同步清单与校验结果","写入 S 备份 manifest（逐文件/逐 profileKeys 变更日志）…"));
    man.sync_source=Some(label_src.clone());man.sync_targets=targets.iter().map(|c|format!("{} / {} / {}",c.account,c.realm,c.character)).collect();man.status="synced_semantic".into();man.writeback_log=sync_records;save_manifest(&env.backup_root,&man)?;
    let changed_mappings:usize=account_edits.iter().map(|e|e.changes.len()).sum();
    let mut details=vec![format!("源角色：{label_src}。语义同步：不是链接，也不是保留源名字的原样复制。"),format!("逐角色配置：源 {} 个活动插件 .lua 提取设置；对每个目标复制其配置内容，并把源角色名/服务器/已映射GUID替换成目标的值（目标名包含源名也不会二次替换）。共 {} 个目标，合计 {} 处标识替换。",src_active.len(),targets.len(),total_replacements),format!("账号级插件方案选择：修改 {} 个 profileKeys 文件、{} 条目标角色的选定方案，使每个插件的目标角色与源角色选择同一配置方案。",account_edits.len(),changed_mappings),format!("原目标逐角色目录和涉及账号级映射文件已备份到 {}。",man.id)];details.extend(per_target_logs);if !account_notes.is_empty(){details.push("账号级映射提示：".into());details.extend(account_notes);}details.push("恢复：S 快照中“目标原逐角色目录”按目标角色恢复；账号级 profileKeys 文件作为独立项目列出，可恢复映射。成功后已恢复项自动删除。".into());
    Ok(OpResult::success("角色配置语义同步完成并已校验",details,Some(man.id)))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConflictPolicy {
    NewerWins,
    SourceWins,
    TargetWins,
    AddMissingOnly,
}
impl ConflictPolicy {
    pub fn labels() -> &'static [&'static str] {
        &["较新修改时间优先（推荐）", "主账号优先（冲突不覆盖）", "回写目标账号优先", "只补充缺失文件"]
    }
    pub fn from_label(s: &str) -> Self {
        match s {
            "主账号优先（冲突不覆盖）" => Self::SourceWins,
            "回写目标账号优先" => Self::TargetWins,
            "只补充缺失文件" => Self::AddMissingOnly,
            _ => Self::NewerWins,
        }
    }
}

fn active_lua_files(dir: &Path) -> BTreeMap<String, PathBuf> {
    let mut m = BTreeMap::new();
    if let Ok(rd) = fs::read_dir(dir) {
        for e in rd.flatten() {
            if !e.file_type().map(|t| t.is_file()).unwrap_or(false) { continue; }
            let name = e.file_name().to_string_lossy().to_string();
            if name.to_ascii_lowercase().ends_with(".lua") { m.insert(name, e.path()); }
        }
    }
    m
}

/// D: snapshot involved accounts, merge selected original account settings into the source
/// account-level SavedVariables directory (top-level active .lua files only), then replace
/// each target directory by an NTFS junction pointing at the source directory.
pub fn sync_accounts_d(env: &Environment, source: &str, targets: &[String], write_back: bool, policy: ConflictPolicy) -> Result<OpResult> {
    let accounts: HashMap<String, PathBuf> = list_account_dirs(env).into_iter().filter_map(|p| Some((p.file_name()?.to_string_lossy().to_string(), p.join("SavedVariables")))).collect();
    let source_dir = accounts.get(source).ok_or_else(|| anyhow!("主账号不存在：{source}"))?.clone();
    if !source_dir.is_dir() { bail!("主账号 SavedVariables 不存在：{}", source_dir.display()); }
    if fs::symlink_metadata(&source_dir)?.file_type().is_symlink() { bail!("主账号本身是链接；请直接选择它指向的真实数据账号作为主账号，避免嵌套链接。"); }
    let mut tg = Vec::new();
    for t in targets {
        if t == source { continue; }
        if tg.contains(t) { continue; }
        let d = accounts.get(t).ok_or_else(|| anyhow!("目标账号不存在：{t}"))?.clone();
        if !d.is_dir() { bail!("目标账号 SavedVariables 不存在：{}", d.display()); }
        if fs::symlink_metadata(&d)?.file_type().is_symlink() {
            let res = fs::canonicalize(&d).unwrap_or(d.clone());
            if res == fs::canonicalize(&source_dir)? { continue; }
            bail!("目标账号 {t} 已链接到其他位置（{}），为避免链接链/误删，未执行。请先按账号恢复其原始备份。", res.display());
        }
        tg.push(t.clone());
    }
    if tg.is_empty() { return Ok(OpResult::error("没有可同步的目标账号", vec!["请选择至少一个与主账号不同、且当前为普通目录的目标账号。".into()])); }
    tg.sort();
    let source_name = source.to_string();
    let rel_sv = |acct: &str| format!("WTF/Account/{acct}/SavedVariables");
    let mut items = vec![make_item(&format!("account:{source_name}"), "账号级SavedVariables原始目录", &format!("{source_name}（主账号）"), None, Some(&source_name), None, None, &[rel_sv(&source_name)])];
    for t in &tg { items.push(make_item(&format!("account:{t}"), "账号级SavedVariables原始目录", t, None, Some(t), None, None, &[rel_sv(t)])); }
    let mut man = create_backup(env, "D", &format!("同步账号级SavedVariables：主账号 {source} → {}", tg.join("、")), items)?;
    let payload = payload_root(&env.backup_root, &man.id);
    let mut logs: Vec<WritebackRecord> = Vec::new();
    let result: Result<()> = (|| {
        if write_back {
            for t in &tg {
                // Work from the verified backup copy of the target's original settings.
                let t_backup = safe_join_relative(&payload, &rel_sv(t));
                let target_files = active_lua_files(&t_backup);
                for (name, from) in target_files {
                    let to = source_dir.join(&name);
                    let relfile = format!("Account/{source}/SavedVariables/{name}");
                    if !to.exists() {
                        copy_file_atomicish(&from, &to)?;
                        if sha256_file(&from)? != sha256_file(&to)? { bail!("回写校验失败：{name}"); }
                        logs.push(WritebackRecord { relative_file: relfile, outcome: format!("目标 {t} 原有文件在共享目录缺失，已补充"), source: t.clone() });
                        continue;
                    }
                    let hs = sha256_file(&to)?;
                    let ht = sha256_file(&from)?;
                    if hs == ht {
                        logs.push(WritebackRecord { relative_file: relfile, outcome: format!("与主账号内容相同，无需写入（{t}）"), source: t.clone() });
                        continue;
                    }
                    let take_target = match policy {
                        ConflictPolicy::NewerWins => {
                            let ms = fs::metadata(&to)?.modified().ok();
                            let mt = fs::metadata(&from)?.modified().ok();
                            matches!((ms, mt), (Some(a), Some(b)) if b > a)
                        }
                        ConflictPolicy::TargetWins => true,
                        ConflictPolicy::SourceWins | ConflictPolicy::AddMissingOnly => false,
                    };
                    if take_target {
                        fs::copy(&from, &to).with_context(|| format!("回写覆盖失败：{}", to.display()))?;
                        if sha256_file(&to)? != ht { bail!("回写覆盖后校验失败：{name}"); }
                        logs.push(WritebackRecord { relative_file: relfile, outcome: format!("冲突：主账号较旧/策略允许，已写回 {t} 的原有版本"), source: t.clone() });
                    } else {
                        logs.push(WritebackRecord { relative_file: relfile, outcome: format!("冲突：按策略保留主账号版本（未覆盖为 {t} 的旧/被让出版本）"), source: t.clone() });
                    }
                }
            }
        }
        for t in &tg {
            let target_dir = env.wtf_root.join("Account").join(t).join("SavedVariables");
            remove_existing(&target_dir)?;
            create_junction(&target_dir, &source_dir).with_context(|| format!("为目标账号 {t} 创建链接失败"))?;
        }
        Ok(())
    })();
    if let Err(e) = result {
        // Automatic rollback from the just-created complete backup.
        let refs: Vec<&BackupItem> = man.items.iter().collect();
        let rb = restore_roots_from_manifest(env, &man, &payload, &refs);
        bail!("D 同步失败：{e:#}。已尝试自动回滚{}；完整备份 {}。", if rb.is_ok() { "成功" } else { "失败，请从备份手动恢复" }, man.id);
    }
    man.sync_source = Some(source.to_string());
    man.sync_targets = tg.clone();
    man.conflict_policy = Some(format!("{policy:?}"));
    man.writeback_log = logs.clone();
    man.status = "synced".into();
    save_manifest(&env.backup_root, &man)?;
    let copied = logs.iter().filter(|x| x.outcome.contains("已补充") || x.outcome.contains("已写回")).count();
    let same = logs.iter().filter(|x| x.outcome.contains("相同")).count();
    let kept = logs.iter().filter(|x| x.outcome.contains("保留主账号")).count();
    let mut details = vec![format!("主账号 {source} 的账号级 SavedVariables 已作为共享目录；目标 {} 已改为目录联接（junction）。", tg.join("、")), format!("回写日志 {} 条：写入/补充 {}，内容相同 {}，冲突保留主账号 {}。", logs.len(), copied, same, kept), "同步的是整个账号级 SavedVariables 目录；合并回写只处理顶层活动 .lua 文件，不把目标原有 .bak 当设置覆盖。".into()];
    if !write_back { details.push("你选择了不回写：目标账号原设置仅保存在本次备份中。".into()); }
    Ok(OpResult::success("账号级 SavedVariables 链接同步完成", details, Some(man.id)))
}
