//! Built-in skills loader and MCP `read_skill` tool (`skills.list`, `skills.read`, `agent.readSkill`).
//!
//! Skills are folders containing a `SKILL.md` file (with YAML frontmatter `name` and `description`)
//! plus optional reference files. All reads are strictly confined to the configured built-in skills
//! directory: skill names must match `[a-z0-9-]+`, relative file paths reject `..` / absolute paths /
//! drive letters / backslashes, and canonicalized paths must remain inside the skill root.

use std::fs::{self, File};
use std::io::Read;
use std::path::{Component, Path, PathBuf};

use archa_tools::{ToolError, ToolInfo, ToolScope};
use serde::Serialize;
use serde_json::{Value, json};

use crate::{Api, ApiError, Result};

const READ_SKILL_TOOL: &str = "read_skill";
const MAX_SKILL_NAME_LEN: usize = 120;
const MAX_SKILL_FILE_LEN: usize = 400;
const MAX_SKILL_FILE_BYTES: u64 = 1024 * 1024;
const MAX_LISTED_FILES: usize = 200;

/// Metadata for a single skill, matching `@archa/protocol` `Skill`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillInfo {
    /// `<source>:<folder name>`
    pub id: String,
    pub name: String,
    pub description: String,
    pub source: &'static str,
    pub dir: String,
    pub enabled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Summary of a skill source directory, matching `@archa/protocol` `SkillsOverview.sources[*]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillSourceSummary {
    pub source: &'static str,
    pub label: &'static str,
    pub dir: String,
    pub exists: bool,
}

/// Full response for `skills.list`, matching `@archa/protocol` `SkillsOverview`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillsOverview {
    pub skills: Vec<SkillInfo>,
    pub library_dir: String,
    pub sources: Vec<SkillSourceSummary>,
}

/// Response for `skills.read`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SkillContent {
    pub content: String,
}

/// Response for `agent.readSkill`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AgentReadSkillResult {
    pub text: String,
}

/// Default dev fallback: `<repo-root>/skills` when running debug builds.
#[must_use]
pub(crate) fn default_dev_skills_dir() -> Option<PathBuf> {
    #[cfg(debug_assertions)]
    {
        let candidate = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../skills");
        if candidate.is_dir() {
            return Some(candidate);
        }
    }
    None
}

/// Validates a skill folder name against `[a-z0-9-]+` (1..=120 chars).
pub fn validate_skill_name(name: &str) -> Result<&str> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(ApiError::Unsupported(
            "skill name cannot be empty".to_owned(),
        ));
    }
    if trimmed.len() > MAX_SKILL_NAME_LEN {
        return Err(ApiError::Unsupported(format!(
            "skill name exceeds {MAX_SKILL_NAME_LEN} characters"
        )));
    }
    if !trimmed
        .bytes()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return Err(ApiError::Unsupported(format!(
            "invalid skill name \"{trimmed}\": only lowercase letters, digits, and '-' are allowed"
        )));
    }
    Ok(trimmed)
}

/// Normalizes a skill id (e.g. `"builtin:design-svg"` or `"design-svg"`) and validates its name.
fn parse_builtin_skill_id(id: &str) -> Result<&str> {
    let trimmed = id.trim();
    if let Some((source, rest)) = trimmed.split_once(':') {
        if source != "builtin" {
            return Err(ApiError::NotFound(format!("skill not found: {trimmed}")));
        }
        return validate_skill_name(rest);
    }
    validate_skill_name(trimmed)
}

/// Validates a relative file path inside a skill directory.
fn validate_relative_skill_file(file: &str) -> Result<PathBuf> {
    let trimmed = file.trim();
    if trimmed.is_empty() {
        return Err(ApiError::Unsupported(
            "skill file path cannot be empty".to_owned(),
        ));
    }
    if trimmed.len() > MAX_SKILL_FILE_LEN {
        return Err(ApiError::Unsupported(format!(
            "skill file path exceeds {MAX_SKILL_FILE_LEN} characters"
        )));
    }
    if trimmed.contains('\0') || trimmed.contains('\\') || trimmed.contains(':') {
        return Err(ApiError::Unsupported(format!(
            "invalid skill file path \"{trimmed}\""
        )));
    }
    let rel = Path::new(trimmed);
    if rel.is_absolute() {
        return Err(ApiError::Unsupported(format!(
            "skill file path must be relative: \"{trimmed}\""
        )));
    }
    let mut clean = PathBuf::new();
    for component in rel.components() {
        match component {
            Component::Normal(part) => clean.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(ApiError::Unsupported(format!(
                    "skill file path escapes skill folder: \"{trimmed}\""
                )));
            }
        }
    }
    if clean.as_os_str().is_empty() {
        return Err(ApiError::Unsupported(format!(
            "invalid skill file path \"{trimmed}\""
        )));
    }
    Ok(clean)
}

fn read_text_capped(path: &Path) -> Result<String> {
    let meta =
        fs::metadata(path).map_err(|e| ApiError::NotFound(format!("{}: {e}", path.display())))?;
    if !meta.is_file() {
        return Err(ApiError::Unsupported(format!(
            "not a regular file: {}",
            path.display()
        )));
    }
    if meta.len() > MAX_SKILL_FILE_BYTES {
        return Err(ApiError::Unsupported(format!(
            "skill file exceeds {} bytes",
            MAX_SKILL_FILE_BYTES
        )));
    }
    let file =
        File::open(path).map_err(|e| ApiError::NotFound(format!("{}: {e}", path.display())))?;
    let mut buf = String::new();
    file.take(MAX_SKILL_FILE_BYTES + 1)
        .read_to_string(&mut buf)
        .map_err(|e| ApiError::Unsupported(format!("failed to read skill file as UTF-8: {e}")))?;
    if buf.len() as u64 > MAX_SKILL_FILE_BYTES {
        return Err(ApiError::Unsupported(format!(
            "skill file exceeds {} bytes",
            MAX_SKILL_FILE_BYTES
        )));
    }
    Ok(buf)
}

fn resolve_skill_dir(root: &Path, name: &str) -> Result<PathBuf> {
    let valid_name = validate_skill_name(name)?;
    let canon_root = fs::canonicalize(root)
        .map_err(|_| ApiError::NotFound("built-in skills directory is not available".to_owned()))?;
    let candidate = canon_root.join(valid_name);
    let canon_skill = fs::canonicalize(&candidate)
        .map_err(|_| ApiError::NotFound(format!("skill not found: {valid_name}")))?;
    if !canon_skill.starts_with(&canon_root) || !canon_skill.is_dir() {
        return Err(ApiError::Unsupported(format!(
            "skill path escapes skills root: {valid_name}"
        )));
    }
    Ok(canon_skill)
}

fn resolve_skill_file(skill_dir: &Path, rel: &Path) -> Result<PathBuf> {
    let candidate = skill_dir.join(rel);
    let canon_file = fs::canonicalize(&candidate)
        .map_err(|_| ApiError::NotFound(format!("skill file not found: {}", rel.display())))?;
    if !canon_file.starts_with(skill_dir) {
        return Err(ApiError::Unsupported(format!(
            "skill file escapes skill folder: {}",
            rel.display()
        )));
    }
    Ok(canon_file)
}

fn strip_yaml_quotes(value: &str) -> String {
    let s = value.trim();
    if s.len() >= 2
        && ((s.starts_with('"') && s.ends_with('"')) || (s.starts_with('\'') && s.ends_with('\'')))
    {
        return s[1..s.len() - 1].to_owned();
    }
    s.to_owned()
}

/// Parses `name` and `description` from a `SKILL.md` YAML frontmatter block.
fn parse_frontmatter(content: &str) -> (Option<String>, Option<String>) {
    let mut lines = content.lines();
    let Some(first) = lines.next() else {
        return (None, None);
    };
    if first.trim() != "---" {
        return (None, None);
    }
    let mut name = None;
    let mut description = None;
    let mut in_description_block = false;
    let mut block_parts: Vec<String> = Vec::new();

    for line in lines {
        let trimmed = line.trim();
        if trimmed == "---" {
            break;
        }
        if in_description_block {
            if line.starts_with(' ') || line.starts_with('\t') {
                block_parts.push(trimmed.to_owned());
                continue;
            }
            if !block_parts.is_empty() {
                description = Some(block_parts.join(" "));
                block_parts.clear();
            }
            in_description_block = false;
        }
        if let Some((key, raw_val)) = line.split_once(':') {
            let k = key.trim();
            let v = raw_val.trim();
            match k {
                "name" if !v.is_empty() => name = Some(strip_yaml_quotes(v)),
                "description" => {
                    if v == ">" || v == "|" || v == ">-" || v == "|-" {
                        in_description_block = true;
                        block_parts.clear();
                    } else if !v.is_empty() {
                        description = Some(strip_yaml_quotes(v));
                    }
                }
                _ => {}
            }
        }
    }
    if in_description_block && !block_parts.is_empty() {
        description = Some(block_parts.join(" "));
    }
    (name, description)
}

fn collect_skill_files(skill_dir: &Path, dir: &Path, out: &mut Vec<String>) {
    if out.len() >= MAX_LISTED_FILES {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|x| x.path())).collect();
    paths.sort();
    for path in paths {
        if out.len() >= MAX_LISTED_FILES {
            return;
        }
        let Ok(canon) = fs::canonicalize(&path) else {
            continue;
        };
        if !canon.starts_with(skill_dir) {
            continue;
        }
        if canon.is_dir() {
            collect_skill_files(skill_dir, &canon, out);
        } else if canon.is_file()
            && let Ok(rel) = canon.strip_prefix(skill_dir)
        {
            let text = rel.to_string_lossy().replace('\\', "/");
            if text != "SKILL.md" {
                out.push(text);
            }
        }
    }
}

/// Lists built-in skills from `builtin_dir`.
pub fn list_builtin_skills(builtin_dir: Option<&Path>, library_dir: &Path) -> SkillsOverview {
    let mut skills = Vec::new();
    let exists = builtin_dir.is_some_and(Path::is_dir);
    let source_dir_display = builtin_dir
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();

    if let Some(root) = builtin_dir
        && let Ok(canon_root) = fs::canonicalize(root)
        && let Ok(entries) = fs::read_dir(&canon_root)
    {
        let mut names: Vec<String> = Vec::new();
        for entry in entries.flatten() {
            let file_name = entry.file_name();
            let Some(name_str) = file_name.to_str() else {
                continue;
            };
            if validate_skill_name(name_str).is_err() {
                continue;
            }
            let Ok(canon_entry) = fs::canonicalize(entry.path()) else {
                continue;
            };
            if canon_entry.starts_with(&canon_root) && canon_entry.is_dir() {
                names.push(name_str.to_owned());
            }
        }
        names.sort();

        for folder_name in names {
            let skill_dir = canon_root.join(&folder_name);
            let skill_md = skill_dir.join("SKILL.md");
            if !skill_md.is_file() {
                continue;
            }
            let (name, description, error) = match read_text_capped(&skill_md) {
                Ok(content) => {
                    let (fm_name, fm_desc) = parse_frontmatter(&content);
                    let err = if fm_desc.is_none() {
                        Some("SKILL.md frontmatter is missing description".to_owned())
                    } else {
                        None
                    };
                    (
                        fm_name.unwrap_or_else(|| folder_name.clone()),
                        fm_desc.unwrap_or_default(),
                        err,
                    )
                }
                Err(e) => (folder_name.clone(), String::new(), Some(e.to_string())),
            };
            skills.push(SkillInfo {
                id: format!("builtin:{folder_name}"),
                name,
                description,
                source: "builtin",
                dir: skill_dir.to_string_lossy().into_owned(),
                enabled: true,
                error,
            });
        }
    }

    SkillsOverview {
        skills,
        library_dir: library_dir.to_string_lossy().into_owned(),
        sources: vec![SkillSourceSummary {
            source: "builtin",
            label: "Built into ArchaDev",
            dir: source_dir_display,
            exists,
        }],
    }
}

/// Reads the raw `SKILL.md` content for a built-in skill id (`builtin:<name>` or `<name>`).
pub fn read_builtin_skill(builtin_dir: Option<&Path>, id: &str) -> Result<String> {
    let root = builtin_dir.ok_or_else(|| {
        ApiError::NotFound("built-in skills directory is not available".to_owned())
    })?;
    let name = parse_builtin_skill_id(id)?;
    let skill_dir = resolve_skill_dir(root, name)?;
    let skill_md = resolve_skill_file(&skill_dir, Path::new("SKILL.md"))?;
    read_text_capped(&skill_md)
}

/// Reads a skill's `SKILL.md` (with sibling file listing) or a specific file inside that skill folder.
pub fn read_builtin_skill_file(
    builtin_dir: Option<&Path>,
    name: &str,
    file: Option<&str>,
) -> Result<String> {
    let root = builtin_dir.ok_or_else(|| {
        ApiError::NotFound("built-in skills directory is not available".to_owned())
    })?;
    let valid_name = parse_builtin_skill_id(name)?;
    let skill_dir = resolve_skill_dir(root, valid_name)?;

    if let Some(rel_raw) = file.map(str::trim).filter(|s| !s.is_empty()) {
        let rel = validate_relative_skill_file(rel_raw)?;
        let target = resolve_skill_file(&skill_dir, &rel)?;
        return read_text_capped(&target);
    }

    let skill_md = resolve_skill_file(&skill_dir, Path::new("SKILL.md"))?;
    let mut text = read_text_capped(&skill_md)?;
    let mut files = Vec::new();
    collect_skill_files(&skill_dir, &skill_dir, &mut files);
    if !files.is_empty() {
        text.push_str("\n\n---\nOther files in this skill:\n");
        for f in files {
            text.push_str("- ");
            text.push_str(&f);
            text.push('\n');
        }
    }
    Ok(text)
}

pub(crate) fn is_skills_tool(name: &str) -> bool {
    name == READ_SKILL_TOOL
}

pub(crate) fn list_tools() -> Vec<ToolInfo> {
    vec![ToolInfo {
        name: READ_SKILL_TOOL,
        description: "Read a built-in ArchaDev skill's SKILL.md and file list, or one file inside that skill folder.",
        input_schema: json!({
            "type": "object",
            "properties": {
                "name": {
                    "type": "string",
                    "description": "Skill folder name (lowercase letters, digits, hyphens; e.g. design-svg)"
                },
                "file": {
                    "type": "string",
                    "description": "Optional relative file path inside the skill folder"
                }
            },
            "required": ["name"]
        }),
        scope: ToolScope::Global,
    }]
}

impl Api {
    /// Lists built-in skills (UI `skills.list` contract).
    #[must_use]
    pub fn list_skills(&self, _doc_id: Option<&str>) -> SkillsOverview {
        let library_dir = self
            .data_dir
            .as_deref()
            .map(|d| d.join("skills"))
            .unwrap_or_default();
        list_builtin_skills(self.builtin_skills_dir.as_deref(), &library_dir)
    }

    /// Reads `SKILL.md` of a built-in skill by id (`builtin:<name>` or `<name>`) (UI `skills.read` contract).
    pub fn read_skill(&self, id: &str) -> Result<SkillContent> {
        let content = read_builtin_skill(self.builtin_skills_dir.as_deref(), id)?;
        Ok(SkillContent { content })
    }

    /// Reads a built-in skill's `SKILL.md` (plus file list) or one relative file inside it (`agent.readSkill`).
    pub fn read_skill_file(&self, name: &str, file: Option<&str>) -> Result<AgentReadSkillResult> {
        let text = read_builtin_skill_file(self.builtin_skills_dir.as_deref(), name, file)?;
        Ok(AgentReadSkillResult { text })
    }

    pub(crate) fn call_skills_tool(&self, name: &str, input: &Value) -> Result<Value> {
        match name {
            READ_SKILL_TOOL => {
                let skill_name = input
                    .get("name")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| ToolError::BadInput {
                        tool: READ_SKILL_TOOL,
                        reason: "missing string argument `name`".to_owned(),
                    })?;
                let file = input.get("file").and_then(Value::as_str);
                let out = self.read_skill_file(skill_name, file)?;
                Ok(json!({ "text": out.text }))
            }
            other => Err(ToolError::Unknown(other.to_owned()).into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn create_temp_dir(label: &str) -> PathBuf {
        let base = std::env::temp_dir().join(format!(
            "archadev-skills-test-{label}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        fs::create_dir_all(&base).unwrap();
        base
    }

    #[test]
    fn list_and_read_builtin_skills_from_repo() {
        let repo_skills = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../skills");
        let overview = list_builtin_skills(Some(&repo_skills), Path::new("/tmp/lib"));
        assert!(!overview.skills.is_empty(), "expected bundled skills");
        assert!(overview.skills.iter().any(|s| s.id == "builtin:design-svg"));
        assert!(
            overview
                .skills
                .iter()
                .all(|s| s.source == "builtin" && s.enabled)
        );

        let md = read_builtin_skill(Some(&repo_skills), "builtin:design-svg").unwrap();
        assert!(md.contains("name: design-svg"));

        let agent_text = read_builtin_skill_file(Some(&repo_skills), "design-svg", None).unwrap();
        assert!(agent_text.contains("name: design-svg"));
    }

    #[test]
    fn rejects_invalid_names_and_path_traversal() {
        let root = create_temp_dir("traversal");
        let secret = root.join("secret.txt");
        fs::write(&secret, "top-secret").unwrap();
        let skills_root = root.join("skills");
        let valid_skill = skills_root.join("my-skill");
        fs::create_dir_all(valid_skill.join("refs")).unwrap();
        fs::write(
            valid_skill.join("SKILL.md"),
            "---\nname: my-skill\ndescription: A test skill\n---\n# Body\n",
        )
        .unwrap();
        fs::write(valid_skill.join("refs/note.md"), "ok-ref").unwrap();

        // Reading valid nested file succeeds
        let ref_content =
            read_builtin_skill_file(Some(&skills_root), "my-skill", Some("refs/note.md")).unwrap();
        assert_eq!(ref_content, "ok-ref");

        // Invalid skill names rejected
        for bad in [
            "",
            "..",
            "../secret",
            "my/skill",
            "my\\skill",
            "MySkill",
            "a_b",
            "claude:my-skill",
        ] {
            assert!(
                read_builtin_skill(Some(&skills_root), bad).is_err(),
                "expected error for skill id {bad:?}"
            );
        }

        // Invalid relative file paths rejected
        for bad in [
            "../SKILL.md",
            "../../secret.txt",
            "/etc/passwd",
            "C:\\Windows\\win.ini",
            "refs\\note.md",
            "refs/../../secret.txt",
        ] {
            assert!(
                read_builtin_skill_file(Some(&skills_root), "my-skill", Some(bad)).is_err(),
                "expected error for file path {bad:?}"
            );
        }

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn api_registers_and_calls_read_skill_tool() {
        let repo_skills = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../skills");
        let api = Api::in_memory()
            .unwrap()
            .with_builtin_skills_dir(repo_skills);
        assert!(api.list_tools().iter().any(|t| t.name == "read_skill"));
        let res = api
            .call_tool(None, "read_skill", json!({ "name": "design-svg" }))
            .unwrap();
        assert!(
            res.get("text")
                .and_then(Value::as_str)
                .is_some_and(|t| t.contains("name: design-svg"))
        );
    }

    #[test]
    fn parse_frontmatter_handles_multiline_description() {
        let sample = "---\nname: demo\ndescription: >\n  First line\n  second line\n---\n# Hi";
        let (name, desc) = parse_frontmatter(sample);
        assert_eq!(name.as_deref(), Some("demo"));
        assert_eq!(desc.as_deref(), Some("First line second line"));
    }
}
