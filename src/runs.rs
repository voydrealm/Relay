use super::*;
use std::{
    collections::HashMap,
    os::windows::process::CommandExt,
    process::{Child, Command, Stdio},
};
#[derive(Default)]
pub struct Runs(Mutex<HashMap<String, Child>>);
fn valid(s: &str) -> bool {
    !s.is_empty()
        && s.len() < 128
        && s.as_bytes()[0].is_ascii_alphanumeric()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}
fn script(
    folder: &str,
    target: &str,
) -> Result<(std::path::PathBuf, std::path::PathBuf, &'static str)> {
    let dir = work::project(folder)?;
    let path = std::path::Path::new(target);
    if path.is_absolute() {
        return Err("Use a project-relative script path".into());
    }
    let file = dir.join(path).canonicalize().map_err(err)?;
    if !file.starts_with(&dir) || !file.is_file() {
        return Err("Select a script inside this project".into());
    }
    let exe = match file.extension().and_then(|s| s.to_str()) {
        Some("py") => "python.exe",
        Some("js" | "mjs" | "cjs") => "node.exe",
        _ => return Err("Choose .py, .js, .cjs or .mjs".into()),
    };
    Ok((dir, file, exe))
}
#[tauri::command]
pub fn process_control(
    runs: State<Runs>,
    id: String,
    folder: String,
    target: String,
    args: Vec<String>,
    action: String,
) -> Result<String> {
    let mut map = runs.0.lock().map_err(err)?;
    if let Some(child) = map.get_mut(&id) {
        if let Some(exit) = child.try_wait().map_err(err)? {
            if action != "start" {
                return Ok(format!("Exited · {}", exit.code().unwrap_or(-1)));
            }
        } else {
            if action == "stop" {
                child.kill().map_err(err)?;
                child.wait().map_err(err)?;
                map.remove(&id);
                return Ok("Stopped".into());
            }
            return Ok(format!("Running · PID {}", child.id()));
        }
    }
    if action != "start" {
        return Ok("Idle".into());
    }
    let (dir, file, exe) = script(&folder, &target)?;
    let child = Command::new(exe)
        .arg(file)
        .args(args)
        .current_dir(dir)
        .creation_flags(0x08000000)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(err)?;
    let status = format!("Running · PID {}", child.id());
    map.insert(id, child);
    Ok(status)
}
#[tauri::command]
pub async fn service_control(
    host: String,
    target: String,
    engine: String,
    action: String,
) -> Result<String> {
    if !valid(&host) || !valid(&target) {
        return Err("Use an SSH alias and a simple service or container name".into());
    }
    let op = match (engine.as_str(), action.as_str()) {
        ("Docker", "status") => "docker inspect --format={{.State.Status}}",
        ("Docker", "start") => "docker start",
        ("Docker", "stop") => "docker stop",
        ("systemd", "status") => "systemctl --user is-active",
        ("systemd", "start") => "systemctl --user start",
        ("systemd", "stop") => "systemctl --user stop",
        _ => return Err("Unsupported operation".into()),
    };
    let output = tokio::process::Command::new(r"C:\Windows\System32\OpenSSH\ssh.exe")
        .creation_flags(0x08000000)
        .args([
            "-T",
            "-oBatchMode=yes",
            "-oStrictHostKeyChecking=yes",
            "-oConnectTimeout=6",
            "-oClearAllForwardings=yes",
            &host,
            &format!("{} {}", op, target),
        ])
        .stdin(Stdio::null())
        .kill_on_drop(true)
        .output()
        .await
        .map_err(err)?;
    let state = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    if !output.status.success()
        && !(engine == "systemd"
            && action == "status"
            && matches!(state.as_str(), "inactive" | "failed"))
    {
        return Err(
            "SSH or service command failed. Verify the trusted host, permissions and target."
                .into(),
        );
    }
    if action != "status" {
        return Ok("Requested · refresh status".into());
    }
    Ok(state.chars().take(60).collect())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn remote_names() {
        assert!(valid("bot-1.service"));
        for s in ["", "-X", "a b", "a;id", "$(id)", "x/y"] {
            assert!(!valid(s))
        }
    }
    #[test]
    fn scripts() {
        assert!(script("", "src/main.rs").is_err());
        assert!(script("", "vite.config.mjs").is_ok());
        assert!(script("", "../Relay.exe").is_err())
    }
}
fn peer_list(data: &V) -> Vec<V> {
    data["Peer"]
        .as_object()
        .into_iter()
        .flat_map(|peers| peers.values())
        .filter_map(|p| {
            let ip = p["TailscaleIPs"]
                .as_array()?
                .iter()
                .filter_map(V::as_str)
                .find(|s| s.parse::<std::net::Ipv4Addr>().is_ok())?;
            Some(json!({"name":p["HostName"],"ip":ip,"online":p["Online"],"os":p["OS"]}))
        })
        .collect()
}
#[tauri::command]
pub async fn peers() -> Result<Vec<V>> {
    let out = tokio::process::Command::new(r"C:\Program Files\Tailscale\tailscale.exe")
        .args(["status", "--json"])
        .creation_flags(0x08000000)
        .output()
        .await
        .map_err(err)?;
    if !out.status.success() {
        return Err(
            "Cannot read Tailscale status. Check the Windows client or enter the host manually."
                .into(),
        );
    }
    Ok(peer_list(
        &serde_json::from_slice(&out.stdout).map_err(err)?,
    ))
}
#[test]
fn only_peer_metadata() {
    let rows = peer_list(
        &json!({"Peer":{"id":{"HostName":"box","Online":true,"TailscaleIPs":["::1","100.64.0.1"],"other":"omit"}}}),
    );
    assert_eq!(
        rows,
        vec![json!({"name":"box","ip":"100.64.0.1","os":null,"online":true})]
    );
}
