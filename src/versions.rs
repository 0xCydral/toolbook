//! Version string rules. Everything read from a registry or GitHub passes through here
//! before it is compared or printed, so a hostile reply cannot become a command.

/// Trim whitespace and one leading `v`.
pub fn normalize(raw: &str) -> String {
    let t = raw.trim();
    match t.strip_prefix('v') {
        Some(rest) => rest.to_string(),
        None => t.to_string(),
    }
}

/// `^[0-9A-Za-z][0-9A-Za-z.+_-]{0,63}$`, applied after normalization.
pub fn is_valid(s: &str) -> bool {
    if s.is_empty() || s.len() > 64 {
        return false;
    }
    let mut chars = s.chars();
    match chars.next() {
        Some(c) if c.is_ascii_alphanumeric() => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '+' | '_' | '-'))
}

/// Normalize and validate in one step. `None` means the reply is not a version string.
pub fn clean(raw: &str) -> Option<String> {
    let n = normalize(raw);
    if is_valid(&n) { Some(n) } else { None }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_normal_versions() {
        assert!(is_valid("1.0.0"));
        assert!(is_valid("0.2.2-rc.3"));
        assert!(is_valid("2026.10.26"));
        assert!(is_valid("1.2.3+build_7"));
    }

    #[test]
    fn trims_and_strips_one_v() {
        assert_eq!(normalize("  v1.2.3 \n"), "1.2.3");
        assert_eq!(normalize("vv1.2.3"), "v1.2.3");
        assert_eq!(normalize("1.2.3"), "1.2.3");
    }

    #[test]
    fn rejects_shell_metacharacters() {
        assert!(!is_valid("1.0.0; touch /tmp/toolbook-pwned"));
        assert!(!is_valid("1.0.0$(id)"));
        assert!(!is_valid("`id`"));
        assert!(!is_valid("-1.0.0"));
        assert!(!is_valid(""));
        assert!(!is_valid("1.0.0 && rm -rf /"));
    }

    #[test]
    fn rejects_too_long() {
        assert!(!is_valid(&"1".repeat(65)));
        assert!(is_valid(&"1".repeat(64)));
    }

    #[test]
    fn clean_hides_bad_replies() {
        assert_eq!(clean(" v0.19.0\n").as_deref(), Some("0.19.0"));
        assert_eq!(clean("1.0.0; touch /tmp/toolbook-pwned"), None);
    }
}
