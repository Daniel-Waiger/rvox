//! Version numbers of the program: three numbers, `major.minor.patch`.

use std::fmt;
use std::str::FromStr;

/// A version of the program, such as 0.1.1. Versions are ordered number by number:
/// 0.2.0 is above 0.1.9, and 0.1.10 is above 0.1.9.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Version {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
}

impl Version {
    pub const fn new(major: u32, minor: u32, patch: u32) -> Self {
        Self { major, minor, patch }
    }

    /// Read `"0.1.1"` or `"v0.1.1"`. Any other text gives `None`: two or four numbers,
    /// letters, signs, spaces and suffixes such as `-beta`.
    pub fn parse(text: &str) -> Option<Version> {
        let t = text.strip_prefix('v').unwrap_or(text);
        let mut parts = t.split('.');
        let mut number = || {
            let p = parts.next()?;
            if p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            p.parse::<u32>().ok()
        };
        let v = Version::new(number()?, number()?, number()?);
        parts.next().is_none().then_some(v)
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

impl FromStr for Version {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        Version::parse(s).ok_or_else(|| format!("not a version number: {s:?}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_and_show() {
        assert_eq!(Version::parse("0.1.1"), Some(Version::new(0, 1, 1)));
        assert_eq!(Version::parse("v12.0.3"), Some(Version::new(12, 0, 3)));
        assert_eq!(Version::new(1, 2, 3).to_string(), "1.2.3");
        assert_eq!("v0.2.0".parse::<Version>(), Ok(Version::new(0, 2, 0)));
        for bad in ["", "v", "1", "1.2", "1.2.3.4", "1.2.x", "1.2.3-beta", " 1.2.3", "1.2.3 ", "+1.2.3", "1..3", "vv1.2.3", "V1.2.3", "99999999999.0.0"] {
            assert_eq!(Version::parse(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn order_is_by_number() {
        let v = |s| Version::parse(s).unwrap();
        assert!(v("0.2.0") > v("0.1.9"));
        assert!(v("0.1.10") > v("0.1.9"));
        assert!(v("1.0.0") > v("0.99.99"));
        assert_eq!(v("v0.1.1"), v("0.1.1"));
    }
}
