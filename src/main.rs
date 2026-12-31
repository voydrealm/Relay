#![windows_subsystem = "windows"]
mod engines;
mod resources;
mod runs;
mod work;
use rusqlite::Connection;
use serde_json::{json, Value as V};
use std::{sync::Mutex, time::Duration};
use tauri::{ipc::Channel, Manager, State};
type Result<T> = std::result::Result<T, String>;
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
type Db = Mutex<Connection>;
#[tauri::command]
fn history(db: State<Db>) -> Result<Vec<String>> {
    let db = db.lock().map_err(err)?;
    let mut q = db
        .prepare("SELECT data FROM chats ORDER BY rowid DESC")
        .map_err(err)?;
    let rows = q.query_map([], |r| r.get(0)).map_err(err)?;
    rows.collect::<rusqlite::Result<_>>().map_err(err)
}
#[tauri::command]
fn save(db: State<Db>, id: String, data: String) -> Result<()> {
    let db = db.lock().map_err(err)?;
    if data.is_empty() {
        db.execute("DELETE FROM chats WHERE id=?", [id])
    } else {
        db.execute("INSERT OR REPLACE INTO chats VALUES (?,?)", [id, data])
    }
    .map_err(err)?;
    Ok(())
}
fn request(base: &str, key: &str, path: &str, post: bool) -> Result<reqwest::RequestBuilder> {
    let c = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(6))
        .build()
        .map_err(err)?;
    let url = format!("{}/{}", base.trim_end_matches('/'), path);
    let r = if post { c.post(url) } else { c.get(url) };
    Ok(if key.is_empty() {
        r
    } else {
        r.bearer_auth(key)
    })
}
#[tauri::command]
async fn models(base: String, key: String, ollama: bool) -> Result<Vec<V>> {
    let data = request(
        &base,
        &key,
        if ollama { "api/tags" } else { "models" },
        false,
    )?
    .timeout(Duration::from_secs(10))
    .send()
    .await
    .map_err(err)?
    .error_for_status()
    .map_err(err)?
    .json::<V>()
    .await
    .map_err(err)?;
    Ok(data[if ollama { "models" } else { "data" }]
        .as_array()
        .ok_or("Invalid model list")?
        .iter()
        .filter_map(|v| {
            let id = v[if ollama { "name" } else { "id" }].as_str()?;
            if v["installed"] == false {
                return None;
            }
            Some(json!({"id":id,"caps":v["capabilities"],"device":v["device"]}))
        })
        .collect())
}
#[derive(Default)]
struct Stop(Mutex<std::collections::HashMap<String, tokio::sync::watch::Sender<()>>>);
impl Stop {
    fn listen(&self, id: String) -> Result<tokio::sync::watch::Receiver<()>> {
        let mut runs = self.0.lock().map_err(err)?;
        runs.retain(|_, tx| !tx.is_closed());
        if runs.contains_key(&id) {
            return Err("Request already running".into());
        }
        let (tx, rx) = tokio::sync::watch::channel(());
        runs.insert(id, tx);
        Ok(rx)
    }
    fn cancel(&self, id: &str) -> Result<()> {
        if let Some(tx) = self.0.lock().map_err(err)?.get(id) {
            tx.send_replace(());
        }
        Ok(())
    }
}
#[test]
fn stop_is_scoped() {
    let runs = Stop::default();
    let first = runs.listen("a".into()).unwrap();
    let second = runs.listen("b".into()).unwrap();
    runs.cancel("a").unwrap();
    assert!(first.has_changed().unwrap());
    assert!(!second.has_changed().unwrap());
    drop(first);
    assert!(runs.listen("a".into()).is_ok());
}
#[tauri::command]
fn stop(signal: State<Stop>, run_id: Option<String>) -> Result<()> {
    signal.cancel(&run_id.unwrap_or_default())
}
#[tauri::command]
async fn chat(
    base: String,
    key: String,
    ollama: bool,
    model: String,
    messages: V,
    reasoning: Option<bool>,
    workspace: Option<V>,
    events: Channel<V>,
    run_id: Option<String>,
    signal: State<'_, Stop>,
) -> Result<()> {
    let mut cancel = signal.listen(run_id.unwrap_or_default())?;
    let work = async {
        let mut body = json!({"model":model,"messages":messages,"stream":true});
        if let Some(enabled) = reasoning {
            if ollama {
                body["think"] = if model.starts_with("gpt-oss") {
                    json!(if enabled { "high" } else { "low" })
                } else {
                    json!(enabled)
                }
            } else {
                body["reasoning"] = json!({"enabled":enabled})
            }
        }
        if !ollama {
            body["stream_options"] = json!({"include_usage":true})
        }
        if let Some(ui) = workspace {
            return work::local(body, &base, &key, ollama, ui, &events).await;
        }
        let send = |b: &V| -> Result<_> {
            Ok(request(
                &base,
                &key,
                if ollama {
                    "api/chat"
                } else {
                    "chat/completions"
                },
                true,
            )?
            .json(b)
            .send())
        };
        let mut res = send(&body)?.await.map_err(err)?;
        if !ollama && matches!(res.status().as_u16(), 400 | 422) {
            body.as_object_mut().unwrap().remove("stream_options");
            res = send(&body)?.await.map_err(err)?
        }
        if !res.status().is_success() {
            return Err(format!(
                "{} {}",
                res.status(),
                res.text()
                    .await
                    .unwrap_or_default()
                    .chars()
                    .take(300)
                    .collect::<String>()
            ));
        }
        let mut buf = Vec::new();
        let mut finished = false;
        loop {
            let chunk = res.chunk().await.map_err(err)?;
            let eof = chunk.is_none();
            for &b in chunk.as_deref().unwrap_or(b"\n") {
                if b != b'\n' {
                    buf.push(b);
                    continue;
                }
                let line = String::from_utf8(std::mem::take(&mut buf)).map_err(err)?;
                let s = line.trim();
                if s.is_empty() || s.starts_with(':') || s.starts_with("event:") {
                    continue;
                }
                let s = s.strip_prefix("data:").unwrap_or(s).trim();
                if s == "[DONE]" {
                    return Ok(());
                }
                let v: V = serde_json::from_str(s).map_err(err)?;
                if !v["error"].is_null() {
                    return Err(v["error"].to_string());
                }
                finished |= !v["choices"][0]["finish_reason"].is_null();
                let msg = if ollama {
                    &v["message"]
                } else {
                    &v["choices"][0]["delta"]
                };
                events.send(json!({"text":msg["content"],"thinking":msg["thinking"].is_string()||msg["reasoning_content"].is_string(),"count":if ollama{&v["eval_count"]}else{&v["usage"]["completion_tokens"]},"ns":v["eval_duration"]})).map_err(err)?;
                if v["done"] == true {
                    return Ok(());
                }
            }
            if eof {
                return if finished {
                    Ok(())
                } else {
                    Err("Stream ended early".into())
                };
            }
        }
    };
    tokio::select! {_ = cancel.changed()=>Err("Stopped".into()),result=work=>result}
}
#[tauri::command]
fn supports_codex_permissions() -> bool { true }
#[tauri::command]
fn supports_readonly_ask() -> bool {
    true
}
fn main() {
    let mut context = tauri::generate_context!();
    if cfg!(debug_assertions)
        && std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("dist-work/index.html")
            .is_file()
    {
        context.set_assets(Box::new(work::Live));
    }
    tauri::Builder::default()
        .manage(runs::Runs::default())
        .setup(|app| {
            let dir = app.path().app_local_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let db = Connection::open(dir.join("relay.sqlite"))?;
            db.execute(
                "CREATE TABLE IF NOT EXISTS chats(id TEXT PRIMARY KEY,data TEXT NOT NULL)",
                [],
            )?;
            app.manage(Mutex::new(db));
            app.manage(Stop::default());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            history,
            save,
            models,
            chat,
            stop,
            work::workspace_info,
            work::ui_version,
            supports_codex_permissions,
            supports_readonly_ask,
            resources::resources,
            resources::codex_usage,
            runs::peers,
            runs::process_control,
            runs::service_control,
            work::codex
        ])
        .run(context)
        .expect("Relay failed");
}
