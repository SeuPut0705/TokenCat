//! Release versions: `v<semver>` tags compared by SemVer 2.0 precedence.
//!
//! Parsing is as lenient as the v0.x apps (`AppVersion` in Swift/C#): a leading `v`/`V` is dropped and missing
//! minor/patch parts count as 0, so `v0.26` equals `0.26.0`. Unlike v0.x, a prerelease (`2.0.0-alpha.1`) is kept
//! and sorts before its release, and build metadata (`+…`) is ignored as SemVer requires.

use std::cmp::Ordering;
use std::fmt;

/// One prerelease identifier: numeric identifiers sort numerically and before alphanumeric ones.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Ident {
    Numeric(u64),
    Alpha(String),
}

impl Ord for Ident {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self, other) {
            (Ident::Numeric(a), Ident::Numeric(b)) => a.cmp(b),
            (Ident::Numeric(_), Ident::Alpha(_)) => Ordering::Less,
            (Ident::Alpha(_), Ident::Numeric(_)) => Ordering::Greater,
            (Ident::Alpha(a), Ident::Alpha(b)) => a.cmp(b),
        }
    }
}

impl PartialOrd for Ident {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// A parsed release version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pre: Vec<Ident>,
}

impl Version {
    /// Parses `"v2.0.0"`, `"2.0.0-alpha.1"`, `"0.26"` or `"1.2.3+build"`; `None` for anything else.
    pub fn parse(text: &str) -> Option<Version> {
        let text = text.trim();
        let text = text
            .strip_prefix('v')
            .or_else(|| text.strip_prefix('V'))
            .unwrap_or(text);
        let text = text.split_once('+').map_or(text, |(core, _)| core);
        let (core, pre) = match text.split_once('-') {
            Some((core, pre)) => (core, Some(pre)),
            None => (text, None),
        };
        let mut parts = [0u64; 3];
        for (i, part) in core.split('.').enumerate() {
            if i == 3 || part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            parts[i] = part.parse().ok()?;
        }
        let pre = match pre {
            None => Vec::new(),
            Some(pre) => pre
                .split('.')
                .map(|id| {
                    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                    {
                        None
                    } else if id.bytes().all(|b| b.is_ascii_digit()) {
                        id.parse().ok().map(Ident::Numeric)
                    } else {
                        Some(Ident::Alpha(id.to_owned()))
                    }
                })
                .collect::<Option<Vec<_>>>()?,
        };
        Some(Version {
            major: parts[0],
            minor: parts[1],
            patch: parts[2],
            pre,
        })
    }

    pub fn is_prerelease(&self) -> bool {
        !self.pre.is_empty()
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(|| match (self.pre.is_empty(), other.pre.is_empty()) {
                (true, true) => Ordering::Equal,
                (true, false) => Ordering::Greater,
                (false, true) => Ordering::Less,
                (false, false) => self.pre.cmp(&other.pre),
            })
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)?;
        for (i, id) in self.pre.iter().enumerate() {
            f.write_str(if i == 0 { "-" } else { "." })?;
            match id {
                Ident::Numeric(n) => write!(f, "{n}")?,
                Ident::Alpha(s) => f.write_str(s)?,
            }
        }
        Ok(())
    }
}

/// True when `latest` is strictly newer than `current`. Unparseable versions are never newer.
pub fn is_newer(latest: &str, current: &str) -> bool {
    match (Version::parse(latest), Version::parse(current)) {
        (Some(latest), Some(current)) => latest > current,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(text: &str) -> Version {
        Version::parse(text).unwrap()
    }

    #[test]
    fn v0_to_v2_is_an_upgrade() {
        assert!(is_newer("v2.0.0", "0.26.0"));
        assert!(is_newer("2.0.0", "v0.26.0"));
        assert!(!is_newer("v0.26.0", "2.0.0"));
        assert!(v("0.26.0") > v("0.9.1"), "numeric, not lexicographic");
    }

    #[test]
    fn equal_and_older_are_not_newer() {
        assert!(!is_newer("v0.26.0", "0.26.0"));
        assert!(!is_newer("0.26", "0.26.0"), "missing parts count as 0");
        assert_eq!(v("0.26"), v("0.26.0"));
        assert!(!is_newer("0.25.9", "0.26.0"));
        assert!(
            !is_newer("2.0.0+build.7", "2.0.0"),
            "build metadata is ignored"
        );
    }

    #[test]
    fn prereleases_sort_before_their_release() {
        assert!(v("2.0.0-alpha.1") < v("2.0.0"));
        assert!(v("2.0.0-alpha.1") > v("0.26.0"));
        assert!(v("2.0.0-alpha.1") < v("2.0.0-alpha.2"));
        assert!(
            v("2.0.0-alpha.2") < v("2.0.0-alpha.10"),
            "numeric identifiers compare numerically"
        );
        assert!(v("2.0.0-alpha") < v("2.0.0-alpha.1"));
        assert!(v("2.0.0-alpha.1") < v("2.0.0-beta"));
        assert!(
            v("2.0.0-1") < v("2.0.0-alpha"),
            "numeric sorts before alphanumeric"
        );
        assert!(is_newer("2.0.0", "2.0.0-alpha.1"));
        assert!(v("2.0.0-alpha.1").is_prerelease());
        assert_eq!(v("v2.0.0-alpha.1").to_string(), "2.0.0-alpha.1");
    }

    #[test]
    fn garbage_is_rejected() {
        for bad in [
            "",
            "v",
            "x1.2",
            "1..2",
            "1.2.3.4",
            "1.2.-3",
            "1.2.3-",
            "1.2.3-a..b",
            "latest",
        ] {
            assert!(Version::parse(bad).is_none(), "{bad:?}");
        }
        assert!(!is_newer("garbage", "0.1.0"));
    }
}
