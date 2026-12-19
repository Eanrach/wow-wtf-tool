use std::fs::{self, File, FileTimes};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use wtf_keeper::backup::*;
use wtf_keeper::full_backup::*;
use wtf_keeper::model::*;
use wtf_keeper::operations::*;
use wtf_keeper::report::*;
use wtf_keeper::scanner::*;
use wtf_keeper::util::*;
use std::io::Read;

fn fixture(name: &str) -> Environment {
    let root = std::env::temp_dir().join(format!("wtfkeeper-test-{}-{name}", std::process::id()));
    if root.exists() { fs::remove_dir_all(&root).unwrap(); }
    let retail = root.join("game").join("_retail_");
    fs::create_dir_all(retail.join("WTF/Account")).unwrap();
    fs::create_dir_all(retail.join("Interface/AddOns")).unwrap();
    Environment::from_retail(retail, root.join("backups")).normalized()
}
fn put(path: &Path, text: &str) -> PathBuf {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text.as_bytes()).unwrap();
    path.to_path_buf()
}
fn age(path: &Path, days: u64) {
    let t = SystemTime::now() - Duration::from_secs(days * 86400);
    let f = fs::OpenOptions::new().write(true).open(path).unwrap();
    f.set_times(FileTimes::new().set_modified(t)).unwrap();
}

#[test]
fn a_character_cleanup_backup_restore_by_character() {
    let env = fixture("a");
    let acc = env.wtf_root.join("Account/111#1");
    let current = acc.join("拉文凯斯/阿乐");
    let deleted = acc.join("拉文凯斯/旧猎手");
    put(&current.join("SavedVariables/MyAddon.lua"), "MyAddonDB = { active = true }");
    put(&deleted.join("SavedVariables/MyAddon.lua"), "MyAddonDB = { deleted = true }");
    put(&deleted.join("SavedVariables/MyAddon.lua.bak"), "MyAddonDB = { deleted = 1 }");
    age(&deleted.join("SavedVariables/MyAddon.lua"), 90);
    age(&deleted.join("SavedVariables/MyAddon.lua.bak"), 90);
    fs::write(acc.join("character-list-order.txt"), "Version: 2\r\n0 707-11111111 1\r\n").unwrap();
    let now = now_unix();
    let si = format!(r#"SavedInstancesDB = {{
["Toons"] = {{
["阿乐 - 拉文凯斯"] = {{
["GUID"] = "Player-707-11111111",
["LastSeen"] = {now},
}},
["旧猎手 - 拉文凯斯"] = {{
["GUID"] = "Player-707-22222222",
["LastSeen"] = {},
}},
}},
}}"#, now - 200 * 86400);
    put(&acc.join("SavedVariables/SavedInstances.lua"), &si);
    let scan = scan_a(&env);
    assert_eq!(scan.chars.len(), 2);
    let alive = scan.chars.iter().find(|c| c.character == "阿乐").unwrap();
    assert!(!alive.candidate && alive.status.starts_with("现存"));
    let dead = scan.chars.iter().find(|c| c.character == "旧猎手").unwrap();
    assert!(dead.candidate, "{} {}", dead.status, dead.evidence);
    let chosen: std::collections::HashSet<String> = [format!("A:{}:{}:{}", dead.account, dead.realm, dead.character)].into_iter().collect();
    let r = cleanup_a(&env, &scan, &chosen).unwrap();
    assert!(r.ok); assert!(!deleted.exists()); assert!(current.exists());
    let backups = list_backups(&env.backup_root);
    assert_eq!(backups.len(), 1); assert_eq!(backups[0].operation, "A");
    let item = &backups[0].items[0];
    assert_eq!(item.character.as_deref(), Some("旧猎手"));
    assert!(item.roots[0].bytes > 20);
    let rr = restore_items(&env, &backups[0].id, &[item.id.clone()]).unwrap();
    assert!(rr.ok);
    assert_eq!(fs::read_to_string(deleted.join("SavedVariables/MyAddon.lua")).unwrap(), "MyAddonDB = { deleted = true }");
    assert!(deleted.join("SavedVariables/MyAddon.lua.bak").exists());
    assert!(list_backups(&env.backup_root).is_empty(), "fully restored single-item backup must be deleted after verification");
}

#[test]
fn b_deleted_addon_residual_by_plugin_and_restore() {
    let env = fixture("b");
    let addons = env.retail_root.join("Interface/AddOns");
    put(&addons.join("MyAddon/MyAddon.toc"), "## Interface: 120000\n## Title: MyAddon\n## SavedVariables: MyAddonDB\n");
    put(&addons.join("MyAddon/MyAddon.lua"), "-- installed");
    let acc = env.wtf_root.join("Account/111#1");
    let installed = put(&acc.join("SavedVariables/MyAddonDB.lua"), "MyAddonDB = {}");
    let obsolete_a = put(&acc.join("SavedVariables/OldAddon.lua"), "OldAddonDB = { x = 1 }");
    let obsolete_b = put(&acc.join("SavedVariables/OldAddon.lua.bak"), "OldAddonDB = { x = 0 }");
    let obsolete_c = put(&acc.join("拉文凯斯/阿乐/SavedVariables/OldAddon.lua"), "OldAddonDB = {}");
    put(&acc.join("SavedVariables/Blizzard_Thing.lua"), "BlizzardThingDB = {}");
    let scan = scan_b(&env);
    assert_eq!(scan.residuals.len(), 1, "{:?}", scan.residuals.iter().map(|x| &x.label).collect::<Vec<_>>());
    let g = &scan.residuals[0];
    assert_eq!(g.key, "oldaddon"); assert_eq!(g.artifacts.len(), 3); assert_eq!(g.active_count, 2); assert_eq!(g.backup_count, 1);
    let chosen: std::collections::HashSet<String> = ["B:oldaddon".to_string()].into_iter().collect();
    let r = cleanup_b(&env, &scan, &chosen).unwrap();
    assert!(r.ok);
    assert!(!obsolete_a.exists() && !obsolete_b.exists() && !obsolete_c.exists());
    assert!(installed.exists(), "installed addon artifact must not be removed");
    let man = list_backups(&env.backup_root).remove(0);
    assert_eq!(man.operation, "B"); assert_eq!(man.items.len(), 1); assert_eq!(man.items[0].plugin.as_deref(), Some("OldAddon.lua"));
    let rr = restore_items(&env, &man.id, &[man.items[0].id.clone()]).unwrap();
    assert!(rr.ok);
    assert_eq!(fs::read_to_string(&obsolete_a).unwrap(), "OldAddonDB = { x = 1 }");
    assert!(obsolete_b.exists() && obsolete_c.exists());
    assert!(list_backups(&env.backup_root).is_empty(), "fully restored B backup must be auto-deleted");
}

#[test]
fn c_unused_addon_cleanup_backup_restore_by_plugin() {
    let env = fixture("c");
    let addons = env.retail_root.join("Interface/AddOns");
    let old_dir = addons.join("OldIdle");
    put(&old_dir.join("OldIdle.toc"), "## Interface: 120000\n## Title: Old Idle\n## Version: 1.2\n## SavedVariables: OldIdleDB\n");
    put(&old_dir.join("OldIdle.lua"), "-- old addon code");
    let active_dir = addons.join("FreshAddon");
    put(&active_dir.join("FreshAddon.toc"), "## Interface: 120000\n## Title: Fresh\n## SavedVariables: FreshDB\n");
    put(&active_dir.join("FreshAddon.lua"), "-- fresh");
    let acc = env.wtf_root.join("Account/111#1");
    let old_sv = put(&acc.join("SavedVariables/OldIdleDB.lua"), "OldIdleDB = { old = true }");
    age(&old_sv, 240);
    let fresh_sv = put(&acc.join("SavedVariables/FreshDB.lua"), "FreshDB = { now = true }");
    age(&fresh_sv, 1);
    let scan = scan_c(&env, 180);
    assert_eq!(scan.total_installed, 2);
    let old = scan.addons.iter().find(|a| a.folder == "OldIdle").unwrap();
    let fresh = scan.addons.iter().find(|a| a.folder == "FreshAddon").unwrap();
    assert!(old.candidate && old.days_idle >= 239, "days={}", old.days_idle);
    assert!(!fresh.candidate && fresh.days_idle <= 1);
    assert!(old.artifacts.iter().any(|a| a.relative_path.ends_with("OldIdleDB.lua")));
    let chosen: std::collections::HashSet<String> = ["C:OldIdle".to_string()].into_iter().collect();
    let r = cleanup_c(&env, &scan, &chosen).unwrap();
    assert!(r.ok); assert!(!old_dir.exists()); assert!(!old_sv.exists()); assert!(active_dir.exists()); assert!(fresh_sv.exists());
    let man = list_backups(&env.backup_root).remove(0);
    assert_eq!(man.operation, "C"); assert_eq!(man.items[0].roots.len(), 2);
    let rr = restore_items(&env, &man.id, &[man.items[0].id.clone()]).unwrap();
    assert!(rr.ok);
    assert_eq!(fs::read_to_string(old_dir.join("OldIdle.lua")).unwrap(), "-- old addon code");
    assert_eq!(fs::read_to_string(&old_sv).unwrap(), "OldIdleDB = { old = true }");
    assert!(list_backups(&env.backup_root).is_empty(), "fully restored C backup must be auto-deleted");
}

#[test]
fn d_link_sync_writeback_and_restore_by_account() {
    let env = fixture("d");
    let a = env.wtf_root.join("Account/AAA#1/SavedVariables");
    let b = env.wtf_root.join("Account/BBB#1/SavedVariables");
    let abase = put(&a.join("Shared.lua"), "A original base");
    let aonly = put(&a.join("AOnly.lua"), "A only");
    let bbase = put(&b.join("Shared.lua"), "B newer base");
    let bonly = put(&b.join("BOnly.lua"), "B only");
    let bbak = put(&b.join("Shared.lua.bak"), "B old backup should not merge");
    age(&abase, 20); age(&aonly, 20); age(&bonly, 5); age(&bbak, 2); age(&bbase, 1);
    let scan = scan_d(&env);
    assert_eq!(scan.accounts.len(), 2);
    assert!(scan.accounts.iter().all(|x| x.link_kind == "普通目录" && x.sync_status == "独立内容"));
    let r = sync_accounts_d(&env, "AAA#1", &["BBB#1".into()], true, ConflictPolicy::NewerWins).unwrap();
    assert!(r.ok, "{:?}", r.details);
    assert_eq!(fs::read_to_string(&abase).unwrap(), "B newer base");
    assert!(a.join("BOnly.lua").exists(), "missing target file must be written back");
    assert!(a.join("AOnly.lua").exists());
    assert!(!a.join("Shared.lua.bak").exists(), "target .bak must not overwrite shared backup");
    let md = fs::symlink_metadata(&b).unwrap();
    assert!(md.file_type().is_symlink(), "target directory must be a junction/symlink");
    assert_eq!(fs::canonicalize(&a).unwrap(), fs::canonicalize(&b).unwrap());
    assert_eq!(fs::read_to_string(b.join("Shared.lua")).unwrap(), "B newer base");
    let scan2 = scan_d(&env);
    let ba = scan2.accounts.iter().find(|x| x.account == "BBB#1").unwrap();
    assert_ne!(ba.link_kind, "普通目录");
    assert!(ba.sync_status.contains("已链接同步"));
    let mans = list_backups(&env.backup_root);
    assert_eq!(mans.len(), 1); let man = &mans[0];
    assert_eq!(man.operation, "D"); assert_eq!(man.items.len(), 2);
    let sb = scan_d(&env);
    assert!(sb.accounts[0].sync_status.contains("共享链接源"), "{}", sb.accounts[0].sync_status);
    assert!(sb.accounts[1].sync_status.contains("已链接同步"), "{}", sb.accounts[1].sync_status);
    // Partial restore by account: B first. Junction removal must not remove A's shared contents.
    let rr = restore_items(&env, &man.id, &["account:BBB#1".into()]).unwrap();
    assert!(rr.ok, "{:?}", rr.details);
    assert!(fs::symlink_metadata(&b).unwrap().file_type().is_dir());
    assert!(!fs::symlink_metadata(&b).unwrap().file_type().is_symlink());
    assert_eq!(fs::read_to_string(b.join("Shared.lua")).unwrap(), "B newer base");
    assert!(b.join("Shared.lua.bak").exists());
    assert!(!b.join("AOnly.lua").exists());
    assert_eq!(fs::read_to_string(a.join("Shared.lua")).unwrap(), "B newer base", "restoring B must leave shared A intact");
    let mid = list_backups(&env.backup_root);
    let dmid = mid.iter().find(|m| m.operation == "D").expect("partial restore keeps un-restored D item backup");
    assert_eq!(dmid.items.len(), 1); assert_eq!(dmid.items[0].account.as_deref(), Some("AAA#1"));
    assert!(mid.iter().any(|m| m.operation == "R"), "restore should create safety snapshot");
    // Restore the remaining A item from the same (pruned) D backup; full restore succeeds and deletes it.
    let rr2 = restore_items(&env, &man.id, &["account:AAA#1".into()]).unwrap();
    assert!(rr2.ok, "{:?}", rr2.details);
    assert_eq!(fs::read_to_string(a.join("Shared.lua")).unwrap(), "A original base");
    assert!(!a.join("BOnly.lua").exists());
    let after = list_backups(&env.backup_root);
    assert!(after.iter().all(|m| m.operation == "R"), "successfully used D backup must be removed; only R safety snapshots remain: {:?}", after.iter().map(|m| (&m.id, &m.operation)).collect::<Vec<_>>());
    assert_eq!(after.len(), 2);
}

#[test]
fn reports_are_only_markdown_csv_pdf_and_pdf_is_valid() {
    let env = fixture("reports");
    let acc = env.wtf_root.join("Account/111#1");
    put(&acc.join("拉文凯斯/阿乐/SavedVariables/测试插件.lua"), "TestDB = {}");
    fs::write(acc.join("character-list-order.txt"), "Version: 2\r\n0 707-11111111 1\r\n").unwrap();
    let a = scan_a(&env); let b = scan_b(&env); let c = scan_c(&env, 180); let d = scan_d(&env);
    let out = env.backup_root.parent().unwrap().join("reports"); fs::create_dir_all(&out).unwrap();
    let md = out.join("a.md"); write_report(md.to_str().unwrap(), &doc_a(&a)).unwrap();
    let text = fs::read_to_string(&md).unwrap(); assert!(text.contains("阿乐")); assert!(text.starts_with("# A"));
    let csv = out.join("b.csv"); let (h, r) = csv_rows_b(&b); write_csv(csv.to_str().unwrap(), &h, &r).unwrap();
    assert!(fs::read_to_string(&csv).unwrap().starts_with("插件文件名"));
    let pdf = out.join("a.pdf"); write_report(pdf.to_str().unwrap(), &doc_a(&a)).unwrap();
    let bytes = fs::read(&pdf).unwrap(); assert!(bytes.starts_with(b"%PDF-")); assert!(bytes.len() > 5000); assert!(String::from_utf8_lossy(&bytes[bytes.len()-100..]).contains("%%EOF"));
    assert!(write_report(out.join("not_allowed.xlsx").to_str().unwrap(), &doc_d(&d)).is_err());
    assert!(!out.join("not_allowed.xlsx").exists());
    let _ = (doc_b(&b), doc_c(&c), doc_d(&d));
}

#[test]
fn startup_retention_keeps_newest_five_per_type_and_isolation_is_enforced() {
    let env = fixture("retention");
    let mut ids_a = Vec::new();
    for i in 1..=7 {
        let rel = format!("WTF/Legacy/a{i}.txt");
        put(&env.retail_root.join(&rel), &format!("A source {i}"));
        ids_a.push(create_backup(&env, "A", "retention A", vec![make_item(&format!("a{i}"), "test", &format!("a{i}"), None, None, None, None, &[rel])]).unwrap().id);
    }
    let mut ids_b = Vec::new();
    for i in 1..=6 {
        let rel = format!("WTF/Legacy/b{i}.txt");
        put(&env.retail_root.join(&rel), &format!("B source {i}"));
        ids_b.push(create_backup(&env, "B", "retention B", vec![make_item(&format!("b{i}"), "test", &format!("b{i}"), None, None, None, None, &[rel])]).unwrap().id);
    }
    let mut ids_c=Vec::new();
    let mut relc="WTF/Legacy/c1.txt".to_string();
    for i in 1..=5 {
        relc=format!("WTF/Legacy/c{i}.txt");
        put(&env.retail_root.join(&relc), &format!("C source {i}"));
        ids_c.push(create_backup(&env, "C", "retention C", vec![make_item(&format!("c{i}"), "test", &format!("c{i}"), None, None, None, None, &[relc.clone()])]).unwrap().id);
    }
    assert_eq!(list_backups(&env.backup_root).len(), 18);
    let rep = enforce_startup_retention(&env).unwrap();
    assert!(rep.errors.is_empty(), "{:?}", rep.errors);
    assert_eq!(rep.removed.len(), 3, "A had 7 -> remove oldest2 keep newest5; B had 6 -> remove oldest1 keep newest5; C had5 -> keep all");
    assert!(rep.removed.contains(&ids_a[0]) && rep.removed.contains(&ids_a[1]) && rep.removed.contains(&ids_b[0]));
    for id in ids_a.iter().skip(2) { assert!(env.backup_root.join(id).exists(), "newest5 A kept: {id}"); }
    for id in ids_b.iter().skip(1) { assert!(env.backup_root.join(id).exists(), "newest5 B kept: {id}"); }
    for id in &ids_c { assert!(env.backup_root.join(id).exists()); }
    assert!(!env.backup_root.join(&ids_a[0]).exists() && !env.backup_root.join(&ids_a[1]).exists() && !env.backup_root.join(&ids_b[0]).exists());
    let left = list_backups(&env.backup_root);
    assert_eq!(left.iter().filter(|m| m.operation == "A").count(), 5);
    assert_eq!(left.iter().filter(|m| m.operation == "B").count(), 5);
    assert_eq!(left.iter().filter(|m| m.operation == "C").count(), 5);
    // Running again with exactly five per type must change nothing.
    let rep2 = enforce_startup_retention(&env).unwrap(); assert!(rep2.removed.is_empty());
    // Full ZIP type F: six archives -> oldest removed, newest five kept.
    let full_dir=env.backup_root.join("FullBackups"); fs::create_dir_all(&full_dir).unwrap();
    let mut fnames=Vec::new();
    for i in 1..=6 { let n=format!("WTF_Full_20260101-00000{i}.zip"); fs::write(full_dir.join(&n),b"dummy full archive").unwrap(); fnames.push(n); }
    let rep3=enforce_startup_retention(&env).unwrap(); assert!(rep3.errors.is_empty(), "{:?}",rep3.errors);
    assert_eq!(rep3.removed,vec![format!("F:{}",fnames[0])]);
    assert!(!full_dir.join(&fnames[0]).exists()); for n in fnames.iter().skip(1){assert!(full_dir.join(n).exists());}

    // Backup root inside game directory is rejected and never created.
    let mut bad = env.clone(); bad.backup_root = env.retail_root.join("WTF/BackupsForbidden");
    let src = make_item("x", "test", "x", None, None, None, None, &[relc.clone()]);
    assert!(create_backup(&bad, "A", "must fail", vec![src.clone()]).is_err());
    assert!(!bad.backup_root.exists());
    // Backup root inside portable tool directory is rejected and never created.
    let exe_dir = std::env::current_exe().unwrap().parent().unwrap().to_path_buf();
    let forbidden_tool_backup = exe_dir.join(format!("wtfkeeper_forbidden_{}", std::process::id()));
    let mut bad2 = env.clone(); bad2.backup_root = forbidden_tool_backup.clone();
    assert!(create_backup(&bad2, "A", "must fail", vec![src]).is_err());
    assert!(!forbidden_tool_backup.exists());
    // Default dedicated backup path is absolute and outside the tool executable directory.
    let def = default_backup_root(); assert!(def.is_absolute()); assert!(!def.starts_with(&exe_dir));
}

#[test]
fn s_role_config_sync_is_semantic_not_link_or_raw_copy_and_restores_by_role() {
    let env=fixture("rolesync");
    let acc1=env.wtf_root.join("Account/AAA#1"); let acc2=env.wtf_root.join("Account/BBB#1");
    let source=acc1.join("拉文凯斯/源角色/SavedVariables");
    let target1=acc1.join("拉文凯斯/目标一/SavedVariables");
    let target2=acc2.join("白银之手/目标二/SavedVariables");
    let src_shared="Shared = {\n[\"profile\"] = \"SourceProfile\",\n[\"full\"] = \"源角色 - 拉文凯斯\",\n[\"compact\"] = \"源角色-拉文凯斯\",\n[\"alias\"] = \"源角色\",\n[\"guid\"] = \"Player-707-AAAAAAAA\",\n[\"note\"] = \"源角色的设置\",\n}\n";
    let src_only="SourceOnly = { owner = \"源角色\", value = 42 }\n";
    put(&source.join("Shared.lua"),src_shared); put(&source.join("SourceOnly.lua"),src_only); put(&source.join("Shared.lua.bak"),"SOURCE OLD BAK SHOULD NOT BE COPIED");
    put(&target1.join("Shared.lua"),"Shared = 'OLD TARGET1'"); put(&target1.join("Target1Only.lua"),"Target1Old = true"); put(&target1.join("Shared.lua.bak"),"TARGET1 OWN OLD BAK");
    put(&target2.join("Shared.lua"),"Shared = 'OLD TARGET2'"); put(&target2.join("Target2Only.lua"),"Target2Old = true"); put(&target2.join("Shared.lua.bak"),"TARGET2 OWN OLD BAK");
    // Non-SavedVariables files/directories inside the character directory must be backed up with S too.
    let t1char=acc1.join("拉文凯斯/目标一");let t2char=acc2.join("白银之手/目标二");let srcchar=acc1.join("拉文凯斯/源角色");
    put(&t1char.join("config-cache.wtf"),"TARGET1 CONFIG CACHE");put(&t1char.join("nested/ui-layout.txt"),"TARGET1 NESTED NON-SV");
    put(&t2char.join("AddOns.txt"),"TARGET2 ADDONS CACHE");put(&srcchar.join("AddOns.txt"),"SOURCE ADDONS SHOULD NOT BE COPIED");
    // Account-level selected plugin profiles (standard AceDB profileKeys).
    let acc1_bart="Bartender4DB = {\n[\"profileKeys\"] = {\n[\"源角色 - 拉文凯斯\"] = \"SourceUI\",\n[\"目标一 - 拉文凯斯\"] = \"OldTarget1UI\",\n},\n}\n";
    let acc2_bart="Bartender4DB = {\n[\"profileKeys\"] = {\n[\"目标二 - 白银之手\"] = \"OldTarget2UI\",\n},\n}\n";
    let arc_src="ArcUIDB = {\n[\"profileKeys\"] = {\n[\"源角色 - 拉文凯斯\"] = \"SourceArc\",\n},\n}\n";
    let arc_t2="ArcUIDB = {\n[\"profileKeys\"] = {\n[\"目标二 - 白银之手\"] = \"OldArc\",\n},\n}\n";
    put(&acc1.join("SavedVariables/Bartender4.lua"),acc1_bart); put(&acc2.join("SavedVariables/Bartender4.lua"),acc2_bart);
    put(&acc1.join("SavedVariables/ArcUI.lua"),arc_src); put(&acc2.join("SavedVariables/ArcUI.lua"),arc_t2);
    let now=now_unix();
    let si=format!("SavedInstancesDB = {{\n[\"Toons\"] = {{\n[\"源角色 - 拉文凯斯\"] = {{\n[\"GUID\"] = \"Player-707-AAAAAAAA\",\n[\"LastSeen\"] = {now},\n}},\n[\"目标一 - 拉文凯斯\"] = {{\n[\"GUID\"] = \"Player-707-BBBBBBBB\",\n[\"LastSeen\"] = {now},\n}},\n[\"目标二 - 白银之手\"] = {{\n[\"GUID\"] = \"Player-963-CCCCCCCC\",\n[\"LastSeen\"] = {now},\n}},\n}},\n}}\n");
    put(&acc1.join("SavedVariables/SavedInstances.lua"),&si);
    put(&acc2.join("SavedVariables/SavedInstances.lua"),&si);
    let scan=scan_a(&env);
    let key=|account:&str,realm:&str,ch:&str|format!("char:{account}:{realm}:{ch}");
    let sk=key("AAA#1","拉文凯斯","源角色"); let tk1=key("AAA#1","拉文凯斯","目标一"); let tk2=key("BBB#1","白银之手","目标二");
    let mut progress_updates=Vec::new();
    let r=sync_characters_s_with_progress(&env,&scan,&sk,&[tk2.clone(),tk1.clone(),tk1.clone()],|pg|progress_updates.push(pg)).unwrap();
    assert!(r.ok,"{:#?}",r.details); let detail=r.details.join("\n"); assert!(detail.contains("语义同步")&&detail.contains("profileKeys"),"{detail}");
    assert!(progress_updates.iter().any(|x|x.stage.contains("创建 S 完整备份")&&x.total==0),"must expose indeterminate backup stage while long copy is running");
    assert!(progress_updates.iter().any(|x|x.stage.contains("逐插件语义同步")&&x.total>=4&&x.current>0),"must expose determinate per-plugin progress");
    assert!(progress_updates.iter().any(|x|x.stage.contains("独立回读校验")&&x.total>=8),"must expose verification progress");
    let exp1=src_shared.replace("源角色 - 拉文凯斯","目标一 - 拉文凯斯").replace("源角色-拉文凯斯","目标一-拉文凯斯").replace("Player-707-AAAAAAAA","Player-707-BBBBBBBB").replace("源角色","目标一");
    let exp2=src_shared.replace("源角色 - 拉文凯斯","目标二 - 白银之手").replace("源角色-拉文凯斯","目标二-白银之手").replace("Player-707-AAAAAAAA","Player-963-CCCCCCCC").replace("源角色","目标二");
    assert_eq!(fs::read_to_string(target1.join("Shared.lua")).unwrap(),exp1);
    assert_eq!(fs::read_to_string(target2.join("Shared.lua")).unwrap(),exp2);
    assert_eq!(fs::read_to_string(target1.join("SourceOnly.lua")).unwrap(),src_only.replace("源角色","目标一"));
    assert_eq!(fs::read_to_string(target2.join("SourceOnly.lua")).unwrap(),src_only.replace("源角色","目标二"));
    assert_eq!(fs::read_to_string(&source.join("Shared.lua")).unwrap(),src_shared,"source unchanged");
    assert_eq!(fs::read_to_string(target1.join("Shared.lua.bak")).unwrap(),"TARGET1 OWN OLD BAK","target backup untouched; source .bak not copied");
    assert_eq!(fs::read_to_string(target2.join("Target2Only.lua")).unwrap(),"Target2Old = true","target-only addon config preserved");
    assert_eq!(fs::read_to_string(target1.join("Target1Only.lua")).unwrap(),"Target1Old = true");
    assert_eq!(fs::read_to_string(t1char.join("config-cache.wtf")).unwrap(),"TARGET1 CONFIG CACHE","sync itself does not rewrite runtime cache outside SavedVariables");
    assert!(t1char.join("nested/ui-layout.txt").exists());assert!(!t1char.join("AddOns.txt").exists(),"source runtime cache is not copied to target");
    // Not a link and not a raw byte mirror: names/realms/GUIDs differ by target while settings equal.
    assert!(!fs::symlink_metadata(&target1).unwrap().file_type().is_symlink());
    assert_ne!(fs::read(&target1.join("Shared.lua")).unwrap(),fs::read(&source.join("Shared.lua")).unwrap());
    assert!(fs::read_to_string(target1.join("Shared.lua")).unwrap().contains("SourceProfile"));
    // profile selection changed to the source's selected profile for each target, or inserted when absent.
    assert!(fs::read_to_string(acc1.join("SavedVariables/Bartender4.lua")).unwrap().contains("[\"目标一 - 拉文凯斯\"] = \"SourceUI\""));
    assert!(fs::read_to_string(acc1.join("SavedVariables/Bartender4.lua")).unwrap().contains("[\"源角色 - 拉文凯斯\"] = \"SourceUI\""));
    assert!(fs::read_to_string(acc2.join("SavedVariables/Bartender4.lua")).unwrap().contains("[\"目标二 - 白银之手\"] = \"SourceUI\""));
    assert!(fs::read_to_string(acc2.join("SavedVariables/ArcUI.lua")).unwrap().contains("[\"目标二 - 白银之手\"] = \"SourceArc\""));
    // S backup includes target per-character dirs and each modified account-level mapping file.
    let mans=list_backups(&env.backup_root); assert_eq!(mans.len(),1); let man=&mans[0];
    assert_eq!(man.operation,"S"); assert_eq!(man.items.iter().filter(|i|i.character.is_some()).count(),2,"duplicate target deduplicated");
    assert_eq!(man.items.iter().filter(|i|i.plugin.is_some()).count(),4,"AAA Bartender/ArcUI + BBB Bartender/ArcUI account-level mapping files");
    let it1=man.items.iter().find(|i|i.character.as_deref()==Some("目标一")).unwrap();
    assert_eq!(it1.roots.len(),1);assert!(it1.roots[0].relative_path.ends_with("拉文凯斯/目标一"),"S role backup root must be whole character dir: {}",it1.roots[0].relative_path);
    let backed_payload=payload_root(&env.backup_root,&man.id).join(&it1.roots[0].relative_path);
    assert_eq!(fs::read_to_string(backed_payload.join("config-cache.wtf")).unwrap(),"TARGET1 CONFIG CACHE");
    assert_eq!(fs::read_to_string(backed_payload.join("nested/ui-layout.txt")).unwrap(),"TARGET1 NESTED NON-SV");
    assert!(backed_payload.join("SavedVariables/Shared.lua").exists());
    assert!(man.writeback_log.iter().any(|l|l.outcome.contains("角色语义同步")&&l.outcome.contains("创建/覆盖活动.lua")),"S event detail log must record per-plugin writes incl. newly created target files");
    assert!(man.writeback_log.iter().any(|l|l.outcome.contains("profileKeys")&&l.outcome.contains("源配置方案")),"S event detail log must record selected-profile mapping changes");
    // Restore only target1 per-char directory first.
    let role1=man.items.iter().find(|i|i.character.as_deref()==Some("目标一")).unwrap().id.clone();
    let rr=restore_items(&env,&man.id,&[role1]).unwrap(); assert!(rr.ok,"{:?}",rr.details);
    assert_eq!(fs::read_to_string(target1.join("Shared.lua")).unwrap(),"Shared = 'OLD TARGET1'"); assert!(target1.join("Target1Only.lua").exists()); assert!(!target1.join("SourceOnly.lua").exists()); assert_eq!(fs::read_to_string(target1.join("Shared.lua.bak")).unwrap(),"TARGET1 OWN OLD BAK");
    assert_eq!(fs::read_to_string(t1char.join("config-cache.wtf")).unwrap(),"TARGET1 CONFIG CACHE");assert_eq!(fs::read_to_string(t1char.join("nested/ui-layout.txt")).unwrap(),"TARGET1 NESTED NON-SV");
    let mid=list_backups(&env.backup_root); let sm=mid.iter().find(|m|m.operation=="S").unwrap(); assert_eq!(sm.items.len(),5);
    // Restore all remaining S items -> mapping files and target2 originals restored, then S backup auto-deleted.
    let ids:Vec<String>=sm.items.iter().map(|i|i.id.clone()).collect(); let rr2=restore_items(&env,&sm.id,&ids).unwrap(); assert!(rr2.ok,"{:?}",rr2.details);
    assert_eq!(fs::read_to_string(acc1.join("SavedVariables/Bartender4.lua")).unwrap(),acc1_bart);
    assert_eq!(fs::read_to_string(acc2.join("SavedVariables/Bartender4.lua")).unwrap(),acc2_bart);
    assert_eq!(fs::read_to_string(acc2.join("SavedVariables/ArcUI.lua")).unwrap(),arc_t2);
    assert_eq!(fs::read_to_string(acc1.join("SavedVariables/ArcUI.lua")).unwrap(),arc_src);
    assert_eq!(fs::read_to_string(target2.join("Shared.lua")).unwrap(),"Shared = 'OLD TARGET2'"); assert!(target2.join("Target2Only.lua").exists()); assert!(!target2.join("SourceOnly.lua").exists());
    assert_eq!(fs::read_to_string(t2char.join("AddOns.txt")).unwrap(),"TARGET2 ADDONS CACHE");
    assert!(list_backups(&env.backup_root).iter().all(|m|m.operation=="R"));
}

#[test]
fn s_account_profile_sync_handles_junction_aliases_as_one_physical_file() {
    let env=fixture("rolesync_alias");
    let acc_a=env.wtf_root.join("Account/AAA#1");let acc_b=env.wtf_root.join("Account/BBB#1");
    let source_sv=acc_a.join("拉文凯斯/源角色/SavedVariables");let target_sv=acc_b.join("白银之手/目标角色/SavedVariables");
    put(&source_sv.join("Shared.lua"),"Shared = { name = \"源角色\", value = 1 }\n");
    put(&target_sv.join("Shared.lua"),"Shared = { name = \"目标角色\", value = 0 }\n");
    let original="Bartender4DB = {\n[\"profileKeys\"] = {\n[\"源角色 - 拉文凯斯\"] = \"SourceUI\",\n[\"目标角色 - 白银之手\"] = \"TargetOldUI\",\n},\n}\n";
    put(&acc_a.join("SavedVariables/Bartender4.lua"),original);
    // Account BBB#7-style junction: its account-level SavedVariables is physically the AAA file.
    put(&acc_b.join("SavedVariables/Bartender4.lua"),original);
    let d=sync_accounts_d(&env,"AAA#1",&["BBB#1".into()],false,ConflictPolicy::NewerWins).unwrap();assert!(d.ok,"{:?}",d.details);
    let scan=scan_a(&env);let key=|account:&str,realm:&str,ch:&str|format!("char:{account}:{realm}:{ch}");
    let r=sync_characters_s(&env,&scan,&key("AAA#1","拉文凯斯","源角色"),&[key("BBB#1","白银之手","目标角色")]).unwrap();
    assert!(r.ok,"junctions sharing one physical account-level file must not trigger false concurrency: {:?}",r.details);
    let shared=fs::read_to_string(acc_a.join("SavedVariables/Bartender4.lua")).unwrap();
    assert!(shared.contains("[\"目标角色 - 白银之手\"] = \"SourceUI\""),"{shared}");
    assert!(fs::read_to_string(acc_b.join("SavedVariables/Bartender4.lua")).unwrap().contains("[\"目标角色 - 白银之手\"] = \"SourceUI\""));
    let man=list_backups(&env.backup_root).into_iter().find(|m|m.operation=="S").unwrap();
    assert_eq!(man.items.iter().filter(|i|i.plugin.is_some()).count(),1,"the junction alias must be backed up/edited once as one physical account-level file");
    let ids:Vec<String>=man.items.iter().map(|i|i.id.clone()).collect();let rr=restore_items(&env,&man.id,&ids).unwrap();assert!(rr.ok,"{:?}",rr.details);
    assert_eq!(fs::read_to_string(acc_a.join("SavedVariables/Bartender4.lua")).unwrap(),original);
}

#[test]
fn installed_plugin_catalog_groups_curseforge_project_modules_and_offers_platform_links() {
    let env=fixture("plugincatalog");let root=env.retail_root.join("Interface/AddOns");
    put(&root.join("AlphaCore/AlphaCore.toc"),"## Interface: 120000\n## Title: Alpha Core\n## Notes-zhCN: 核心设置与中文简介\n## Category-zhCN: 界面增强\n## Version: 2.3.4\n## Author: Tester\n## X-Curse-Project-ID: 123456\n");
    put(&root.join("AlphaCore/AlphaCore.lua"),"-- core");
    put(&root.join("AlphaCoreExtra/AlphaCoreExtra.toc"),"## Interface: 120000\n## Title: Alpha Core Extra\n## Notes: Extra module\n## RequiredDeps: AlphaCore\n## X-Curse-Project-ID: 123456\n");
    put(&root.join("AlphaCore_Options/AlphaCore_Options.toc"),"## Interface: 120000\n## Title: Alpha Core Options\n## Notes: Options module\n## RequiredDeps: AlphaCore\n");
    put(&root.join("Lonely/Lonely.toc"),"## Interface: 120000\n## Title: Lonely Addon\n## Notes: Not declared on CurseForge by TOC\n## LoadOnDemand: 1\n");
    let scan=scan_c(&env,180);let catalog=plugin_catalog(&scan);
    assert_eq!(catalog.len(),2,"same CF id + dependency-inherited module must collapse to one project; unidentified stays separate");
    let alpha=catalog.iter().find(|e|e.project_id.as_deref()==Some("123456")).unwrap();
    assert_eq!(alpha.folders,vec!["AlphaCore","AlphaCore_Options","AlphaCoreExtra"],"all local folders of the same CF project are grouped");
    assert_eq!(alpha.curseforge_url,"https://www.curseforge.com/projects/123456");
    assert_eq!(alpha.plugin_type,"界面增强","localized Category-zhCN is the plugin type");
    assert_eq!(alpha.description,"核心设置与中文简介","localized Notes-zhCN is the description");
    assert_eq!(alpha.version,"2.3.4");
    assert!(alpha.newbiebox_url.starts_with("https://www.wclbox.com/games/1?kw=Alpha%20Core&aN=plugin&version=4"),"Newbie Box official on-site search link: {}",alpha.newbiebox_url);
    assert_eq!(alpha.xiaoheihe_url,"https://workshop.xiaoheihe.cn/home");
    assert!(alpha.netease_dd_url.starts_with("https://dd.163.com/wow/plugin"),"NetEase DD official plugin library link");
    let lonely=catalog.iter().find(|e|e.project_id.is_none()).unwrap();
    assert!(lonely.curseforge_url.starts_with("https://www.curseforge.com/wow/addons?search=Lonely%20Addon"));
    assert_eq!(lonely.plugin_type,"按需加载 / 子模块");
    let doc=doc_plugins(&[alpha.clone()]);let md=markdown(&doc);
    for needle in ["Alpha Core","界面增强","核心设置与中文简介","https://www.curseforge.com/projects/123456","新手盒子链接","黑盒工坊链接","网易DD链接","AlphaCore_Options","按名称搜索"] {assert!(md.contains(needle),"selected plugin report missing {needle}");}
    assert!(!md.contains("Lonely Addon"),"report only includes selected plugin projects");
    let (headers,rows)=csv_rows_plugins(&[alpha.clone()]);assert!(headers.iter().any(|h|h.contains("新手盒子链接"))&&headers.iter().any(|h|h.contains("网易DD链接")));assert_eq!(rows.len(),1);
}

#[test]
fn f_full_backup_creates_pdf_first_inside_real_zip_and_restore_verifies_then_deletes_archive() {
    let env=fixture("fullzip");
    let addons=env.retail_root.join("Interface/AddOns/SampleAddon");
    put(&addons.join("SampleAddon.toc"),"## Interface: 120000\n## Title: Sample Addon\n## Version: 9.9\n## Author: Tester\n## SavedVariables: SampleAddonDB\n");
    put(&addons.join("SampleAddon.lua"),"-- sample addon body");
    put(&env.retail_root.join("Interface/SharedExtra.txt"),"interface interface");
    let acc=env.wtf_root.join("Account/111#1"); let ch=acc.join("拉文凯斯/测试角色/SavedVariables");
    put(&ch.join("SampleAddon.lua"),"SampleAddonDB = { a = 1 }"); put(&ch.join("SampleAddon.lua.bak"),"SampleAddonDB = { a = 0 }");
    put(&acc.join("SavedVariables/SampleAddon.lua"),"SampleAddonDB = { account = 1 }"); put(&acc.join("SavedVariables/OldDB.lua"),"OldDB = {}");
    put(&env.wtf_root.join("SavedVariables/Blizzard_Example.lua"),"BlizzardExample = {}");
    put(&env.retail_root.join("Fonts/MyFont.ttf"), "fake font payload");
    // Report document is built from actual included inventory.
    let inv=collect_inventory(&env);
    assert!(inv.addons.iter().any(|a|a.folder=="SampleAddon" && a.title=="Sample Addon"));
    assert!(inv.characters.iter().any(|c|c.character=="测试角色" && c.active_count==1 && c.backup_count==1));
    assert!(inv.sv_artifacts.iter().any(|a|a.plugin=="SampleAddon.lua") && inv.sv_artifacts.iter().any(|a|a.plugin=="OldDB.lua"));
    assert!(inv.fonts.iter().any(|(p,b)|p.ends_with("Fonts/MyFont.ttf") && *b==17));
    let pdfdoc=full_report_doc(&inv,"WTF_Full_test.zip","2026-12-19 21:00:00"); let md=markdown(&pdfdoc);
    for needle in ["SampleAddon","Sample Addon","测试角色","SampleAddon.lua","OldDB.lua","Fonts/MyFont.ttf","Interface","WTF","Fonts"]{assert!(md.contains(needle),"full inventory report missing {needle}");}
    let info=create_full_backup(&env).unwrap();
    assert!(info.file_name.starts_with("WTF_Full_")&&info.file_name.ends_with(".zip"));
    assert!(info.path.starts_with(fs::canonicalize(env.backup_root.join("FullBackups")).unwrap()));
    assert_eq!(info.bytes,fs::metadata(&info.path).unwrap().len()); assert!(info.bytes>10000);
    let mut zip=zip::ZipArchive::new(File::open(&info.path).unwrap()).unwrap(); let mut names=Vec::new();
    for i in 0..zip.len(){names.push(zip.by_index(i).unwrap().name().to_string());}
    for needle in ["Interface/AddOns/SampleAddon/SampleAddon.toc","WTF/Account/111#1/拉文凯斯/测试角色/SavedVariables/SampleAddon.lua","Fonts/MyFont.ttf",FULL_REPORT_NAME]{assert!(names.iter().any(|n|n==needle),"ZIP missing {needle}; names sample {:?}",names.iter().take(12).collect::<Vec<_>>());}
    let mut report=Vec::new(); zip.by_name(FULL_REPORT_NAME).unwrap().read_to_end(&mut report).unwrap(); assert!(report.starts_with(b"%PDF-")); assert!(report.len()>50000);
    drop(zip);
    assert_eq!(list_full_backups(&env).len(),1);
    // Mutate live dirs after backup.
    fs::write(addons.join("SampleAddon.lua"),b"changed addon").unwrap(); fs::write(env.retail_root.join("Fonts/MyFont.ttf"),b"changed font").unwrap(); fs::remove_file(ch.join("SampleAddon.lua.bak")).unwrap();
    let rr=restore_full_backup(&env,&info.file_name).unwrap(); assert!(rr.ok,"{:?}",rr.details);
    assert_eq!(fs::read_to_string(addons.join("SampleAddon.lua")).unwrap(),"-- sample addon body");
    assert_eq!(fs::read(env.retail_root.join("Fonts/MyFont.ttf")).unwrap(),b"fake font payload");
    assert!(ch.join("SampleAddon.lua.bak").exists()); assert!(!info.path.exists(),"used full archive must be deleted after verified restore");
    assert!(list_full_backups(&env).is_empty());
    let rest=list_backups(&env.backup_root); assert_eq!(rest.len(),1); assert_eq!(rest[0].operation,"R"); assert_eq!(rest[0].items.len(),3,"R safety snapshot contains Interface,WTF,Fonts");
    let rpayload=payload_root(&env.backup_root,&rest[0].id);
    assert_eq!(fs::read_to_string(rpayload.join("Interface/AddOns/SampleAddon/SampleAddon.lua")).unwrap(),"changed addon","safety snapshot holds pre-restore changed state");
}

#[test]
fn restore_report_contains_every_event_item_root_hash_and_writeback_log() {
    let env=fixture("reportdetails");
    let rel="WTF/Account/111#1/SavedVariables/Example.lua"; put(&env.retail_root.join(rel),"ExampleDB = { x = 1 }");
    let mut man=create_backup(&env,"D","unit-test event details",vec![make_item("item-detail","账号级SavedVariables原始目录","示例项目",Some("Example.lua"),Some("111#1"),None,None,&[rel.into()])]).unwrap();
    man.writeback_log.push(WritebackRecord{relative_file:"Account/111#1/SavedVariables/Example.lua".into(),outcome:"冲突：已写回目标原有版本".into(),source:"222#2".into()}); save_manifest(&env.backup_root,&man).unwrap();
    let backups=list_backups(&env.backup_root); let fulls=vec![FullBackupInfo{id:"sample".into(),file_name:"WTF_Full_sample.zip".into(),path:env.backup_root.join("FullBackups/WTF_Full_sample.zip"),created_text:"2026-12-19 21:30:00".into(),bytes:123456,archive_entries:77}];
    let doc=doc_restore(&backups,&fulls); let md=markdown(&doc);
    for needle in [&man.id,"unit-test event details","账号级SavedVariables原始目录","示例项目",rel,"冲突：已写回目标原有版本","222#2","WTF_Full_sample.zip"]{assert!(md.contains(needle),"restore report markdown missing {needle}");}
    assert!(md.contains("SHA-256")&&md.contains("文件数")&&md.contains("相对_retail_路径"));
    let (h,rows)=csv_rows_restore(&backups,&fulls); for col in ["事件类型","项目类别","项目标签","相对路径或归档路径","文件数","字节","SHA256或归档路径","D写回日志内容"]{assert!(h.iter().any(|x|x==col),"CSV header missing {col}");}
    assert!(rows.iter().any(|r|r.iter().any(|x|x.contains("冲突：已写回目标原有版本"))));
    assert!(rows.iter().any(|r|r.iter().any(|x|x=="WTF_Full_sample.zip")));
    let out=env.backup_root.parent().unwrap().join("restore-report"); fs::create_dir_all(&out).unwrap();
    write_report(out.join("restore.md").to_str().unwrap(),&doc).unwrap(); let (h,rows)=csv_rows_restore(&backups,&fulls); write_csv(out.join("restore.csv").to_str().unwrap(),&h,&rows).unwrap();
    write_report(out.join("restore.pdf").to_str().unwrap(),&doc).unwrap();
    assert!(fs::metadata(out.join("restore.pdf")).unwrap().len()>10000); assert!(fs::read_to_string(out.join("restore.csv")).unwrap().contains("D写回日志内容"));
}
