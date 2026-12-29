//! Shared canvas pool (`.agents/canvas/`): append-only files that agents share.
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use serde::{Deserialize, Serialize};

use crate::store::AgentWorkspace;
use crate::yaml;

const HEADER: &str = "# Shared canvas index. New items are appended by `open-agent canvas put`.\n\
# Do not rewrite or delete another agent's entries.\n";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CanvasItem {
    pub id: String,
    pub from: String,
    /// Path relative to the canvas folder
    pub file: String,
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Pool {
    pub schema_version: u32,
    #[serde(default)]
    pub items: Vec<CanvasItem>,
}

/// Reads the index. A damaged index is an error, so it is never silently replaced.
pub fn load(agents_dir: &Path) -> Result<Pool> {
    let path = agents_dir.join("canvas").join("pool.yaml");
    if !path.exists() {
        return Ok(Pool {
            schema_version: 1,
            items: Vec::new(),
        });
    }
    let text = fs::read_to_string(&path).with_context(|| format!("read {}", path.display()))?;
    serde_json::from_value(yaml::parse_yaml(&text)?)
        .with_context(|| format!("invalid {}", path.display()))
}

fn folder_for(path: &Path) -> Result<&'static str> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    Ok(match ext.as_str() {
        "md" | "txt" | "json" | "yaml" | "yml" | "html" | "css" | "js" | "csv" => "text",
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" => "images",
        "mp3" | "wav" | "ogg" | "m4a" | "flac" => "audio",
        _ => bail!("Unsupported canvas file type: '{}'", path.display()),
    })
}

/// Copies `source` into the pool and appends it to the index.
pub fn put(
    workspace: &AgentWorkspace,
    from: &str,
    source: &Path,
    note: &str,
) -> Result<CanvasItem> {
    if from != "human" && !workspace.agents.contains_key(from) {
        bail!("Unknown agent '{}' (use an agent ID or 'human')", from);
    }
    // Resolve links first so a harmless-looking name can't point at a secret
    let real = source
        .canonicalize()
        .with_context(|| format!("cannot open {}", source.display()))?;
    if !real.is_file() {
        bail!("'{}' is not a file", source.display());
    }
    let real_text = real.to_string_lossy().replace('\\', "/");
    let forbidden = workspace
        .profile
        .permissions
        .iter()
        .flat_map(|p| &p.forbidden_paths);
    let name = real
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| anyhow!("Invalid file name"))?;
    if name.starts_with(".env")
        || forbidden
            .into_iter()
            .any(|f| real_text.contains(f.as_str()))
    {
        bail!(
            "Refusing to share '{}': it matches a secret or forbidden path",
            source.display()
        );
    }
    let folder = folder_for(&real)?;

    let mut pool = load(&workspace.agents_dir)?;
    let canvas_dir = workspace.agents_dir.join("canvas");
    fs::create_dir_all(canvas_dir.join(folder))?;

    let safe: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '.' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    if from != "human" {
        crate::policy::PolicyEngine::check_file_write(
            workspace,
            from,
            &format!("canvas/{}/{}", folder, safe),
        )?;
    }
    let mut number = pool
        .items
        .iter()
        .filter_map(|i| i.id.strip_prefix("C-")?.parse::<u32>().ok())
        .max()
        .unwrap_or(0)
        + 1;
    let data = fs::read(&real)?;
    // create_new never overwrites, even a file that is missing from the index
    let (id, file) = loop {
        let id = format!("C-{:04}", number);
        let file = format!("{}/{}-{}", folder, id, safe);
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(canvas_dir.join(&file))
        {
            Ok(mut out) => {
                out.write_all(&data)?;
                break (id, file);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => number += 1,
            Err(e) => return Err(e.into()),
        }
    };

    let item = CanvasItem {
        id,
        from: from.to_string(),
        file,
        note: note.to_string(),
    };
    pool.items.push(item.clone());
    let index = format!(
        "{}{}",
        HEADER,
        yaml::to_yaml_string(&serde_json::to_value(&pool)?)
    );
    let tmp: PathBuf = canvas_dir.join("pool.yaml.tmp");
    fs::write(&tmp, index)?;
    fs::rename(&tmp, canvas_dir.join("pool.yaml"))?;
    Ok(item)
}
