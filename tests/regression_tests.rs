use agent_harness::{AgentWorkspace, policy::PolicyEngine, yaml};
use serde_json::json;

fn ws() -> AgentWorkspace {
    let d = std::env::temp_dir().join(format!(
        "vrepro-{}-{:?}/.agents",
        std::process::id(),
        std::thread::current().id()
    ));
    std::fs::create_dir_all(&d).unwrap();
    for (f, c) in [
        ("protocol.yaml", "version: 1\n"),
        (
            "profile.yaml",
            "schema_version: 1\npermissions:\n  shell_commands: allowlist\n  shell_allowlist: [cargo test]\n  shell_denylist: [cargo publish]\n",
        ),
        ("state.yaml", "schema_version: 1\n"),
        ("queue.yaml", "schema_version: 1\n"),
        ("security.yaml", "schema_version: 1\n"),
        ("db_conventions.yaml", "schema_version: 1\n"),
    ] {
        std::fs::write(d.join(f), c).unwrap();
    }
    AgentWorkspace::load(Some(&d)).unwrap()
}

#[test]
fn yaml_round_trips_strings() {
    for s in [
        "true",
        "null",
        "123",
        "1.5",
        "- item",
        "'q'",
        "\"q\"",
        "fix #12: \"a\"",
        "a\\b",
        "[x]",
        " pad ",
        "|",
        ">",
        "key: |",
        "don't # stop",
    ] {
        for v in [
            json!({"k": s}),
            json!({"l": [s]}),
            json!({"l": [{"k": s, "z": 1}]}),
        ] {
            assert_eq!(
                yaml::parse_yaml(&yaml::to_yaml_string(&v)).unwrap(),
                v,
                "input {s:?}"
            );
        }
    }
}
#[test]
fn allowlist_blocks_chaining() {
    let w = ws();
    assert!(PolicyEngine::check_command_safety(&w, "cargo test --offline").is_ok());
    for c in [
        "cargo test; echo pwned",
        "cargo test && echo x",
        "cargo testx",
        "cargo test | sh",
        "cargo test $(id)",
        "cargo test\nid",
    ] {
        assert!(
            PolicyEngine::check_command_safety(&w, c).is_err(),
            "allowed {c:?}"
        );
    }
}
#[test]
fn offline_comment_is_no_bypass() {
    assert!(PolicyEngine::check_offline_command("git push origin main # --offline").is_err());
    assert!(PolicyEngine::check_offline_command("npm i left-pad --offline").is_ok());
}

#[test]
fn yaml_list_items_align_keys() {
    let v = json!({"tasks": [{"a": 1, "b": [{"c": 2, "d": {"e": 3}}]}]});
    let out = yaml::to_yaml_string(&v);
    assert!(out.contains("\n- a: 1\n  b:\n"), "{out}");
    assert_eq!(yaml::parse_yaml(&out).unwrap(), v);
}

#[test]
fn canvas_put_appends_without_overwriting() {
    let w = ws();
    let _ = std::fs::remove_dir_all(w.agents_dir.join("canvas"));
    let dir = w.root_dir.clone();
    std::fs::write(dir.join("story.md"), "Once").unwrap();
    std::fs::write(dir.join(".env"), "KEY=1").unwrap();
    let a =
        agent_harness::canvas::put(&w, "human", &dir.join("story.md"), "draft #1: \"go\"").unwrap();
    let b = agent_harness::canvas::put(&w, "human", &dir.join("story.md"), "true").unwrap();
    assert_eq!((a.id.as_str(), b.id.as_str()), ("C-0001", "C-0002"));
    let items = agent_harness::canvas::load(&w.agents_dir).unwrap().items;
    assert_eq!(
        (items[0].note.as_str(), items[1].note.as_str()),
        ("draft #1: \"go\"", "true")
    );
    assert!(agent_harness::canvas::put(&w, "human", &dir.join(".env"), "").is_err());
    assert!(agent_harness::canvas::put(&w, "nobody", &dir.join("story.md"), "").is_err());
}

#[tokio::test]
async fn drafts_pass_between_agents_and_failures_record_nothing() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let base = ws();
    let dir = base.agents_dir.clone();
    let _ = std::fs::remove_dir_all(dir.join("canvas"));
    let _ = std::fs::remove_dir_all(dir.join("handoffs"));
    std::fs::create_dir_all(dir.join("agents")).unwrap();
    for id in ["jessica", "edith", "nora"] {
        std::fs::write(dir.join(format!("agents/{id}.yaml")),
            format!("agent:\n  id: {id}\n  name: {id}\n  version: 1\n  role: writer\n  objective: write\n")).unwrap();
    }
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<String>();
    let server = tokio::spawn(async move {
        for reply in ["first draft", "```md\nsecond draft\n```"] {
            let (mut s, _) = listener.accept().await.unwrap();
            let mut req = Vec::new();
            let mut chunk = [0u8; 4096];
            // Read until the JSON body is complete
            while !req.ends_with(b"}") {
                let n = s.read(&mut chunk).await.unwrap();
                if n == 0 {
                    break;
                }
                req.extend_from_slice(&chunk[..n]);
            }
            tx.send(String::from_utf8_lossy(&req).into_owned()).unwrap();
            let body =
                serde_json::json!({"choices": [{"message": {"content": reply}}]}).to_string();
            let res = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            s.write_all(res.as_bytes()).await.unwrap();
        }
    });
    std::fs::write(dir.join("models.yaml"), format!(
        "offline_llamacpp:\n  - id: mock\n    base_url: http://127.0.0.1:{port}/v1\n    model: m\n")).unwrap();

    let mut w = AgentWorkspace::load(Some(&dir)).unwrap();
    let pipeline = vec!["jessica".to_string(), "edith".to_string()];
    let id =
        agent_harness::Orchestrator::enqueue_task(&mut w, "Write a story", None, Some(pipeline))
            .unwrap()
            .id;
    agent_harness::runner::draft::draft_step(&mut w, &id)
        .await
        .unwrap();
    agent_harness::runner::draft::draft_step(&mut w, &id)
        .await
        .unwrap();
    server.await.unwrap();
    rx.recv().await.unwrap();
    assert!(rx.recv().await.unwrap().contains("first draft"));
    let items = agent_harness::canvas::load(&dir).unwrap().items;
    let last = std::fs::read_to_string(dir.join("canvas").join(&items[1].file)).unwrap();
    assert_eq!(last, "second draft\n");
    assert!(w.queue.tasks.last().unwrap().is_terminal());

    // The server is gone now: nothing may be recorded or advanced
    let id = agent_harness::Orchestrator::enqueue_task(
        &mut w,
        "Another",
        None,
        Some(vec!["jessica".into()]),
    )
    .unwrap()
    .id;
    assert!(
        agent_harness::runner::draft::draft_step(&mut w, &id)
            .await
            .is_err()
    );
    assert_eq!(w.handoffs.len(), 2);
    assert_eq!(w.queue.tasks.last().unwrap().current_agent_index, 0);
}
