//! Manifest types and validation. The manifest is trusted: its commands run through `sh -c`.

use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct Manifest {
    #[serde(default)]
    pub tool: Vec<Tool>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Tool {
    pub name: String,
    pub kind: String,
    #[serde(default)]
    pub package: Option<String>,
    #[serde(default)]
    pub repo: Option<String>,
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub installed: Option<String>,
    #[serde(default)]
    pub latest: Option<String>,
    #[serde(default)]
    pub update: Option<String>,
    #[serde(default)]
    pub check: Option<String>,
    #[serde(default)]
    pub hold: Option<String>,
    #[serde(default)]
    pub notes: Option<String>,
}

impl Tool {
    pub fn package(&self) -> &str {
        self.package.as_deref().unwrap_or("").trim()
    }

    pub fn repo(&self) -> &str {
        self.repo.as_deref().unwrap_or("").trim()
    }

    pub fn path(&self) -> &str {
        self.path.as_deref().unwrap_or("").trim()
    }

    /// A hold reason, if one is set and not empty.
    pub fn hold_reason(&self) -> Option<&str> {
        match self.hold.as_deref().map(str::trim) {
            Some(s) if !s.is_empty() => Some(s),
            _ => None,
        }
    }

    pub fn update_cmd(&self) -> Option<&str> {
        match self.update.as_deref().map(str::trim) {
            Some(s) if !s.is_empty() => Some(s),
            _ => None,
        }
    }

    pub fn check_cmd(&self) -> Option<&str> {
        match self.check.as_deref().map(str::trim) {
            Some(s) if !s.is_empty() => Some(s),
            _ => None,
        }
    }
}

pub fn load(path: &std::path::Path) -> Result<Manifest, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("cannot read manifest {}: {e}", path.display()))?;
    let manifest: Manifest =
        toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    validate(&manifest)?;
    Ok(manifest)
}

fn validate(m: &Manifest) -> Result<(), String> {
    let mut seen = std::collections::HashSet::new();
    for (i, t) in m.tool.iter().enumerate() {
        let label = if t.name.trim().is_empty() {
            format!("tool #{}", i + 1)
        } else {
            format!("tool \"{}\"", t.name)
        };
        if t.name.trim().is_empty() {
            return Err(format!("{label}: field name is empty"));
        }
        if !seen.insert(t.name.clone()) {
            return Err(format!("{label}: field name is not unique"));
        }
        if !crate::kinds::is_known_kind(&t.kind) {
            return Err(format!(
                "{label}: field kind is \"{}\", expected one of {}",
                t.kind,
                crate::kinds::KINDS.join(", ")
            ));
        }
        if crate::kinds::needs_package(&t.kind) && t.package().is_empty() {
            return Err(format!(
                "{label}: field package is required for kind {}",
                t.kind
            ));
        }
        if t.kind == "git" && t.path().is_empty() {
            return Err(format!("{label}: field path is required for kind git"));
        }
        if t.repo.is_none() {
            return Err(format!(
                "{label}: field repo is missing (use \"\" when the tool has no repository)"
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Result<Manifest, String> {
        let m: Manifest = toml::from_str(text).map_err(|e| e.to_string())?;
        validate(&m)?;
        Ok(m)
    }

    #[test]
    fn rejects_unknown_kind() {
        let err = parse(
            r#"
[[tool]]
name = "x"
kind = "pip"
repo = "a/b"
"#,
        )
        .unwrap_err();
        assert!(err.contains("field kind"), "{err}");
        assert!(err.contains("\"x\""), "{err}");
    }

    #[test]
    fn rejects_missing_package_and_path() {
        let err = parse(
            r#"
[[tool]]
name = "x"
kind = "npm"
repo = "a/b"
"#,
        )
        .unwrap_err();
        assert!(err.contains("field package"), "{err}");

        let err = parse(
            r#"
[[tool]]
name = "g"
kind = "git"
repo = "a/b"
"#,
        )
        .unwrap_err();
        assert!(err.contains("field path"), "{err}");
    }

    #[test]
    fn rejects_duplicate_names() {
        let err = parse(
            r#"
[[tool]]
name = "x"
kind = "custom"
repo = ""

[[tool]]
name = "x"
kind = "custom"
repo = ""
"#,
        )
        .unwrap_err();
        assert!(err.contains("not unique"), "{err}");
    }

    #[test]
    fn accepts_empty_repo() {
        let m = parse(
            r#"
[[tool]]
name = "boat"
kind = "custom"
repo = ""
"#,
        )
        .unwrap();
        assert_eq!(m.tool[0].repo(), "");
    }
}
