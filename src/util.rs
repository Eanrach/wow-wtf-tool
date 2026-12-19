use anyhow::{anyhow, Context, Result};
use chrono::{DateTime, Local, TimeZone};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub fn now_unix() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
}

pub fn system_time_unix(t: SystemTime) -> Option<u64> {
    t.duration_since(UNIX_EPOCH).ok().map(|d| d.as_secs())
}

pub fn mtime(path: &Path) -> Option<u64> {
    fs::metadata(path).ok()?.modified().ok().and_then(system_time_unix)
}

pub fn fmt_unix(ts: Option<u64>) -> String {
    match ts {
        Some(t) => Local.timestamp_opt(t as i64, 0).single().map(|d| d.format("%Y-%m-%d %H:%M:%S").to_string()).unwrap_or_default(),
        None => "-".to_string(),
    }
}

pub fn now_text() -> String {
    Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

pub fn now_compact() -> String {
    Local::now().format("%Y%m%d-%H%M%S").to_string()
}

pub fn sha256_bytes(data: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(data);
    hex(&h.finalize())
}

pub fn sha256_file(path: &Path) -> Result<String> {
    let mut f = File::open(path).with_context(|| format!("打开文件失败：{}", path.display()))?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1024 * 1024];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 { break; }
        h.update(&buf[..n]);
    }
    Ok(hex(&h.finalize()))
}

fn hex(bytes: &[u8]) -> String {
    const H: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push(H[(b >> 4) as usize] as char);
        s.push(H[(b & 15) as usize] as char);
    }
    s
}

pub fn human_bytes(n: u64) -> String {
    if n >= 1024 * 1024 * 1024 { format!("{:.2} GiB", n as f64 / 1073741824.0) }
    else if n >= 1024 * 1024 { format!("{:.2} MiB", n as f64 / 1048576.0) }
    else if n >= 1024 { format!("{:.1} KiB", n as f64 / 1024.0) }
    else { format!("{n} B") }
}

pub fn safe_join_relative(base: &Path, slash_relative: &str) -> PathBuf {
    let mut p = base.to_path_buf();
    for c in slash_relative.split('/') {
        if c.is_empty() || c == "." || c == ".." { continue; }
        p.push(c);
    }
    p
}

pub fn slash_path(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

pub fn copy_file_atomicish(src: &Path, dst: &Path) -> Result<()> {
    if let Some(parent) = dst.parent() { fs::create_dir_all(parent)?; }
    fs::copy(src, dst).with_context(|| format!("复制失败：{} → {}", src.display(), dst.display()))?;
    Ok(())
}

pub fn sha256_tree(dir: &Path) -> Result<(u64, usize, String)> {
    let mut entries: Vec<(String, String)> = Vec::new();
    let mut bytes = 0u64;
    if !dir.is_dir() { return Err(anyhow!("不是目录：{}", dir.display())); }
    for e in walkdir::WalkDir::new(dir).follow_links(false).sort_by_file_name() {
        let e = e?;
        if e.file_type().is_file() {
            let rel = e.path().strip_prefix(dir)?.to_string_lossy().replace('\\', "/");
            let h = sha256_file(e.path())?;
            bytes += e.metadata()?.len();
            entries.push((rel, h));
        }
    }
    let mut h = Sha256::new();
    for (rel, digest) in entries {
        h.update(rel.as_bytes());
        h.update([0]);
        h.update(digest.as_bytes());
        h.update(b"\n");
    }
    Ok((bytes, walkdir::WalkDir::new(dir).follow_links(false).into_iter().filter_map(Result::ok).filter(|e| e.file_type().is_file()).count(), hex(&h.finalize())))
}

pub fn parse_wow_time(text: &str) -> Option<u64> {
    DateTime::parse_from_rfc3339(text).ok().map(|d| d.timestamp() as u64)
}

pub fn write_all_flush(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() { fs::create_dir_all(parent)?; }
    let mut f = File::create(path)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    Ok(())
}
