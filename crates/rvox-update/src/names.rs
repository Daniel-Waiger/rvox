//! Which file names are accepted from a download and from the state file.
//!
//! The rules are those of Windows, on every system, so that a name can never lead out of
//! its folder.

/// Names in the program folder that belong to the user or to the updater, never to a version.
const KEPT: [&str; 2] = ["versions", "no-updates.txt"];

/// True when `name` is one plain file or folder name.
pub(crate) fn is_safe(name: &str) -> bool {
    if name.is_empty() || name.len() > 200 || name == "." || name == ".." {
        return false;
    }
    if name.chars().any(|c| c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')) {
        return false;
    }
    // Windows drops a dot or a space at the end of a name: "x." would mean "x".
    if name.ends_with('.') || name.ends_with(' ') {
        return false;
    }
    // Device names of Windows, with or without an extension.
    let stem = name.split('.').next().unwrap_or("").trim_end().to_ascii_lowercase();
    let device = matches!(stem.as_str(), "con" | "prn" | "aux" | "nul")
        || (stem.len() == 4 && (stem.starts_with("com") || stem.starts_with("lpt")) && stem.ends_with(|c: char| c.is_ascii_digit()));
    !device
}

/// True when `name` may be a file or folder of a version directly in the program folder.
pub(crate) fn is_safe_top(name: &str) -> bool {
    is_safe(name) && !KEPT.iter().any(|k| k.eq_ignore_ascii_case(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_names_only() {
        for good in ["rvox.exe", "manual", "START HERE.txt", "THIRD-PARTY-LICENSES.txt", "a.b.c", "console.txt", "com10"] {
            assert!(is_safe(good), "{good}");
        }
        for bad in ["", ".", "..", "a/b", "a\\b", "C:", "a:stream", "x*", "x?", "x|", "<", "a\nb", "a\0", "end.", "end ", "CON", "nul.txt", "Com1", "LPT9.log"] {
            assert!(!is_safe(bad), "{bad:?}");
        }
        assert!(!is_safe(&"x".repeat(201)));
        for kept in ["versions", "Versions", "no-updates.txt", "NO-UPDATES.TXT"] {
            assert!(!is_safe_top(kept), "{kept}");
        }
        assert!(is_safe_top("manual"));
    }
}
