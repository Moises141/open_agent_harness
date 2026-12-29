//! Drives the real binary to prove the rules hold, not just the functions behind them.
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

fn workspace(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("venforce-{}-{}", name, std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join(".agents/agents")).unwrap();
    for (file, body) in [
        ("protocol.yaml", "version: 1\n"),
        (
            "profile.yaml",
            "schema_version: 1\npermissions:\n  shell_commands: allowlist\n  shell_allowlist: []\n",
        ),
        ("state.yaml", "schema_version: 1\n"),
        (
            "queue.yaml",
            "schema_version: 1\ntasks:\n  - id: T-001\n    request: add a button\n    status: routed\n    assigned: [jessica, tess, edith]\n",
        ),
        ("security.yaml", "schema_version: 1\n"),
        ("db_conventions.yaml", "schema_version: 1\n"),
    ] {
        std::fs::write(root.join(".agents").join(file), body).unwrap();
    }
    for id in ["nora", "clara", "iris", "jessica", "tess", "edith"] {
        let body =
            format!("agent:\n  id: {id}\n  name: {id}\n  version: 1\n  role: r\n  objective: o\n");
        std::fs::write(root.join(format!(".agents/agents/{id}.yaml")), body).unwrap();
    }
    root
}

fn open_agent(root: &PathBuf, args: &[&str], input: &str) -> String {
    let mut child = Command::new(env!("CARGO_BIN_EXE_open-agent"))
        .arg("--dir")
        .arg(root)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[test]
fn empty_allowlist_runs_nothing() {
    let root = workspace("allowlist");
    let out = open_agent(
        &root,
        &["run", "T-001", "--provider", "human"],
        "2\necho x > pwned.txt\n2\ntouch pwned.txt\n5\n",
    );
    assert!(!root.join("pwned.txt").exists(), "command ran: {out}");
}

#[test]
fn simulated_run_never_passes_or_completes() {
    let root = workspace("simulation");
    open_agent(&root, &["run", "T-001"], "");
    let read_all = |dir: &str| -> String {
        std::fs::read_dir(root.join(".agents").join(dir))
            .unwrap()
            .map(|e| std::fs::read_to_string(e.unwrap().path()).unwrap())
            .collect()
    };
    let queue = std::fs::read_to_string(root.join(".agents/queue.yaml")).unwrap();
    assert!(queue.contains("status: blocked"), "{queue}");
    let report = read_all("verification");
    assert!(
        report.contains("result: partial") && !report.contains("result: pass"),
        "{report}"
    );
    let handoffs = read_all("handoffs");
    assert!(
        handoffs.contains("SIMULATED") && !handoffs.contains("cargo check clean"),
        "{handoffs}"
    );
}

#[test]
fn pipeline_without_edith_is_not_done_either() {
    let root = workspace("short");
    let queue = root.join(".agents/queue.yaml");
    let text = std::fs::read_to_string(&queue)
        .unwrap()
        .replace("tess, edith]", "tess]");
    std::fs::write(&queue, text).unwrap();
    open_agent(&root, &["run", "T-001"], "");
    let after = std::fs::read_to_string(&queue).unwrap();
    assert!(after.contains("status: blocked"), "{after}");
}

#[test]
fn auto_advance_does_not_panic() {
    let root = workspace("advance");
    let out = open_agent(&root, &["run", "T-001", "--provider", "human"], "4\n5\n");
    assert!(out.contains("Simulated"), "{out}");
}

#[test]
fn research_pipeline_can_be_simulated() {
    let root = workspace("research");
    let queue = root.join(".agents/queue.yaml");
    let text = std::fs::read_to_string(&queue)
        .unwrap()
        .replace("jessica, tess, edith]", "clara, iris]");
    std::fs::write(&queue, text).unwrap();
    open_agent(&root, &["run", "T-001"], "");
    let after = std::fs::read_to_string(&queue).unwrap();
    assert!(after.contains("status: blocked"), "{after}");
}
