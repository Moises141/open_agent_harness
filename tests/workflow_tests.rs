//! Whole conversations through the real binary, against a local stand-in model.
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

/// Replies in order, then repeats the last reply. Reports every request body.
fn server(replies: &'static [&'static str]) -> (u16, mpsc::Receiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for (n, stream) in listener.incoming().enumerate() {
            let mut s = stream.unwrap();
            let mut req = Vec::new();
            let mut chunk = [0u8; 4096];
            while !req.ends_with(b"}") {
                let read = s.read(&mut chunk).unwrap_or(0);
                if read == 0 {
                    break;
                }
                req.extend_from_slice(&chunk[..read]);
            }
            let _ = tx.send(String::from_utf8_lossy(&req).into_owned());
            let reply = replies[n.min(replies.len() - 1)];
            let body =
                serde_json::json!({"choices": [{"message": {"content": reply}}]}).to_string();
            let _ = write!(
                s,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    (port, rx)
}

fn workspace(name: &str, port: u16) -> PathBuf {
    let root = std::env::temp_dir().join(format!("oaflow-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let dir = root.join(".agents");
    std::fs::create_dir_all(dir.join("workflows")).unwrap();
    std::fs::create_dir_all(dir.join("agents")).unwrap();
    let shipped = Path::new(env!("CARGO_MANIFEST_DIR")).join(".agents/workflows");
    for file in std::fs::read_dir(shipped)
        .unwrap()
        .map(|e| e.unwrap().path())
    {
        std::fs::copy(&file, dir.join("workflows").join(file.file_name().unwrap())).unwrap();
    }
    for file in ["state", "queue", "security", "db_conventions"] {
        std::fs::write(dir.join(format!("{file}.yaml")), "schema_version: 1\n").unwrap();
    }
    std::fs::write(dir.join("protocol.yaml"), "version: 1\n").unwrap();
    std::fs::write(
        dir.join("profile.yaml"),
        "schema_version: 1\npermissions:\n  forbidden_paths: [secrets/]\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("models.yaml"),
        format!("offline_llamacpp:\n  - id: mock\n    base_url: http://127.0.0.1:{port}/v1\n    model: m\n"),
    )
    .unwrap();
    root
}

fn run(root: &Path, args: &[&str], input: &str) -> (bool, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_oa"))
        .arg("--dir")
        .arg(root)
        .arg("workflow")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let _ = child.stdin.take().unwrap().write_all(input.as_bytes());
    let out = child.wait_with_output().unwrap();
    let text =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    (out.status.success(), text)
}

fn saved(root: &Path) -> Vec<String> {
    let Ok(dir) = std::fs::read_dir(root.join(".agents/canvas/text")) else {
        return Vec::new();
    };
    dir.map(|e| std::fs::read_to_string(e.unwrap().path()).unwrap())
        .collect()
}

#[test]
fn lists_the_five_workflows() {
    let (ok, out) = run(&workspace("list", 1), &["list"], "");
    assert!(ok, "{out}");
    for id in [
        "grammar",
        "mockup",
        "storytelling",
        "study-notes",
        "summarize",
    ] {
        assert!(out.contains(id), "{out}");
    }
}

#[test]
fn grammar_revises_looks_up_words_and_saves_without_notes() {
    let (port, rx) = server(&[
        "I am happy.\n---NOTES---\nfixed verb",
        "glad, cheerful",
        "I am glad.",
    ]);
    let root = workspace("grammar", port);
    let (ok, out) = run(
        &root,
        &["run", "grammar"],
        "i is happy\n.\n/synonyms happy\nuse glad\n/save\n",
    );
    assert!(ok, "{out}");
    assert!(out.contains("glad, cheerful"), "{out}");
    assert_eq!(saved(&root), ["I am glad.\n"]);
    let requests: Vec<String> = rx.try_iter().collect();
    assert_eq!(requests.len(), 3);
    assert!(requests[1].contains("same meaning"), "{}", requests[1]);
    assert!(requests[2].contains("use glad") && requests[2].contains("fixed verb"));
}

#[test]
fn story_notes_are_sent_back_and_quit_saves_nothing() {
    let (port, rx) = server(&["Once.\n---NOTES---\nhero is Ada", "Once more."]);
    let root = workspace("story", port);
    let (ok, out) = run(
        &root,
        &["run", "storytelling"],
        "fable\na fox\ncontinue\n/quit\n",
    );
    assert!(ok, "{out}");
    assert!(saved(&root).is_empty());
    let requests: Vec<String> = rx.try_iter().collect();
    assert!(requests[1].contains("hero is Ada"), "{}", requests[1]);
}

#[test]
fn secret_files_are_never_sent() {
    let (port, rx) = server(&["x"]);
    let root = workspace("secret", port);
    std::fs::write(root.join(".env"), "KEY=1").unwrap();
    let env = root.join(".env");
    let (ok, out) = run(
        &root,
        &["run", "grammar", "--file", env.to_str().unwrap()],
        "",
    );
    assert!(!ok && out.contains("Refusing"), "{out}");
    assert!(rx.recv_timeout(Duration::from_millis(200)).is_err());
}

#[test]
fn model_output_cannot_control_the_terminal() {
    let (port, _rx) = server(&["safe\u{1b}[2Jtext"]);
    let (ok, out) = run(
        &workspace("escape", port),
        &["run", "grammar"],
        "a\n.\n/quit\n",
    );
    assert!(ok && out.contains("safe[2Jtext"), "{out:?}");
}
