use axum::{
    extract::Query,
    response::sse::{Event, Sse},
    routing::get,
    Router,
};
use std::collections::HashMap;
use notify::{Event as NotifyEvent, RecursiveMode, Watcher};
use std::convert::Infallible;
use std::path::{Path, PathBuf};
use std::process::Command;
use tokio::sync::broadcast;
use tokio_stream::wrappers::BroadcastStream;
use tokio_stream::StreamExt;

const PORT: u16 = 7878;

fn prompts_dir() -> PathBuf {
    // tools/prompt-diff-server -> tools -> SlopoMode -> prompts
    let exe_relative = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("expected tools/prompt-diff-server under a project root")
        .join("prompts");
    exe_relative
}

fn project_root() -> PathBuf {
    prompts_dir()
        .parent()
        .expect("expected prompts dir to have a parent")
        .to_path_buf()
}

async fn image_handler(Query(params): Query<HashMap<String, String>>) -> axum::response::Response {
    fn err(status: u16, msg: &'static str) -> axum::response::Response {
        axum::response::Response::builder()
            .status(status)
            .body(axum::body::Body::from(msg))
            .unwrap()
    }

    let requested = match params.get("path") {
        Some(p) => p,
        None => return err(400, "missing path"),
    };

    let canonical = match std::fs::canonicalize(requested) {
        Ok(c) => c,
        Err(_) => return err(404, "not found"),
    };

    let canonical_root = match std::fs::canonicalize(project_root()) {
        Ok(c) => c,
        Err(_) => return err(500, "server misconfigured"),
    };
    if !canonical.starts_with(&canonical_root) {
        return err(403, "forbidden: outside project root");
    }

    let ext = canonical
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    let content_type = match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        _ => return err(415, "unsupported image type"),
    };

    match std::fs::read(&canonical) {
        Ok(bytes) => axum::response::Response::builder()
            .header("content-type", content_type)
            .body(axum::body::Body::from(bytes))
            .unwrap(),
        Err(_) => err(404, "read failed"),
    }
}

fn escape_json(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

fn git_diff(repo: &Path, file_name: &str) -> String {
    let output = Command::new("git")
        .arg("-C")
        .arg(repo)
        .arg("diff")
        .arg("--no-color")
        .arg("--")
        .arg(file_name)
        .output();
    match output {
        Ok(o) => String::from_utf8_lossy(&o.stdout).to_string(),
        Err(e) => format!("(git diff failed: {e})"),
    }
}

fn build_payload(repo: &Path, path: &Path) -> Option<String> {
    let file_name = path.file_name()?.to_str()?;
    if !file_name.ends_with(".txt") {
        return None;
    }
    let content = std::fs::read_to_string(path).unwrap_or_default();
    let diff = git_diff(repo, file_name);
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    Some(format!(
        "{{\"file\":\"{}\",\"content\":\"{}\",\"diff\":\"{}\",\"ts\":{}}}",
        escape_json(file_name),
        escape_json(&content),
        escape_json(&diff),
        ts
    ))
}

#[tokio::main]
async fn main() {
    let repo = prompts_dir();
    std::fs::create_dir_all(&repo).expect("could not create prompts dir");
    println!("watching {}", repo.display());

    let (tx, _rx) = broadcast::channel::<String>(64);
    let tx_watch = tx.clone();
    let repo_watch = repo.clone();

    // Bridge notify's std::sync channel into a background thread, forward onto the tokio broadcast.
    let (std_tx, std_rx) = std::sync::mpsc::channel::<notify::Result<NotifyEvent>>();
    let mut watcher = notify::recommended_watcher(move |res| {
        let _ = std_tx.send(res);
    })
    .expect("failed to build watcher");
    watcher
        .watch(&repo_watch, RecursiveMode::NonRecursive)
        .expect("failed to watch prompts dir");

    std::thread::spawn(move || {
        // Keep the watcher alive for the lifetime of this thread.
        let _watcher = watcher;
        for res in std_rx {
            if let Ok(event) = res {
                if event.kind.is_modify() || event.kind.is_create() {
                    for path in event.paths {
                        if let Some(payload) = build_payload(&repo_watch, &path) {
                            let _ = tx_watch.send(payload);
                        }
                    }
                }
            }
        }
    });

    let repo_for_snapshot = repo.clone();
    let tx_for_route = tx.clone();

    let app = Router::new()
        .route("/", get(index))
        .route(
            "/events",
            get(move || sse_handler(tx_for_route.clone())),
        )
        .route(
            "/snapshot",
            get(move || snapshot_handler(repo_for_snapshot.clone())),
        )
        .route("/image", get(image_handler))
        .nest_service("/static", tower_http::services::ServeDir::new(static_dir()));

    let listener = tokio::net::TcpListener::bind(("127.0.0.1", PORT))
        .await
        .expect("failed to bind port");
    println!("prompt-diff-server on http://127.0.0.1:{PORT}");
    axum::serve(listener, app).await.expect("server error");
}

fn static_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("static")
}

async fn index() -> axum::response::Html<String> {
    let html = std::fs::read_to_string(static_dir().join("index.html"))
        .unwrap_or_else(|_| "index.html not found".to_string());
    axum::response::Html(html)
}

async fn snapshot_handler(repo: PathBuf) -> axum::response::Response {
    let mut items = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&repo) {
        for entry in entries.flatten() {
            let path = entry.path();
            if let Some(payload) = build_payload(&repo, &path) {
                items.push(payload);
            }
        }
    }
    let body = format!("[{}]", items.join(","));
    axum::response::Response::builder()
        .header("content-type", "application/json")
        .body(axum::body::Body::from(body))
        .unwrap()
}

async fn sse_handler(
    tx: broadcast::Sender<String>,
) -> Sse<impl tokio_stream::Stream<Item = Result<Event, Infallible>>> {
    let rx = tx.subscribe();
    let stream = BroadcastStream::new(rx).filter_map(|msg| match msg {
        Ok(payload) => Some(Ok(Event::default().data(payload))),
        Err(_) => None,
    });
    Sse::new(stream)
}
