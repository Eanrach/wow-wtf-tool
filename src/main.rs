#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::fs;
use std::path::PathBuf;
use wtf_keeper::model::*;
use wtf_keeper::report::*;
use wtf_keeper::scanner::*;

fn cli_scan(args: &[String]) -> anyhow::Result<()> {
    if args.len() < 3 { anyhow::bail!("用法：WTFKeeper.exe --cli-scan <_retail_目录> <备份目录> <报告输出目录> [--days N]"); }
    let retail = PathBuf::from(&args[0]);
    let backup = PathBuf::from(&args[1]);
    let out = PathBuf::from(&args[2]);
    let days = args.windows(2).find(|w| w[0] == "--days").and_then(|w| w[1].parse().ok()).unwrap_or(180u64);
    let env = Environment::from_retail(retail, backup).normalized();
    fs::create_dir_all(&out)?;
    let a = scan_a(&env); let b = scan_b(&env); let c = scan_c(&env, days); let d = scan_d(&env);
    let docs = [("A_角色配置审计", doc_a(&a)), ("B_已删除插件SV残留", doc_b(&b)), ("C_长期未用插件", doc_c(&c)), ("D_账号级SavedVariables", doc_d(&d))];
    for (name, doc) in &docs { write_report(&out.join(format!("{name}.md")).to_string_lossy().as_ref(), doc)?; }
    write_csv(&out.join("A_角色配置明细.csv").to_string_lossy(), &csv_rows_a(&a).0, &csv_rows_a(&a).1)?;
    write_csv(&out.join("B_已删除插件SV明细.csv").to_string_lossy(), &csv_rows_b(&b).0, &csv_rows_b(&b).1)?;
    write_csv(&out.join("C_长期未用插件候选.csv").to_string_lossy(), &csv_rows_c(&c).0, &csv_rows_c(&c).1)?;
    write_csv(&out.join("D_账号级SavedVariables.csv").to_string_lossy(), &csv_rows_d(&d).0, &csv_rows_d(&d).1)?;
    write_report(&out.join("WTFKeeper_扫描报告.pdf").to_string_lossy().as_ref(), &doc_a(&a))?;
    println!("A chars={} candidates={}", a.chars.len(), a.chars.iter().filter(|x| x.candidate).count());
    println!("B residual_groups={} total_artifacts={}", b.residuals.len(), b.total_artifacts);
    println!("C installed={} unused_candidates={} threshold_days={}", c.total_installed, c.addons.iter().filter(|x| x.candidate).count(), days);
    println!("D accounts={} linked={}", d.accounts.len(), d.accounts.iter().filter(|x| x.link_kind != "普通目录").count());
    println!("Reports written: {}", out.display());
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(|s| s == "--cli-scan").unwrap_or(false) {
        match cli_scan(&args[1..]) { Ok(_) => {}, Err(e) => { eprintln!("{e:#}"); std::process::exit(1); } }
        return;
    }
    if args.iter().any(|s| s == "--version" || s == "-V") { println!("WTF Keeper {}", APP_VERSION); return; }
    if let Err(e) = wtf_keeper::gui::run() { eprintln!("WTF Keeper 启动失败：{e}"); }
}
