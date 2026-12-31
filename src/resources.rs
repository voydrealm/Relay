use super::*;
#[repr(C)]
#[derive(Default)]
struct Memory {
    length: u32,
    load: u32,
    total: u64,
    free: u64,
    other: [u64; 5],
}
#[link(name = "kernel32")]
extern "system" {
    fn GetSystemTimes(idle: *mut u64, kernel: *mut u64, user: *mut u64) -> i32;
    fn GlobalMemoryStatusEx(memory: *mut Memory) -> i32;

}
fn usage(previous: [u64; 3], now: [u64; 3]) -> Option<f64> {
    let total = now[1].checked_sub(previous[1])? + now[2].checked_sub(previous[2])?;
    let idle = now[0].checked_sub(previous[0])?;
    (total > 0).then(|| 100.0 * total.saturating_sub(idle) as f64 / total as f64)
}
#[tauri::command]
pub fn resources() -> Result<V> {
    static LAST: Mutex<Option<[u64; 3]>> = Mutex::new(None);
    let mut memory = Memory {
        length: std::mem::size_of::<Memory>() as u32,
        ..Default::default()
    };
    let (mut idle, mut kernel, mut user) = (0, 0, 0);
    // Windows fills the fixed-size buffers synchronously. Kernel time includes idle time.
    unsafe {
        if GetSystemTimes(&mut idle, &mut kernel, &mut user) == 0
            || GlobalMemoryStatusEx(&mut memory) == 0
        {
            return Err(err(std::io::Error::last_os_error()));
        }
    }
    let (gpu, npu) = crate::engines::sample();
    let now = [idle, kernel, user];
    let cpu = LAST
        .lock()
        .map_err(err)?
        .replace(now)
        .and_then(|old| usage(old, now));
    Ok(json!({"cpu":cpu,"ram":memory.total,"available":memory.free,"gpu":gpu,"npu":npu}))
}
#[test]
fn samples() {
    assert_eq!(usage([0, 0, 0], [25, 60, 40]), Some(75.0));
    assert_eq!(usage([0; 3], [0; 3]), None);
    let data = resources().unwrap();
    assert!(data["ram"].as_u64().unwrap() > 0);
}
fn snapshot(line: &[u8]) -> Option<V> {
    let v: V = serde_json::from_slice(line).ok()?;
    let p = &v["payload"];
    let limits = &p["rate_limits"];
    if p["type"] != "token_count" || limits["limit_id"] != "codex" {
        return None;
    }
    let windows: Vec<_> = ["primary", "secondary"]
        .iter()
        .filter_map(|&key| {
            let w = &limits[key];
            let used = w["used_percent"].as_f64()?;
            let minutes = w["window_minutes"].as_u64()?;
            let reset = w["resets_at"].as_u64()?;
            Some(json!({"used":used,"minutes":minutes,"reset":reset}))
        })
        .collect();
    if windows.is_empty() {
        return None;
    }
    Some(json!({"at":v["timestamp"].as_str()?,"windows":windows}))
}
fn recent(
    dir: &std::path::Path,
    depth: u8,
    files: &mut Vec<(std::time::SystemTime, std::path::PathBuf)>,
) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let path = entry.path();
        if depth > 0 && kind.is_dir() {
            recent(&path, depth - 1, files)
        } else if kind.is_file()
            && path.extension().is_some_and(|s| s == "jsonl")
            && entry.file_name().to_string_lossy().starts_with("rollout-")
        {
            if let Ok(time) = entry.metadata().and_then(|m| m.modified()) {
                files.push((time, path))
            }
        }
    }
}
#[tauri::command]
pub async fn codex_usage() -> Option<V> {
    tauri::async_runtime::spawn_blocking(|| {
        use std::io::{Read, Seek, SeekFrom};
        let home = std::env::var_os("CODEX_HOME")
            .map(std::path::PathBuf::from)
            .or_else(|| {
                std::env::var_os("USERPROFILE").map(|p| std::path::PathBuf::from(p).join(".codex"))
            })?;
        let mut files = Vec::new();
        recent(&home.join("sessions"), 3, &mut files);
        files.sort_unstable_by(|a, b| b.0.cmp(&a.0));
        files
            .into_iter()
            .take(5)
            .filter_map(|(_, path)| {
                let mut f = std::fs::File::open(path).ok()?;
                let start = f.metadata().ok()?.len().saturating_sub(524288);
                f.seek(SeekFrom::Start(start)).ok()?;
                let mut bytes = Vec::new();
                f.take(524288).read_to_end(&mut bytes).ok()?;
                bytes
                    .rsplit(|b| *b == 10)
                    .filter(|line| line.windows(13).any(|w| w == b"\"token_count\""))
                    .find_map(snapshot)
            })
            .max_by_key(|v| v["at"].as_str().unwrap_or("").to_owned())
    })
    .await
    .ok()
    .flatten()
}
#[test]
fn usage_fields() {
    let raw = json!({"timestamp":"2026-12-31T09:00:00Z","payload":{"type":"token_count","rate_limits":{"limit_id":"codex","primary":{"used_percent":84,"window_minutes":300,"resets_at":1798714991}}}});
    let result = snapshot(raw.to_string().as_bytes()).unwrap();
    assert_eq!(result["windows"][0]["used"], 84.0);
    assert!(snapshot(b"{}").is_none());
}
