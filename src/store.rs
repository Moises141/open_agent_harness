use crate::models::*;
use crate::policy::PolicyEngine;
use crate::yaml;
use anyhow::{Context, Result, anyhow};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct AgentWorkspace {
    pub root_dir: PathBuf,
    pub agents_dir: PathBuf,
    pub protocol: Protocol,
    pub agents: HashMap<String, AgentDefinition>,
    pub skills: HashMap<String, SkillDefinition>,
    pub tools: HashMap<String, ToolDefinition>,
    pub profile: Profile,
    pub state: State,
    pub queue: Queue,
    pub security: Security,
    pub db_conventions: DbConventions,
    pub handoffs: Vec<Handoff>,
    pub verifications: Vec<VerificationReport>,
}

#[allow(dead_code)]
impl AgentWorkspace {
    /// Discovers and loads the `.agents` workspace starting from `start_dir`.
    pub fn load(start_dir: Option<&Path>) -> Result<Self> {
        let agents_dir = find_agents_dir(start_dir)?;
        let root_dir = agents_dir
            .parent()
            .ok_or_else(|| anyhow!("Failed to determine root directory"))?
            .to_path_buf();

        // 1. Protocol
        let protocol_path = agents_dir.join("protocol.yaml");
        let protocol_content = fs::read_to_string(&protocol_path)
            .with_context(|| format!("Failed to read {}", protocol_path.display()))?;
        let protocol_val = yaml::parse_yaml(&protocol_content)?;
        let protocol: Protocol = serde_json::from_value(protocol_val)
            .with_context(|| "Failed to deserialize protocol.yaml")?;

        // 2. Tools (.agents/tools/**/*.yaml)
        let tools = load_tools(&agents_dir.join("tools"))?;

        // 3. Skills (.agents/skills/**/skill.yaml + optional instructions.md)
        let skills = load_skills(&agents_dir.join("skills"))?;

        // 4. Agents (.agents/agents/*.yaml)
        let mut agents = HashMap::new();
        let agents_subdir = agents_dir.join("agents");
        if agents_subdir.exists() {
            for entry in fs::read_dir(&agents_subdir)? {
                let entry = entry?;
                let path = entry.path();
                if path.extension().and_then(|s| s.to_str()) == Some("yaml") {
                    let content = fs::read_to_string(&path)?;
                    let val = yaml::parse_yaml(&content)?;
                    let def: AgentDefinition = serde_json::from_value(val).with_context(|| {
                        format!("Failed to deserialize agent at {}", path.display())
                    })?;
                    if agents.contains_key(def.id()) {
                        return Err(anyhow!(
                            "Duplicate agent id '{}' at {}",
                            def.id(),
                            path.display()
                        ));
                    }
                    agents.insert(def.id().to_string(), def);
                }
            }
        }

        // Fail-fast schema v2 referential integrity & least-privilege validation
        validate_registry(&agents, &skills, &tools)?;

        // 5. Profile
        let profile_path = agents_dir.join("profile.yaml");
        let profile_content = fs::read_to_string(&profile_path)
            .with_context(|| format!("Failed to read {}", profile_path.display()))?;
        let profile_val = yaml::parse_yaml(&profile_content)?;
        let profile: Profile = serde_json::from_value(profile_val)
            .with_context(|| "Failed to deserialize profile.yaml")?;

        // 6. State
        let state_path = agents_dir.join("state.yaml");
        let state_content = fs::read_to_string(&state_path)
            .with_context(|| format!("Failed to read {}", state_path.display()))?;
        let state_val = yaml::parse_yaml(&state_content)?;
        let state: State = serde_json::from_value(state_val)
            .with_context(|| "Failed to deserialize state.yaml")?;

        // 7. Queue
        let queue_path = agents_dir.join("queue.yaml");
        let queue_content = fs::read_to_string(&queue_path)
            .with_context(|| format!("Failed to read {}", queue_path.display()))?;
        let queue_val = yaml::parse_yaml(&queue_content)?;
        let queue: Queue = serde_json::from_value(queue_val)
            .with_context(|| "Failed to deserialize queue.yaml")?;

        // 8. Security
        let security_path = agents_dir.join("security.yaml");
        let security_content = fs::read_to_string(&security_path)
            .with_context(|| format!("Failed to read {}", security_path.display()))?;
        let security_val = yaml::parse_yaml(&security_content)?;
        let security: Security = serde_json::from_value(security_val)
            .with_context(|| "Failed to deserialize security.yaml")?;

        // 9. DB Conventions
        let db_path = agents_dir.join("db_conventions.yaml");
        let db_content = fs::read_to_string(&db_path)
            .with_context(|| format!("Failed to read {}", db_path.display()))?;
        let db_val = yaml::parse_yaml(&db_content)?;
        let db_conventions: DbConventions = serde_json::from_value(db_val)
            .with_context(|| "Failed to deserialize db_conventions.yaml")?;

        // 10. Handoffs
        let mut handoffs = Vec::new();
        let handoffs_dir = agents_dir.join("handoffs");
        if handoffs_dir.exists() {
            let mut paths = Vec::new();
            for entry in fs::read_dir(&handoffs_dir)? {
                let entry = entry?;
                let path = entry.path();
                if path.extension().and_then(|s| s.to_str()) == Some("yaml") {
                    paths.push(path);
                }
            }
            paths.sort();
            for path in paths {
                let content = fs::read_to_string(&path)?;
                let val = yaml::parse_yaml(&content)?;
                match serde_json::from_value::<Handoff>(val) {
                    Ok(h) => handoffs.push(h),
                    Err(e) => eprintln!("Skipping handoff at {}: {}", path.display(), e),
                }
            }
        }

        // 11. Verifications
        let mut verifications = Vec::new();
        let verif_dir = agents_dir.join("verification");
        if verif_dir.exists() {
            for entry in fs::read_dir(&verif_dir)? {
                let entry = entry?;
                let path = entry.path();
                if path.extension().and_then(|s| s.to_str()) == Some("yaml") {
                    let content = fs::read_to_string(&path)?;
                    let val = yaml::parse_yaml(&content)?;
                    match serde_json::from_value::<VerificationReport>(val) {
                        Ok(v) => verifications.push(v),
                        Err(e) => {
                            eprintln!("Skipping verification report at {}: {}", path.display(), e)
                        }
                    }
                }
            }
        }

        Ok(Self {
            root_dir,
            agents_dir,
            protocol,
            agents,
            skills,
            tools,
            profile,
            state,
            queue,
            security,
            db_conventions,
            handoffs,
            verifications,
        })
    }

    /// Writes a file inside `root_dir` only after passing `PolicyEngine::check_file_write`.
    pub fn write_scoped_file(
        &self,
        agent_id: &str,
        relative_path: &str,
        content: &str,
    ) -> Result<PathBuf> {
        PolicyEngine::check_file_write(self, agent_id, relative_path)?;
        let target = self.root_dir.join(relative_path);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&target, content)?;
        Ok(target)
    }

    /// Saves updated queue.yaml
    pub fn save_queue(&self) -> Result<()> {
        PolicyEngine::check_file_write(self, "nora", "queue.yaml")?;
        let val = serde_json::to_value(&self.queue)?;
        let yaml_str = yaml::to_yaml_string(&val);
        let header = "# Written by Nora only.\n";
        let content = format!("{}{}", header, yaml_str);
        fs::write(self.agents_dir.join("queue.yaml"), content)?;
        Ok(())
    }

    /// Saves updated state.yaml
    pub fn save_state(&self) -> Result<()> {
        PolicyEngine::check_file_write(self, "edith", "state.yaml")?;
        let val = serde_json::to_value(&self.state)?;
        let yaml_str = yaml::to_yaml_string(&val);
        let header = "# Written by Edith only. Reflects verified reality, not plans.\n";
        let content = format!("{}{}", header, yaml_str);
        fs::write(self.agents_dir.join("state.yaml"), content)?;
        Ok(())
    }

    /// Saves updated profile.yaml
    pub fn save_profile(&self) -> Result<()> {
        PolicyEngine::check_file_write(self, "jessica", "profile.yaml")?;
        let val = serde_json::to_value(&self.profile)?;
        let yaml_str = yaml::to_yaml_string(&val);
        let header = "# Written by Jessica only. Fill during intake; update when facts change.\n";
        let content = format!("{}{}", header, yaml_str);
        fs::write(self.agents_dir.join("profile.yaml"), content)?;
        Ok(())
    }

    /// Saves updated security.yaml
    pub fn save_security(&self) -> Result<()> {
        PolicyEngine::check_file_write(self, "sofia", "security.yaml")?;
        let val = serde_json::to_value(&self.security)?;
        let yaml_str = yaml::to_yaml_string(&val);
        let header = "# Written by Sofia only.\n";
        let content = format!("{}{}", header, yaml_str);
        fs::write(self.agents_dir.join("security.yaml"), content)?;
        Ok(())
    }

    /// Saves updated db_conventions.yaml
    pub fn save_db_conventions(&self) -> Result<()> {
        PolicyEngine::check_file_write(self, "amy", "db_conventions.yaml")?;
        let val = serde_json::to_value(&self.db_conventions)?;
        let yaml_str = yaml::to_yaml_string(&val);
        let header = "# Written by Amy only.\n";
        let content = format!("{}{}", header, yaml_str);
        fs::write(self.agents_dir.join("db_conventions.yaml"), content)?;
        Ok(())
    }

    /// Writes a new append-only handoff file
    pub fn write_handoff(&mut self, handoff: &Handoff) -> Result<PathBuf> {
        let to_str = handoff.to.join("-and-");
        let filename = format!("{:04}-{}-to-{}.yaml", handoff.id, handoff.from, to_str);
        if handoff.from != "human" {
            PolicyEngine::check_file_write(self, &handoff.from, &format!("handoffs/{}", filename))?;
        }
        let handoff_dir = self.agents_dir.join("handoffs");
        if !handoff_dir.exists() {
            fs::create_dir_all(&handoff_dir)?;
        }
        let file_path = handoff_dir.join(&filename);
        if file_path.exists() {
            return Err(anyhow!(
                "Handoff file already exists at {}. Handoffs are append-only!",
                file_path.display()
            ));
        }

        let val = serde_json::to_value(handoff)?;
        let yaml_str = yaml::to_yaml_string(&val);
        fs::write(&file_path, yaml_str)?;
        self.handoffs.push(handoff.clone());
        Ok(file_path)
    }

    /// Writes a verification report
    pub fn write_verification(&mut self, report: &VerificationReport) -> Result<PathBuf> {
        // The task name is user input: keep it from adding path separators or overlong names
        let slug: String = report
            .task
            .to_lowercase()
            .chars()
            .map(|c| if c.is_alphanumeric() { c } else { '-' })
            .take(40)
            .collect();
        let verif_dir = self.agents_dir.join("verification");
        if !verif_dir.exists() {
            fs::create_dir_all(&verif_dir)?;
        }
        // Never overwrite an earlier report, even if some could not be loaded
        let mut n = self.verifications.len() + 1;
        let mut file_path = verif_dir.join(format!("{:04}-{}.yaml", n, slug));
        while file_path.exists() {
            n += 1;
            file_path = verif_dir.join(format!("{:04}-{}.yaml", n, slug));
        }
        if let Some(name) = file_path.file_name().and_then(|n| n.to_str()) {
            PolicyEngine::check_file_write(self, "tess", &format!("verification/{}", name))?;
        }
        let val = serde_json::to_value(report)?;
        let yaml_str = yaml::to_yaml_string(&val);
        fs::write(&file_path, yaml_str)?;
        self.verifications.push(report.clone());
        Ok(file_path)
    }

    /// Next available handoff ID
    pub fn next_handoff_id(&self) -> u32 {
        self.handoffs.iter().map(|h| h.id).max().unwrap_or(0) + 1
    }

    /// Returns the latest handoff involving the given agent or task
    pub fn latest_handoff_for(&self, agent_id: &str) -> Option<&Handoff> {
        self.handoffs
            .iter()
            .rev()
            .find(|h| h.from == agent_id || h.to.iter().any(|t| t == agent_id))
    }
}

fn find_agents_dir(start_dir: Option<&Path>) -> Result<PathBuf> {
    let mut current = match start_dir {
        Some(d) => d.to_path_buf(),
        None => std::env::current_dir()?,
    };

    loop {
        let candidate = current.join(".agents");
        if candidate.is_dir() && candidate.join("protocol.yaml").is_file() {
            return Ok(candidate);
        }
        if !current.pop() {
            break;
        }
    }

    // Also check current directory itself
    if let Some(d) = start_dir
        && d.is_dir()
        && d.join("protocol.yaml").is_file()
    {
        return Ok(d.to_path_buf());
    }

    Err(anyhow!(
        "Could not find .agents directory containing protocol.yaml in current or ancestor directories"
    ))
}

fn validate_registry_id(id: &str, kind: &str, path: &Path) -> Result<()> {
    if id.is_empty() || id.starts_with('/') || id.contains("..") || id.contains('\\') {
        return Err(anyhow!(
            "Invalid {} id '{}' at {} (must not be empty, absolute, or contain traversal)",
            kind,
            id,
            path.display()
        ));
    }
    Ok(())
}

fn collect_yaml_files(
    dir: &Path,
    filename_filter: Option<&str>,
    out: &mut Vec<PathBuf>,
) -> Result<()> {
    if !dir.exists() {
        return Ok(());
    }
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            collect_yaml_files(&path, filename_filter, out)?;
        } else if path.extension().and_then(|s| s.to_str()) == Some("yaml") {
            let matches = match filename_filter {
                Some(name) => path.file_name().and_then(|s| s.to_str()) == Some(name),
                None => true,
            };
            if matches {
                out.push(path);
            }
        }
    }
    Ok(())
}

fn load_tools(tools_dir: &Path) -> Result<HashMap<String, ToolDefinition>> {
    let mut tools = HashMap::new();
    let mut paths = Vec::new();
    collect_yaml_files(tools_dir, None, &mut paths)?;
    paths.sort();

    for path in paths {
        let content = fs::read_to_string(&path)?;
        let val = yaml::parse_yaml(&content)?;
        let def: ToolDefinition = serde_json::from_value(val)
            .with_context(|| format!("Failed to deserialize tool at {}", path.display()))?;
        validate_registry_id(&def.id, "tool", &path)?;
        if tools.contains_key(&def.id) {
            return Err(anyhow!(
                "Duplicate tool id '{}' at {}",
                def.id,
                path.display()
            ));
        }
        tools.insert(def.id.clone(), def);
    }
    Ok(tools)
}

fn load_skills(skills_dir: &Path) -> Result<HashMap<String, SkillDefinition>> {
    let mut skills = HashMap::new();
    let mut paths = Vec::new();
    collect_yaml_files(skills_dir, Some("skill.yaml"), &mut paths)?;
    paths.sort();

    for path in paths {
        let content = fs::read_to_string(&path)?;
        let val = yaml::parse_yaml(&content)?;
        let mut def: SkillDefinition = serde_json::from_value(val)
            .with_context(|| format!("Failed to deserialize skill at {}", path.display()))?;
        validate_registry_id(&def.id, "skill", &path)?;

        // Optional sibling instructions.md appends to the skill prompt
        if let Some(parent) = path.parent() {
            let md_path = parent.join("instructions.md");
            if md_path.is_file() {
                let extra = fs::read_to_string(&md_path)?;
                if !def.prompt.is_empty() {
                    def.prompt.push('\n');
                }
                def.prompt.push_str(&extra);
            }
        }

        if skills.contains_key(&def.id) {
            return Err(anyhow!(
                "Duplicate skill id '{}' at {}",
                def.id,
                path.display()
            ));
        }
        skills.insert(def.id.clone(), def);
    }
    Ok(skills)
}

fn validate_registry(
    agents: &HashMap<String, AgentDefinition>,
    skills: &HashMap<String, SkillDefinition>,
    tools: &HashMap<String, ToolDefinition>,
) -> Result<()> {
    // Every skill's required tool must exist
    for skill in skills.values() {
        for req in &skill.requires_tools {
            if !tools.contains_key(req) {
                return Err(anyhow!(
                    "Skill '{}' requires unknown tool '{}'",
                    skill.id,
                    req
                ));
            }
        }
    }

    // Validate agent references & strict read-only least privilege
    for agent in agents.values() {
        for skill_id in agent.skill_refs() {
            if !skills.contains_key(skill_id) {
                return Err(anyhow!(
                    "Agent '{}' references unknown skill '{}'",
                    agent.id(),
                    skill_id
                ));
            }
        }
        for tool_id in &agent.tools {
            let tool = tools.get(tool_id).ok_or_else(|| {
                anyhow!(
                    "Agent '{}' references unknown tool '{}'",
                    agent.id(),
                    tool_id
                )
            })?;
            if agent.is_strictly_read_only() && tool.mode != ToolMode::ReadOnly {
                return Err(anyhow!(
                    "Least-Privilege Violation: read-only agent '{}' cannot attach non-read-only tool '{}' (mode: {:?})",
                    agent.id(),
                    tool.id,
                    tool.mode
                ));
            }
        }
    }

    Ok(())
}
