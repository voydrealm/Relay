# Relay
Launch Relay.exe on Windows x64 with WebView2. The app connects to Ollama at http://127.0.0.1:11434 by default. In Connections enter a server name, select Ollama and supply its root URL, or select OpenAI compatible and supply its API base including /v1. Click Save & connect, then select the model in the top bar. Click a server row to edit. Keys are session only. Addresses are stored in WebView local storage. Chats are plain SQLite under %LOCALAPPDATA%\local.relay.workspace\relay.sqlite. Switching models sends the existing text conversation to the selected server on the next turn.

Live rates approximate tokens by counting streamed content or thinking chunks. Final Ollama rates use eval_count and eval_duration including thinking. Compatible APIs use completion_tokens when provided and client timing. No automatic context truncation.

## Build
Run npm.cmd ci then build.cmd in this directory. Uses Node, Rust stable GNU x64 under %USERPROFILE%\.cargo and WinLibs MinGW under mingw64. Keep target\debug\WebView2Loader.dll beside the executable. Use build.cmd for Relay-Dev.exe. Only run build.cmd main to promote a tested version to Relay.exe after exiting the main app. This is an unsigned development build. The GNU linker warns about merging multiple manifests. Startup was tested on this PC.

## Device and model controls
GPU selects local Ollama with automatic offload. NPU selects local FastFlowLM at port 52625 or the Turbo server at 52739 via the model menu. Switching changes the destination for future requests. Previously loaded models follow their runtime's idle timeout. GPU and NPU choose the same model when available, otherwise Qwen 3.5 4B or the first available choice. Remote models remain in the model dropdown.
Reasoning follows the model capability list. GPT-OSS uses low/high effort. Vision accepts one pasted or selected PNG, JPEG or WebP per turn up to 12 MB. Images are resized to a maximum edge of 1536 pixels and saved as JPEG with the chat. All prior text and images are sent to the selected server each turn.

## Work and Codex
Work sends AGENTS.md and a structured UI snapshot with each request. The model can call inspect_relay and read_source on a fixed list of project files. Work requests return complete replies after tool execution. No desktop capture is enabled. Remote Work asks before sharing source. Chat sends prior conversation messages and images, including any previously discussed code.

Work > Continue Relay in Codex prepares a fork of the original Codex thread on first send. New Codex starts a separate session. These use the signed-in Codex CLI with workspace-write access. Only new messages appear in Relay history. The original thread ID in relay-thread.txt is local to this installation. Do not distribute it.

For frontend updates run npm.cmd run ui, then Work > Reload UI. This reloads trusted assets from dist, restoring the selected chat and draft. Only run trusted code in this project. API keys must be reentered on reload. Rust updates require a new build and process.

## Relay Work preview
Launch Relay-Dev.exe for live UI development with npm.cmd run ui. The next main release embeds its UI. Work checks the generated asset names every five seconds and offers Apply update. Rust changes still need a new executable. Avoid editing the same conversation in two windows.

Use the sidebar folder button to enter an absolute project path. History is grouped by workspace in the same database. Existing conversations belong to Relay. Codex works in the selected folder. Local Work can read AGENTS.md, README.md, Cargo.toml and the named Relay source paths in src/work.rs. Activity shows command stages and changed file paths without raw shell output. Capture uses the system share picker where supported. Check the image preview before sending. Screenshots are stored with messages and shared with the selected provider.

## Instance management
Launch Relay-Dev.exe for the Instances sidebar. Profiles are saved by project in local storage. Never put secrets in arguments. Local scripts use Python or Node on PATH and run with Windows user permissions. Clone creates a separate profile. Stop kills only the direct child. Stop scripts before exiting, since a new session cannot recover their handles. Harnesses report process exit codes only.
For remote hosts configure a trusted Windows OpenSSH alias and noninteractive key access outside Relay. Use an existing named Docker container or systemd user unit. Refresh status contacts all registered hosts for this project. Sandbox profiles control existing Docker containers only. Relay does not create or verify isolation.
