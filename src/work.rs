use super::*;
use std::{borrow::Cow, path::PathBuf, process::Stdio};
use tauri::utils::assets::{AssetKey, AssetsIter, CspHash};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

pub(crate) fn project(path: &str) -> Result<PathBuf> {
    let dir = if path.is_empty() {
        root()
    } else {
        PathBuf::from(path)
    };
    if !dir.is_absolute() || !dir.is_dir() {
        return Err("Enter an existing absolute folder path".into());
    }
    dir.canonicalize().map_err(err)
}
#[tauri::command]
pub fn workspace_info(path: String) -> Result<String> {
    let dir = project(&path)?;
    Ok(if dir == project("")? {
        String::new()
    } else {
        dir.to_string_lossy()
            .trim_start_matches(r"\\?\")
            .to_string()
    })
}
#[tauri::command]
pub fn ui_version() -> Result<String> {
    if !cfg!(debug_assertions) {
        return Ok("embedded".into());
    }
    let dist = root().join("dist-work");
    let html = std::fs::read_to_string(dist.join("index.html")).map_err(err)?;
    let assets: Vec<_> = html
        .split('"')
        .filter_map(|x| x.strip_prefix("/assets/"))
        .collect();
    if assets.is_empty()
        || assets
            .iter()
            .any(|x| !dist.join("assets").join(x).is_file())
    {
        return Err("Build incomplete".into());
    }
    Ok(assets.join(":"))
}
pub struct Live;
impl tauri::Assets<tauri::Wry> for Live {
    fn get(&self, key: &AssetKey) -> Option<Cow<'_, [u8]>> {
        let path = key.as_ref().trim_start_matches('/');
        if path != "index.html"
            && !(path.starts_with("assets/")
                && (path.ends_with(".js") || path.ends_with(".css"))
                && path[7..]
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "_-.".contains(c)))
        {
            return None;
        }
        std::fs::read(root().join("dist-work").join(path))
            .ok()
            .map(Cow::Owned)
    }
    fn iter(&self) -> Box<AssetsIter<'_>> {
        Box::new(std::iter::empty())
    }
    fn csp_hashes(&self, _: &AssetKey) -> Box<dyn Iterator<Item = CspHash<'_>> + '_> {
        Box::new(std::iter::empty())
    }
}
const FILES: [&str; 8] = [
    "AGENTS.md",
    "README.md",
    "src/App.svelte",
    "src/main.ts",
    "src/style.css",
    "src/main.rs",
    "src/work.rs",
    "Cargo.toml",
];
fn read(dir: &PathBuf, path: &str, offset: usize) -> String {
    if !FILES.contains(&path) {
        return "File outside Relay source list".into();
    }
    let Ok(file) = dir.join(path).canonicalize() else {
        return "File unavailable".into();
    };
    if !file.starts_with(dir) {
        return "Outside workspace".into();
    }
    match std::fs::read_to_string(file) {
        Ok(t) => t.chars().skip(offset).take(4500).collect(),
        Err(e) => err(e),
    }
}
pub async fn local(
    mut body: V,
    base: &str,
    key: &str,
    ollama: bool,
    ui: V,
    events: &Channel<V>,
) -> Result<()> {
    let dir = project(ui["project"].as_str().unwrap_or(""))?;
    body["stream"] = json!(false);
    body.as_object_mut().unwrap().remove("stream_options");
    body["messages"].as_array_mut().unwrap().insert(0,json!({"role":"system","content":format!("{}\nCurrent Relay state: {}\nUse inspect_relay to verify UI questions. Use read_source to inspect code. Tools are read only.",read(&dir,"AGENTS.md",0),ui)}));
    body["tools"] = json!([
    {"type":"function","function":{"name":"inspect_relay","description":"Read live Relay window state, model, controls, and available project files.","parameters":{"type":"object","properties":{}}}},
    {"type":"function","function":{"name":"read_source","description":"Read up to 4500 characters of Relay project source.","parameters":{"type":"object","properties":{"path":{"type":"string","enum":FILES},"offset":{"type":"integer"}},"required":["path"]}}}
    ]);
    for round in 0..5 {
        if round == 4 {
            body.as_object_mut().unwrap().remove("tools");
        }
        let r = request(
            base,
            key,
            if ollama {
                "api/chat"
            } else {
                "chat/completions"
            },
            true,
        )?
        .json(&body)
        .send()
        .await
        .map_err(err)?;
        let data = r.json::<V>().await.map_err(err)?;
        if !data["error"].is_null() {
            return Err(data["error"].to_string());
        }
        let msg = if ollama {
            &data["message"]
        } else {
            &data["choices"][0]["message"]
        };
        let calls = msg["tool_calls"].as_array().filter(|a| !a.is_empty());
        let Some(calls) = calls else {
            events.send(json!({"text":msg["content"],"count":if ollama{&data["eval_count"]}else{&data["usage"]["completion_tokens"]},"ns":data["eval_duration"]})).map_err(err)?;
            return Ok(());
        };
        let history = body["messages"].as_array_mut().unwrap();
        history.push(msg.clone());
        if calls.len() > 5 {
            return Err("Too many tool requests".into());
        }
        for c in calls {
            let f = &c["function"];
            let name = f["name"].as_str().unwrap_or("");
            let args = match f["arguments"].as_str() {
                Some(t) => serde_json::from_str(t).map_err(err)?,
                None => f["arguments"].clone(),
            };
            let path = args["path"].as_str().unwrap_or("");
            let result = match name {
                "inspect_relay" => json!({"ui":ui,"files":FILES}).to_string(),
                "read_source" => read(&dir, path, args["offset"].as_u64().unwrap_or(0) as usize),
                _ => return Err("Unavailable tool".into()),
            };
            events
                .send(json!({"tool":format!("{} {}",name,path)}))
                .map_err(err)?;
            history.push(if ollama {
                json!({"role":"tool","tool_name":name,"content":result})
            } else {
                json!({"role":"tool","tool_call_id":c["id"],"content":result})
            });
        }
    }
    Err("Tool limit reached".into())
}
fn sandbox_mode(asking: bool, permission: Option<&str>) -> Result<&'static str> {
    if asking {
        return Ok("read-only");
    }
    match permission {
        None | Some("workspace") => Ok("workspace-write"),
        Some("read") => Ok("read-only"),
        Some("full") => Ok("danger-full-access"),
        _ => Err("Unknown Codex permission".into()),
    }
}

#[test]
fn codex_permissions() {
    assert_eq!(sandbox_mode(false, None).unwrap(), "workspace-write");
    assert_eq!(sandbox_mode(false, Some("full")).unwrap(), "danger-full-access");
    assert_eq!(sandbox_mode(false, Some("read")).unwrap(), "read-only");
    assert_eq!(sandbox_mode(true, Some("full")).unwrap(), "read-only");
    assert!(sandbox_mode(false, Some("invalid")).is_err());
}

#[tauri::command]
pub async fn codex(
    permission: Option<String>,
    ask: Option<bool>,
    folder: String,
    picture: Option<String>,
    prompt: String,
    thread: Option<String>,
    fork: bool,
    events: Channel<V>,
    run_id: Option<String>,
    signal: State<'_, Stop>,
) -> Result<()> {
    let mut cancel = signal.listen(run_id.unwrap_or_default())?;
    let exe=PathBuf::from(std::env::var_os("APPDATA").ok_or("Missing AppData")?).join("npm/node_modules/@openai/codex/node_modules/@openai/codex-win32-x64/vendor/x86_64-pc-windows-msvc/bin/codex.exe");
    let dir = project(&folder)?;
    let asking = ask.unwrap_or(false);
    let mut cmd = tokio::process::Command::new(exe);
    cmd.creation_flags(0x08000000)
        .current_dir(&dir)
        .env_remove("CODEX_THREAD_ID")
        .args([
            "exec",
            "--sandbox",
            sandbox_mode(asking, permission.as_deref())?,
            "--cd",
        ])
        .arg(&dir);
    if asking {
        cmd.args(["--ephemeral", "--json", "--skip-git-repo-check"]);
    } else if let Some(id) = thread {
        if id.len() != 36
            || !id.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
            || id.starts_with('-')
        {
            return Err("Invalid thread ID".into());
        }
        cmd.args(["resume", "--json", "--skip-git-repo-check", &id]);
    } else if fork {
        cmd.args([
            "fork",
            "--json",
            "--skip-git-repo-check",
            include_str!("../relay-thread.txt").trim(),
        ]);
    } else {
        cmd.args(["--json", "--skip-git-repo-check"]);
    }
    let _attachment = if let Some(data) = picture {
        use base64::Engine;
        let raw = data
            .strip_prefix("data:image/jpeg;base64,")
            .ok_or("Expected JPEG")?;
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(raw)
            .map_err(err)?;
        struct Attachment(PathBuf);
        impl Drop for Attachment {
            fn drop(&mut self) {
                let _ = std::fs::remove_file(&self.0);
            }
        }
        let path = std::env::temp_dir().join(format!(
            "relay-{}-{}.jpg",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_err(err)?
                .as_nanos()
        ));
        let mut out = std::fs::File::create_new(&path).map_err(err)?;
        let file = Attachment(path);
        let result = std::io::Write::write_all(&mut out, &bytes);
        drop(out);
        result.map_err(err)?;
        cmd.arg("--image").arg(&file.0);
        Some(file)
    } else {
        None
    };
    let mut child = cmd
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(err)?;
    child
        .stdin
        .take()
        .unwrap()
        .write_all(prompt.as_bytes())
        .await
        .map_err(err)?;
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let mut failure = String::new();
    loop {
        let line = tokio::select! {_ = cancel.changed()=>return Err("Stopped".into()),r=lines.next_line()=>r.map_err(err)?};
        let Some(line) = line else { break };
        let Ok(v) = serde_json::from_str::<V>(&line) else {
            continue;
        };
        let item = &v["item"];
        let event = match v["type"].as_str().unwrap_or("") {
            "thread.started" if !asking => json!({"thread":v["thread_id"]}),
            "item.completed" if item["type"] == "agent_message" => {
                json!({"text":format!("{}\n\n",item["text"].as_str().unwrap_or(""))})
            }
            "item.started" | "item.completed"
                if item["type"] == "command_execution" || item["type"] == "file_change" =>
            {
                let phase = if v["type"] == "item.started" {
                    "Running"
                } else if item["status"] == "failed"
                    || item["exit_code"].as_i64().is_some_and(|n| n != 0)
                {
                    "Failed"
                } else {
                    "Done"
                };
                let label = if item["type"] == "file_change" {
                    item["changes"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|c| c["path"].as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                } else {
                    let command = item["command"].as_str().unwrap_or("");
                    if command.contains("run ui") {
                        "UI build".into()
                    } else if command.contains("build.cmd") || command.contains("cargo build") {
                        "Rust build".into()
                    } else {
                        let names = [
                            "Get-Content",
                            "Get-ChildItem",
                            "Select-String",
                            "cargo test",
                            "cargo fmt",
                            "cargo check",
                            "npm.cmd",
                            "npx.cmd",
                            "node",
                            "python",
                            "git status",
                            "git diff",
                            "apply_patch",
                            "rg ",
                        ];
                        let verbs = names
                            .iter()
                            .filter(|n| command.contains(**n))
                            .copied()
                            .collect::<Vec<_>>();
                        if verbs.is_empty() {
                            "Shell command".into()
                        } else {
                            verbs.join(" ? ")
                        }
                    }
                };
                json!({"tool":format!("{} · {}",phase,label)})
            }
            "turn.failed" => {
                failure = v["error"]["message"]
                    .as_str()
                    .unwrap_or("Codex failed")
                    .to_string();
                continue;
            }
            "error" => {
                failure = v["message"].as_str().unwrap_or("Codex error").to_string();
                continue;
            }
            _ => continue,
        };
        events.send(event).map_err(err)?;
    }
    if !child.wait().await.map_err(err)?.success() {
        return Err(if failure.is_empty() {
            "Codex failed. Check CLI login and sandbox settings.".into()
        } else {
            failure
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn workspace_boundaries() {
        let home = project("").unwrap();
        assert_eq!(workspace_info(root().display().to_string()).unwrap(), "");
        assert!(project("../").is_err());
        assert!(read(&home, "../AGENTS.md", 0).contains("outside"));
        assert!(read(&home, "AGENTS.md", 0).contains("Relay"));
        let sub = workspace_info(root().join("src").display().to_string()).unwrap();
        assert_ne!(project(&sub).unwrap(), home);
        assert_eq!(
            read(&project(&sub).unwrap(), "AGENTS.md", 0),
            "File unavailable"
        );
    }
    #[test]
    fn built_assets_present() {
        let v = ui_version().unwrap();
        assert!(v.contains(".js") && v.contains(".css"));
    }
}
