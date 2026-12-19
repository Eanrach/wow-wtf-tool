use crate::model::*;
use crate::util::*;
use anyhow::Result;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

fn is_account_dir(name: &str) -> bool {
    name != "SavedVariables" && !name.starts_with('.')
}

pub fn list_account_dirs(env: &Environment) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(rd) = fs::read_dir(env.wtf_root.join("Account")) {
        for e in rd.flatten() {
            if e.file_type().map(|t| t.is_dir()).unwrap_or(false) && is_account_dir(&e.file_name().to_string_lossy()) {
                out.push(e.path());
            }
        }
    }
    out.sort();
    out
}

#[derive(Clone, Debug)]
struct LuaEntry {
    key: String,
    value_start: usize,
    value_end: usize,
}

fn skip_string(bytes: &[u8], start: usize) -> Option<usize> {
    if bytes.get(start) != Some(&b'"') { return None; }
    let mut i = start + 1;
    while i < bytes.len() {
        if bytes[i] == b'\\' { i += 2; continue; }
        if bytes[i] == b'"' { return Some(i + 1); }
        i += 1;
    }
    None
}

fn find_matching_brace(bytes: &[u8], open: usize) -> Option<usize> {
    if bytes.get(open) != Some(&b'{') { return None; }
    let mut depth = 0i32;
    let mut i = open;
    while i < bytes.len() {
        match bytes[i] {
            b'"' => { i = skip_string(bytes, i)?; continue; }
            b'{' => depth += 1,
            b'}' => { depth -= 1; if depth == 0 { return Some(i); } }
            _ => {}
        }
        i += 1;
    }
    None
}

fn find_bytes(hay: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() { return Some(0); }
    hay.windows(needle.len()).position(|w| w == needle)
}

fn parse_direct_entries(bytes: &[u8], open: usize, close: usize) -> Vec<LuaEntry> {
    let mut out = Vec::new();
    let mut i = open + 1;
    while i < close {
        while i < close && matches!(bytes[i], b' ' | b'\t' | b'\r' | b'\n') { i += 1; }
        if i >= close || bytes[i] != b'[' || bytes.get(i + 1) != Some(&b'"') { break; }
        let key_end = match skip_string(bytes, i + 1) { Some(v) => v, None => break };
        let key = String::from_utf8_lossy(&bytes[i + 2..key_end - 1]).to_string();
        let mut j = key_end;
        while j < close && bytes[j] != b'{' && bytes[j] != b'"' && bytes[j] != b',' && bytes[j] != b'\n' { j += 1; }
        let value_start;
        let value_end;
        if j < close && bytes[j] == b'{' {
            value_start = j;
            let e = match find_matching_brace(bytes, j) { Some(v) => v, None => break };
            value_end = e + 1;
        } else if j < close && bytes[j] == b'"' {
            value_start = j;
            value_end = match skip_string(bytes, j) { Some(v) => v, None => break };
        } else {
            value_start = j;
            while j < close && bytes[j] != b',' && bytes[j] != b'\n' { j += 1; }
            value_end = j;
        }
        let mut k = value_end;
        while k < close && matches!(bytes[k], b' ' | b'\t') { k += 1; }
        if k < close && bytes[k] == b',' { k += 1; }
        while k < close && matches!(bytes[k], b' ' | b'\t') { k += 1; }
        if k < close && bytes[k] == b'\r' { k += 1; }
        if k < close && bytes[k] == b'\n' { k += 1; }
        out.push(LuaEntry { key, value_start, value_end });
        i = k;
    }
    out
}

#[derive(Default, Clone)]
struct SeenChar {
    guid: Option<String>,
    last_seen: Option<u64>,
}

fn parse_saved_instances(path: &Path) -> HashMap<String, SeenChar> {
    let mut map = HashMap::new();
    let bytes = match fs::read(path) { Ok(v) => v, Err(_) => return map };
    let marker = b"[\"Toons\"] = {";
    let pos = match find_bytes(&bytes, marker) { Some(v) => v, None => return map };
    let open = pos + marker.len() - 1;
    let close = match find_matching_brace(&bytes, open) { Some(v) => v, None => return map };
    for e in parse_direct_entries(&bytes, open, close) {
        if e.value_end <= e.value_start || bytes[e.value_start] != b'{' { continue; }
        let body = &bytes[e.value_start..e.value_end];
        let mut seen = SeenChar::default();
        if let Some(gp) = find_bytes(body, b"[\"GUID\"] = \"Player-") {
            let start = gp + b"[\"GUID\"] = \"Player-".len();
            if let Some(endrel) = body[start..].iter().position(|&c| c == b'"') {
                seen.guid = Some(String::from_utf8_lossy(&body[start..start + endrel]).to_string());
            }
        }
        if let Some(lp) = find_bytes(body, b"[\"LastSeen\"] = ") {
            let start = lp + b"[\"LastSeen\"] = ".len();
            let end = body[start..].iter().position(|c| !c.is_ascii_digit()).map(|x| start + x).unwrap_or(body.len());
            seen.last_seen = String::from_utf8_lossy(&body[start..end]).parse().ok();
        }
        if seen.guid.is_some() || seen.last_seen.is_some() {
            map.insert(e.key, seen);
        }
    }
    map
}

fn parse_roster(path: &Path) -> Vec<(String, i64, i64)> {
    let mut out = Vec::new();
    let Ok(text) = fs::read_to_string(path) else { return out };
    for line in text.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() == 3 && parts[0].parse::<i64>().is_ok() && parts[2].parse::<i64>().is_ok() && parts[1].contains('-') {
            out.push((parts[1].to_string(), parts[0].parse().unwrap_or(0), parts[2].parse().unwrap_or(0)));
        }
    }
    out
}

pub fn scan_a(env: &Environment) -> ScanA {
    let now = now_unix();
    let mut result = ScanA { chars: Vec::new(), roster_counts: Vec::new(), notes: Vec::new() };
    for acc in list_account_dirs(env) {
        let account = acc.file_name().unwrap_or_default().to_string_lossy().to_string();
        let roster: HashSet<String> = parse_roster(&acc.join("character-list-order.txt")).into_iter().map(|x| x.0).collect();
        let old_roster: HashSet<String> = parse_roster(&acc.join("character-list-order.old")).into_iter().map(|x| x.0).collect();
        result.roster_counts.push((account.clone(), roster.len(), old_roster.len()));
        let seen = parse_saved_instances(&acc.join("SavedVariables").join("SavedInstances.lua"));
        let mut realm_dirs = Vec::new();
        if let Ok(rd) = fs::read_dir(&acc) {
            for e in rd.flatten() {
                if e.file_type().map(|t| t.is_dir()).unwrap_or(false) && is_account_dir(&e.file_name().to_string_lossy()) {
                    realm_dirs.push(e.path());
                }
            }
        }
        realm_dirs.sort();
        let mut account_chars = Vec::new();
        for realm_path in realm_dirs {
            let realm = realm_path.file_name().unwrap_or_default().to_string_lossy().to_string();
            let mut chars = Vec::new();
            if let Ok(rd) = fs::read_dir(&realm_path) {
                for e in rd.flatten() {
                    if e.file_type().map(|t| t.is_dir()).unwrap_or(false) { chars.push(e.path()); }
                }
            }
            chars.sort();
            for cp in chars {
                let character = cp.file_name().unwrap_or_default().to_string_lossy().to_string();
                let identity = format!("{character} - {realm}");
                let sv = cp.join("SavedVariables");
                let mut c = CharacterConfig { account: account.clone(), realm: realm.clone(), character: character.clone(), identity: identity.clone(), ..Default::default() };
                let mut candidates: Vec<(PathBuf, bool)> = Vec::new();
                if let Ok(rd) = fs::read_dir(&sv) {
                    for e in rd.flatten() {
                        if !e.file_type().map(|t| t.is_file()).unwrap_or(false) { continue; }
                        let n = e.file_name().to_string_lossy().to_string();
                        let lower = n.to_ascii_lowercase();
                        if lower.ends_with(".lua") { candidates.push((e.path(), false)); }
                        else if lower.ends_with(".lua.bak") { candidates.push((e.path(), true)); }
                    }
                }
                candidates.sort_by(|a, b| a.0.file_name().cmp(&b.0.file_name()));
                for (p, is_bak) in candidates {
                    let n = p.file_name().unwrap_or_default().to_string_lossy().to_string();
                    let md = fs::metadata(&p).ok();
                    let size = md.as_ref().map(|m| m.len()).unwrap_or(0);
                    let mt = md.as_ref().and_then(|m| m.modified().ok()).and_then(system_time_unix);
                    let plugin_file = if is_bak { n.strip_suffix(".bak").unwrap_or(&n).to_string() } else { n.clone() };
                    let plugin = plugin_file.strip_suffix(".lua").unwrap_or(&plugin_file).to_string();
                    let rel = slash_path(p.strip_prefix(&env.wtf_root).unwrap_or(&p));
                    if is_bak { c.backup_count += 1; c.backup_bytes += size; }
                    else { c.active_count += 1; c.active_bytes += size; }
                    c.latest_modified = c.latest_modified.max(mt);
                    c.files.push(CharArtifact { plugin_file, plugin, relative_path: rel, kind: if is_bak { "自动备份 .lua.bak".into() } else { "活动 .lua".into() }, bytes: size, modified: mt });
                }
                c.latest_text = fmt_unix(c.latest_modified);
                let si = seen.get(&identity).cloned();
                let mapped_guid = si.as_ref().and_then(|s| s.guid.clone());
                let last_seen = si.as_ref().and_then(|s| s.last_seen);
                c.last_seen = last_seen;
                c.guid = mapped_guid.clone();
                let recent_activity = c.latest_modified.map(|t| now.saturating_sub(t) < 14 * 86400).unwrap_or(false)
                    || last_seen.map(|t| now.saturating_sub(t) < 14 * 86400).unwrap_or(false);
                if roster.is_empty() {
                    c.status = "无法判定：缺少当前名册".into();
                    c.evidence = "未读取到 character-list-order.txt，仅列出配置，不自动推荐清理。".into();
                } else if let Some(g) = mapped_guid.as_ref() {
                    if roster.contains(g) {
                        c.status = "现存（本机名册/GUID 匹配）".into();
                        c.evidence = format!("SavedInstances 将角色映射到 GUID {g}，该 GUID 在当前 character-list-order.txt 中。");
                    } else if recent_activity {
                        c.status = "不确定：名册未列但近期有活动".into();
                        c.evidence = format!("SavedInstances GUID {g} 不在当前名册；但最近文件/LastSeen 在14天内，名册可能异常，不建议直接清理。");
                    } else {
                        c.status = "疑似已不存在（GUID 不在当前名册）".into();
                        c.evidence = format!("SavedInstances GUID {g} 不在当前名册，且最近活动较早；请结合游戏内核对。");
                        c.candidate = true;
                    }
                } else {
                    c.evidence = "本地 SavedInstances 没有该角色的名称→GUID 映射。".into();
                    // Compared later after all accounts are scanned.
                    c.status = "待比对".into();
                }
                account_chars.push(c);
            }
        }
        // Roster-count heuristic: only mark otherwise unmapped dirs if directories outnumber roster GUIDs.
        let active_mapped = account_chars.iter().filter(|c| c.status.starts_with("现存")).count();
        if !roster.is_empty() && account_chars.len() > roster.len() {
            let dir_count = account_chars.len();
            let id_count = roster.len();
            for c in account_chars.iter_mut().filter(|c| c.status == "待比对") {
                if c.active_count + c.backup_count == 0 {
                    c.status = "可能现存：没有 SavedVariables（新角色/未加载插件）".into();
                    c.evidence.push_str(" 目录内没有逐角色 SavedVariables，不把空目录当作已删配置清理。");
                } else if c.latest_modified.map(|t| now.saturating_sub(t) < 14 * 86400).unwrap_or(false) || c.last_seen.map(|t| now.saturating_sub(t) < 14 * 86400).unwrap_or(false) {
                    c.status = "不确定：名册数量不足，但目录近期有活动".into();
                    c.evidence.push_str(&format!(" 目录数 {dir_count} 多于名册 ID {id_count}，但此目录近期仍写入，可能是名册异常或现存角色，不建议直接清理。"));
                } else {
                    c.candidate = true;
                    c.status = format!("待核对：名册 ID 不足且配置长期未写入");
                    c.evidence.push_str(&format!(" 目录数 {dir_count} 多于名册 ID {id_count}；该目录有 SavedVariables 且最近活动较早，可能已失效，请结合游戏内角色列表核对。"));
                }
            }
        } else {
            let dir_count = account_chars.len();
            let id_count = roster.len();
            for c in account_chars.iter_mut().filter(|c| c.status == "待比对") {
                c.status = "可能现存（名册 ID 余量足够；缺名称映射）".into();
                c.evidence.push_str(&format!(" 当前目录 {dir_count} 个、名册 ID {id_count} 个、其中已确认映射存活 {active_mapped} 个；没有数量缺口，不列为清理候选。"));
            }
        }
        result.chars.extend(account_chars);
    }
    result.chars.sort_by(|a, b| (a.account.clone(), a.candidate, a.realm.clone(), a.character.clone()).cmp(&(b.account.clone(), b.candidate, b.realm.clone(), b.character.clone())));
    result.notes.push("A 的自动判定是离线证据启发式：优先 SavedInstances 的 角色-Realms→GUID 与本机名册/活动时间交叉；名册不完整时仅标为待核对，不强制选中。".into());
    result
}

#[derive(Default, Clone)]
struct AddonBase {
    folder: String,
    title: String,
    version: String,
    author: String,
    saved: Vec<String>,
    saved_char: Vec<String>,
    dir_bytes: u64,
    dir_files: usize,
    dir_modified: Option<u64>,
    description: String,
    category: String,
    group: String,
    load_on_demand: bool,
    required_deps: Vec<String>,
    curse_project_id: String,
    website: String,
}

fn parse_toc_header(text: &str, key: &str) -> String {
    for l in text.lines() {
        let t = l.trim().trim_start_matches('\u{feff}');
        if let Some(rest) = t.strip_prefix("##") {
            if let Some((k, v)) = rest.split_once(':') {
                if k.trim().eq_ignore_ascii_case(key) { return v.trim().to_string(); }
            }
        }
    }
    String::new()
}

fn parse_toc_vars(text: &str, key: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for l in text.lines() {
        let t = l.trim().trim_start_matches('\u{feff}');
        if let Some(rest) = t.strip_prefix("##") {
            if let Some((k, v)) = rest.split_once(':') {
                if k.trim().eq_ignore_ascii_case(key) {
                    for x in v.split(|c: char| c == ',' || c.is_whitespace()) {
                        let x = x.trim().trim_end_matches(".lua");
                        if !x.is_empty() && !out.iter().any(|o| o.eq_ignore_ascii_case(x)) { out.push(x.to_string()); }
                    }
                }
            }
        }
    }
    out
}

fn read_toc_text(path: &Path) -> String {
    fs::read(path).map(|b| String::from_utf8_lossy(&b).to_string()).unwrap_or_default()
}

fn discover_addons(env: &Environment) -> Vec<AddonBase> {
    let mut out = Vec::new();
    let root = env.retail_root.join("Interface").join("AddOns");
    let Ok(rd) = fs::read_dir(&root) else { return out };
    for e in rd.flatten() {
        if !e.file_type().map(|t| t.is_dir()).unwrap_or(false) { continue; }
        let folder = e.file_name().to_string_lossy().to_string();
        let dir = e.path();
        let mut tocs: Vec<PathBuf> = fs::read_dir(&dir).into_iter().flatten().flatten().filter_map(|x| {
            let p = x.path();
            (p.is_file() && p.extension().and_then(|s| s.to_str()).map(|x| x.eq_ignore_ascii_case("toc")).unwrap_or(false)).then_some(p)
        }).collect();
        tocs.sort();
        let mut base = AddonBase { folder: folder.clone(), title: folder.clone(), ..Default::default() };
        for toc in tocs {
            let text = read_toc_text(&toc);
            if base.title == folder { let t = clean_wow_title(parse_toc_header(&text, "Title")); if !t.is_empty() { base.title = t; } }
            if base.version.is_empty() { base.version = parse_toc_header(&text, "Version"); }
            if base.author.is_empty() { base.author = parse_toc_header(&text, "Author"); }
            if base.description.is_empty() { for key in ["Notes-zhCN","Notes","Description"] { let v=clean_wow_title(parse_toc_header(&text,key)); if !v.is_empty(){base.description=v;break;} } }
            if base.category.is_empty() { for key in ["Category-zhCN","Category","Group-zhCN","Group"] { let v=clean_wow_title(parse_toc_header(&text,key)); if !v.is_empty(){base.category=v;break;} } }
            if base.group.is_empty() { for key in ["Group-zhCN","Group"] { let v=clean_wow_title(parse_toc_header(&text,key)); if !v.is_empty(){base.group=v;break;} } }
            if !base.load_on_demand { let v=parse_toc_header(&text,"LoadOnDemand"); if v=="1"||v.eq_ignore_ascii_case("true"){base.load_on_demand=true;} }
            if base.required_deps.is_empty() { for key in ["RequiredDeps","Dependencies"] { let v=parse_toc_header(&text,key); if !v.is_empty(){for part in v.split(|c:char|c==','||c.is_whitespace()){let p=part.trim();if !p.is_empty()&&!base.required_deps.iter().any(|x|x.eq_ignore_ascii_case(p)){base.required_deps.push(p.to_string());}}} } }
            if base.curse_project_id.is_empty(){base.curse_project_id=parse_toc_header(&text,"X-Curse-Project-ID");}
            if base.website.is_empty(){base.website=parse_toc_header(&text,"X-Website");}
            for v in parse_toc_vars(&text, "SavedVariables") { if !base.saved.iter().any(|x| x.eq_ignore_ascii_case(&v)) { base.saved.push(v); } }
            for v in parse_toc_vars(&text, "SavedVariablesPerCharacter") { if !base.saved_char.iter().any(|x| x.eq_ignore_ascii_case(&v)) { base.saved_char.push(v); } }
        }
        let (bytes, files, latest) = dir_stats(&dir);
        base.dir_bytes = bytes;
        base.dir_files = files;
        base.dir_modified = latest;
        out.push(base);
    }
    out.sort_by(|a, b| a.folder.to_ascii_lowercase().cmp(&b.folder.to_ascii_lowercase()));
    out
}

fn dir_stats(dir: &Path) -> (u64, usize, Option<u64>) {
    let mut bytes = 0u64;
    let mut files = 0usize;
    let mut latest = mtime(dir);
    for e in walkdir::WalkDir::new(dir).follow_links(false).into_iter().filter_map(Result::ok) {
        if e.file_type().is_file() {
            files += 1;
            if let Ok(md) = e.metadata() {
                bytes += md.len();
                latest = latest.max(md.modified().ok().and_then(system_time_unix));
            }
        }
    }
    (bytes, files, latest)
}

fn parse_sv_name(name: &str) -> Option<(String, bool)> {
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(".lua") { return Some((name[..name.len() - 4].to_string(), false)); }
    if lower.ends_with(".lua.bak") { return Some((name[..name.len() - 8].to_string(), true)); }
    None
}

fn claim_for(stem: &str, addons: &[AddonBase]) -> Vec<String> {
    let sl = stem.to_ascii_lowercase();
    // SavedVariables files are named after the loading AddOn/TOC (normally its folder).
    // The identifiers inside `## SavedVariables` are Lua global names, not file names.
    let mut owners: Vec<String> = addons.iter().filter(|a| a.folder.eq_ignore_ascii_case(stem)).map(|a| a.folder.clone()).collect();
    if owners.is_empty() {
        // Multi-module packages often save extra files as <MainAddon>_<Module>.lua.
        let mut scored: Vec<(usize, String)> = addons.iter().filter_map(|a| {
            let f = a.folder.to_ascii_lowercase();
            (f.len() >= 4 && (sl.starts_with(&(f.clone() + "_")) || sl.starts_with(&(f.clone() + "-")) || (sl.starts_with(&f) && sl.len() > f.len()))).then_some((f.len(), a.folder.clone()))
        }).collect();
        scored.sort_by(|a, b| b.0.cmp(&a.0));
        if let Some((_, f)) = scored.first() { owners.push(f.clone()); }
    }
    owners
}

fn clean_wow_title(mut s: String) -> String {
    // DBM and other addons put color escape markup in their TOC Title.
    loop {
        let Some(pos) = s.find("|c") else { break; };
        let rest = &s[pos + 2..];
        if rest.len() >= 8 && rest.as_bytes()[..8].iter().all(|b| b.is_ascii_hexdigit()) {
            s.replace_range(pos..pos + 10, "");
        } else { break; }
    }
    s.replace("|r", "").trim().to_string()
}

fn percent_encode_query(s:&str)->String {
    let mut out=String::new();
    for b in s.as_bytes(){if b.is_ascii_alphanumeric()||matches!(*b,b'-'|b'_'|b'.'|b'~'){out.push(*b as char);}else{out.push_str(&format!("%{:02X}",b));}}
    out
}

fn curseforge_search_url(title:&str)->String { format!("https://www.curseforge.com/wow/addons?search={}",percent_encode_query(title.trim())) }

fn curseforge_id_url(id:&str)->String {
    let id=id.trim();
    if !id.is_empty()&&id.bytes().all(|b|b.is_ascii_digit()){format!("https://www.curseforge.com/projects/{id}")}else{format!("https://www.curseforge.com/wow/addons/{}",percent_encode_query(id))}
}

fn normalized_cf_project(raw:&str)->Option<String> {
    let v=raw.trim();if v.is_empty(){return None;}
    if v.bytes().all(|b|b.is_ascii_digit()){Some(v.to_string())}else{Some(v.to_ascii_lowercase())}
}

/// Build the installed-plugin catalog. Different installed folders/modules can be
/// one CurseForge project: group by `X-Curse-Project-ID`; modules without an ID
/// inherit it through their required dependency chain (or a direct CurseForge
/// X-Website URL). Unidentified addons stay individual with a CurseForge search link.
pub fn plugin_catalog(scan:&ScanC)->Vec<PluginCatalogEntry>{
    let addons=&scan.addons;
    let by_folder:HashMap<String,usize>=addons.iter().enumerate().map(|(i,a)|(a.folder.to_ascii_lowercase(),i)).collect();
    let mut resolved:Vec<Option<String>>=addons.iter().map(|a|normalized_cf_project(a.curse_project_id.as_deref().unwrap_or(""))).collect();
    let mut inherited_from:Vec<Option<String>>=vec![None;addons.len()];
    for _ in 0..addons.len(){
        let mut changed=false;
        for i in 0..addons.len(){
            if resolved[i].is_some(){continue;}
            let mut from=None;
            for dep in &addons[i].required_deps{
                if let Some(&j)=by_folder.get(&dep.to_ascii_lowercase()){
                    if let Some(id)=resolved[j].clone(){from=Some((id,addons[j].folder.clone()));break;}
                }
            }
            if let Some((id,folder))=from{resolved[i]=Some(id);inherited_from[i]=Some(folder);changed=true;}
        }
        if !changed{break;}
    }
    let direct_cf_website=|i:usize|->Option<String>{let w=addons[i].website.trim();let wl=w.to_ascii_lowercase();(wl.starts_with("https://www.curseforge.com/wow/addons/")||wl.starts_with("https://curseforge.com/wow/addons/")).then(||w.to_string())};
    let mut groups:BTreeMap<String,Vec<usize>>=BTreeMap::new();
    for i in 0..addons.len(){
        let key=if let Some(id)=&resolved[i]{format!("cf:{}",id)}else if let Some(url)=direct_cf_website(i){format!("cfurl:{}",url.to_ascii_lowercase())}else{format!("folder:{}",addons[i].folder.to_ascii_lowercase())};
        groups.entry(key).or_default().push(i);
    }
    let mut out=Vec::new();
    for (key,members) in groups{
        // Prefer the module that actually declares the project ID. For duplicate IDs
        // or dependencies choose the shortest/root-looking folder deterministically.
        let mut declaring:Vec<usize>=members.iter().copied().filter(|i|normalized_cf_project(addons[*i].curse_project_id.as_deref().unwrap_or("")).is_some()).collect();
        declaring.sort_by(|a,b|addons[*a].folder.len().cmp(&addons[*b].folder.len()).then(addons[*a].folder.to_ascii_lowercase().cmp(&addons[*b].folder.to_ascii_lowercase())));
        let primary=declaring.first().copied().unwrap_or(members[0]);
        let p=&addons[primary];
        let mut folders:Vec<String>=members.iter().map(|i|addons[*i].folder.clone()).collect();folders.sort_by_key(|s|s.to_ascii_lowercase());
        let mut titles:Vec<String>=Vec::new();for i in &members{let t=&addons[*i].title;if !t.trim().is_empty()&&!titles.iter().any(|x|x.eq_ignore_ascii_case(t)){titles.push(t.clone());}}
        let mut description=p.description.clone();if description.starts_with("（TOC 未提供简介）"){if let Some(d)=members.iter().map(|i|&addons[*i].description).find(|d|!d.starts_with("（TOC 未提供简介）")){description=d.clone();}}
        let version=if !p.version.is_empty(){p.version.clone()}else{members.iter().map(|i|&addons[*i].version).find(|v|!v.is_empty()).cloned().unwrap_or_default()};
        let author=if !p.author.is_empty(){p.author.clone()}else{members.iter().map(|i|&addons[*i].author).find(|v|!v.is_empty()).cloned().unwrap_or_default()};
        let (url,status,project_id):(String,String,Option<String>)=if let Some(id)=&resolved[primary]{(curseforge_id_url(id),if normalized_cf_project(p.curse_project_id.as_deref().unwrap_or("")).is_some(){format!("TOC X-Curse-Project-ID: {}",id)}else{format!("由必需依赖 {} 继承 CurseForge 项目 {}",inherited_from[primary].clone().unwrap_or_default(),id)},Some(id.clone()))}
        else if let Some(w)=direct_cf_website(primary){(w,"TOC X-Website 提供的 CurseForge 页面".into(),None)}
        else{(curseforge_search_url(&p.title),"TOC 未声明 CurseForge 项目 ID；提供该名称的 CurseForge 搜索链接".into(),None)};
        let newbiebox_url=format!("https://www.wclbox.com/games/1?kw={}&aN=plugin&version=4#resources",percent_encode_query(&p.title));
        let xiaoheihe_url="https://workshop.xiaoheihe.cn/home".to_string();
        let netease_dd_url="https://dd.163.com/wow/plugin?wow-plugin=%2Fdd-wow-tools%2Findex.html%23%2Faddons".to_string();
        out.push(PluginCatalogEntry{key,name:p.title.clone(),plugin_type:p.category.clone(),description,curseforge_url:url,curseforge_status:status,newbiebox_url,xiaoheihe_url,netease_dd_url,project_id,folders,title_variants:titles,version,author,total_bytes:members.iter().map(|i|addons[*i].dir_bytes).sum(),file_count:members.iter().map(|i|addons[*i].file_count).sum()});
    }
    out.sort_by(|a,b|a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()).then(a.key.cmp(&b.key)));
    out
}

fn collect_sv_artifacts(env: &Environment, addons: &[AddonBase]) -> Vec<SvArtifact> {
    let mut out = Vec::new();
    let mut add_file = |p: &Path, scope: &str, account: &str, character: &str| {
        let name = p.file_name().unwrap_or_default().to_string_lossy().to_string();
        let Some((stem, is_bak)) = parse_sv_name(&name) else { return; };
        let md = fs::metadata(p).ok();
        let bytes = md.as_ref().map(|m| m.len()).unwrap_or(0);
        let mt = md.as_ref().and_then(|m| m.modified().ok()).and_then(system_time_unix);
        let owners = claim_for(&stem, addons);
        let builtin = stem.to_ascii_lowercase().starts_with("blizzard");
        out.push(SvArtifact { plugin: format!("{stem}.lua"), plugin_key: stem.to_ascii_lowercase(), relative_path: slash_path(p.strip_prefix(&env.retail_root).unwrap_or(p)), file_name: name, kind: if is_bak { "自动备份 .lua.bak".into() } else { "活动 SavedVariables".into() }, scope: scope.into(), account: account.into(), character: character.into(), bytes, modified: mt, modified_text: fmt_unix(mt), installed: !owners.is_empty(), claimed_by: owners, builtin });
    };
    for acc in list_account_dirs(env) {
        let account = acc.file_name().unwrap_or_default().to_string_lossy().to_string();
        let sv = acc.join("SavedVariables");
        if let Ok(rd) = fs::read_dir(&sv) {
            for e in rd.flatten() {
                if e.file_type().map(|t| t.is_file()).unwrap_or(false) { add_file(&e.path(), "账号级", &account, ""); }
            }
        }
        if let Ok(rd) = fs::read_dir(&acc) {
            for realm in rd.flatten() {
                if !realm.file_type().map(|t| t.is_dir()).unwrap_or(false) || !is_account_dir(&realm.file_name().to_string_lossy()) { continue; }
                if let Ok(rd2) = fs::read_dir(realm.path()) {
                    for ch in rd2.flatten() {
                        if !ch.file_type().map(|t| t.is_dir()).unwrap_or(false) { continue; }
                        if let Ok(rd3) = fs::read_dir(ch.path().join("SavedVariables")) {
                            for f in rd3.flatten() {
                                if f.file_type().map(|t| t.is_file()).unwrap_or(false) { add_file(&f.path(), "逐角色", &account, &ch.file_name().to_string_lossy()); }
                            }
                        }
                    }
                }
            }
        }
    }
    // Global (not account-specific) SavedVariables.
    if let Ok(rd) = fs::read_dir(env.wtf_root.join("SavedVariables")) {
        for e in rd.flatten() {
            if e.file_type().map(|t| t.is_file()).unwrap_or(false) { add_file(&e.path(), "全局", "", ""); }
        }
    }
    out
}

pub fn scan_b(env: &Environment) -> ScanB {
    let artifacts = scan_saved_variables(env);
    let addons = discover_addons(env);
    scan_b_from(artifacts, &addons)
}

pub fn scan_saved_variables(env: &Environment) -> Vec<SvArtifact> {
    let addons = discover_addons(env);
    let artifacts = collect_sv_artifacts(env, &addons);
    artifacts
}

fn scan_b_from(artifacts: Vec<SvArtifact>, addons: &[AddonBase]) -> ScanB {
    let mut result = ScanB { residuals: Vec::new(), total_artifacts: artifacts.len(), claimed_artifacts: 0, builtin_artifacts: 0, notes: Vec::new() };
    let mut groups: BTreeMap<String, ResidualPlugin> = BTreeMap::new();
    for a in &artifacts {
        if a.installed { result.claimed_artifacts += 1; continue; }
        if a.builtin { result.builtin_artifacts += 1; continue; }
        let g = groups.entry(a.plugin_key.clone()).or_insert_with(|| ResidualPlugin { key: a.plugin_key.clone(), label: a.plugin.clone(), ..Default::default() });
        g.artifacts.push(a.clone());
        if a.kind.starts_with("活动") { g.active_count += 1; } else { g.backup_count += 1; }
        g.bytes += a.bytes;
        if a.modified > g.latest_modified { g.latest_modified = a.modified; }
    }
    result.residuals = groups.into_values().collect();
    for g in &mut result.residuals {
        g.latest_text = fmt_unix(g.latest_modified);
        g.note = "找不到同名或同前缀的已安装插件目录，也不是 Blizzard_* 内置变量；可能来自已删除/停用/改名插件。".into();
    }
    result.residuals.sort_by(|a, b| b.latest_modified.cmp(&a.latest_modified).then(a.label.cmp(&b.label)));
    result.notes.push(format!("依据 Interface/AddOns 下 {} 个已安装目录名做归属：SavedVariables 文件名与加载的插件/TOC 名相同；<主插件>_<模块>.lua 归入同前缀主插件。TOC 的 SavedVariables 声明是 Lua 全局变量名，不直接当文件名。", addons.len()));
    result.notes.push("未认领≠绝对已删除：少数插件的文件命名不符合惯例、来自停用插件或人工复制；由你核对后再勾选。".into());
    result
}

pub fn scan_c(env: &Environment, threshold_days: u64) -> ScanC {
    let bases = discover_addons(env);
    let all = collect_sv_artifacts(env, &bases);
    let now = now_unix();
    let mut out = ScanC { addons: Vec::new(), threshold_days, total_installed: bases.len(), notes: Vec::new() };
    for b in bases {
        let arts: Vec<SvArtifact> = all.iter().filter(|a| a.claimed_by.iter().any(|o| o.eq_ignore_ascii_case(&b.folder))).cloned().collect();
        let art_latest = arts.iter().filter_map(|a| a.modified).max();
        let (latest, source) = if let Some(t) = art_latest { (Some(t), "SavedVariables 最近写入".to_string()) } else { (b.dir_modified, "未找到已声明 SavedVariables；退回为插件目录时间".to_string()) };
        let days = latest.map(|t| now.saturating_sub(t) / 86400).unwrap_or(0);
        let config_bytes = arts.iter().map(|a| a.bytes).sum();
        let plugin_type=if !b.category.is_empty(){b.category.clone()}else if !b.group.is_empty(){b.group.clone()}else if b.load_on_demand{"按需加载 / 子模块".into()}else if !b.required_deps.is_empty(){"依赖库 / 从属模块".into()}else if !b.saved.is_empty()||!b.saved_char.is_empty(){"功能插件（TOC未分类）".into()}else{"未分类插件".into()};
        let own_id=b.curse_project_id.trim().to_string();let website=b.website.trim().to_string();
        let url=if !own_id.is_empty(){curseforge_id_url(&own_id)}else if website.to_ascii_lowercase().contains("curseforge.com/wow/addons/"){website.clone()}else{curseforge_search_url(&b.title)};
        let description=if b.description.trim().is_empty(){"（TOC 未提供简介）".to_string()}else{b.description.trim().to_string()};
        out.addons.push(InstalledAddon { relative_dir: format!("Interface/AddOns/{}", b.folder), folder: b.folder, title: b.title, version: b.version, author: b.author, saved_vars: b.saved, saved_vars_per_char: b.saved_char, file_count: b.dir_files, dir_bytes: b.dir_bytes, dir_modified: b.dir_modified, artifacts: arts, config_bytes, latest_activity: latest, latest_text: fmt_unix(latest), latest_source: source, days_idle: days, candidate: days >= threshold_days, checked: false, description, category: plugin_type, group: b.group, load_on_demand: b.load_on_demand, required_deps: b.required_deps, curse_project_id: (!own_id.is_empty()).then_some(own_id), website, curseforge_url: url });
    }
    out.addons.sort_by(|a, b| b.days_idle.cmp(&a.days_idle).then(a.folder.cmp(&b.folder)));
    out.notes.push(format!("“长时间未使用”的可观测代理：该插件 TOC 声明的 SavedVariables 最近写入距今 ≥ {threshold_days} 天。若完全没有 SavedVariables，则退回插件目录时间，可信度较低。"));
    out.notes.push("此判定不能知道游戏内是否实际启用/游玩；请把它作为候选，不自动全选。".into());
    out
}

pub fn scan_d(env: &Environment) -> ScanD {
    let mut out = ScanD::default();
    out.notes.push("账号级 SavedVariables 指 WTF/Account/<子账号>/SavedVariables，不包含各角色自己的 SavedVariables，也不包含 WTF/SavedVariables 全局目录。".into());
    for acc in list_account_dirs(env) {
        let account = acc.file_name().unwrap_or_default().to_string_lossy().to_string();
        let path = acc.join("SavedVariables");
        let mut a = AccountSavedVariables { account: account.clone(), relative_path: slash_path(path.strip_prefix(&env.retail_root).unwrap_or(&path)), exists: path.exists(), resolved_path: path.clone(), ..Default::default() };
        if let Ok(sym) = fs::symlink_metadata(&path) {
            if sym.file_type().is_symlink() {
                a.link_kind = "符号链接/联接".into();
                a.link_target = fs::read_link(&path).ok().map(|p| p.canonicalize().unwrap_or(p));
                a.resolved_path = a.link_target.clone().unwrap_or_else(|| path.clone());
            } else {
                a.link_kind = "普通目录".into();
            }
            if let Ok(c) = fs::canonicalize(&path) { a.resolved_path = c; }
            if let Ok(rd) = fs::read_dir(&path) {
                let mut rows: Vec<(String, String, u64)> = Vec::new();
                for e in rd.flatten() {
                    let p = e.path();
                    if e.file_type().map(|t| t.is_file()).unwrap_or(false) {
                        let md = fs::metadata(&p).ok();
                        a.file_count += 1;
                        a.bytes += md.as_ref().map(|m| m.len()).unwrap_or(0);
                        let h = sha256_file(&p).unwrap_or_default();
                        rows.push((e.file_name().to_string_lossy().to_string(), h, md.as_ref().map(|m| m.len()).unwrap_or(0)));
                        // Directory reparse points (junction/symlink) are checked above. Per-file
                        // hard-link counts are left at zero; identical-content detection uses SHA-256.
                    }
                }
                rows.sort();
                let mut htext = String::new();
                for (n, h, sz) in rows { htext.push_str(&format!("{n}\0{sz}\0{h}\n")); }
                a.fingerprint = sha256_bytes(htext.as_bytes());
            }
        }
        out.accounts.push(a);
    }
    let fps: Vec<(String, String)> = out.accounts.iter().filter(|a| !a.fingerprint.is_empty()).map(|a| (a.account.clone(), a.fingerprint.clone())).collect();
    let link_info: Vec<(String, String, PathBuf)> = out.accounts.iter().map(|a| (a.account.clone(), a.link_kind.clone(), a.resolved_path.clone())).collect();
    for (idx, a) in out.accounts.iter_mut().enumerate() {
        let same: Vec<String> = fps.iter().filter(|(n, f)| n != &a.account && f == &a.fingerprint).map(|(n, _)| n.clone()).collect();
        let linked_to = link_info.iter().enumerate().filter(|(i, (n, _kind, path))| *i != idx && n != &a.account && *path == a.resolved_path).map(|(_, (n, _, _))| n.clone()).collect::<Vec<_>>();
        if a.link_kind != "普通目录" {
            a.sync_status = if linked_to.is_empty() { "链接（目标目录未对应其他子账号）".into() } else { format!("已链接同步：同一物理目录还对应 {}", linked_to.join("、")) };
        } else if link_info.iter().enumerate().any(|(i, (_n, kind, path))| i != idx && kind != "普通目录" && *path == a.resolved_path) {
            a.sync_status = format!("共享链接源：{} 已链接到此目录", linked_to.join("、"));
        } else if !same.is_empty() {
            a.sync_status = format!("未链接；内容与 {} 完全相同（同文副本）", same.join("、"));
        } else if a.fingerprint.is_empty() {
            a.sync_status = "空目录或不存在".into();
        } else {
            a.sync_status = "独立内容".into();
        }
    }
    out
}

pub fn backup_available(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}
