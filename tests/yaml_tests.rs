//! Cases the hand-written parser got wrong.
use agent_harness::yaml::{parse_yaml, to_yaml_string};
use serde_json::json;

#[test]
fn colons_in_list_items_stay_text() {
    let v = parse_yaml("a:\n  - cargo test -- yaml::tests\n  - http://example.com\n").unwrap();
    assert_eq!(
        v,
        json!({"a": ["cargo test -- yaml::tests", "http://example.com"]})
    );
}

#[test]
fn block_text_keeps_indentation_and_folds() {
    let v = parse_yaml("a: |\n  one\n    - nested\nb: >\n  one\n  two\n").unwrap();
    assert_eq!(v, json!({"a": "one\n  - nested\n", "b": "one two\n"}));
}

#[test]
fn broken_input_is_an_error() {
    assert!(parse_yaml("a: [x\nb c\n").is_err());
}

#[test]
fn written_values_read_back_unchanged() {
    let v = json!({"text": "key: value # not a comment\n  indented", "like_bool": "true", "like_num": "007", "empty": [], "n": 3});
    assert_eq!(parse_yaml(&to_yaml_string(&v)).unwrap(), v);
}

#[test]
fn every_shipped_yaml_file_loads() {
    let mut dirs = vec![std::path::PathBuf::from(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/.agents"
    ))];
    while let Some(dir) = dirs.pop() {
        for path in std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()) {
            if path.is_dir() {
                dirs.push(path);
            } else if path.extension().is_some_and(|e| e == "yaml" || e == "yml") {
                parse_yaml(&std::fs::read_to_string(&path).unwrap())
                    .unwrap_or_else(|e| panic!("{}: {e:#}", path.display()));
            }
        }
    }
}
