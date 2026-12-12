//! Odoo versions as branch names: `19.0` (stable) and `saas-18.2` (Odoo Online).

use std::fmt;
use std::str::FromStr;

/// An Odoo version, parsed once instead of compared as text.
///
/// Ordered by release: `17.0 < saas-17.2 < 18.0 < saas-18.2 < 19.0`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct OdooVersion {
    major: u32,
    minor: u32,
    saas: bool,
}

impl OdooVersion {
    pub fn major(self) -> u32 {
        self.major
    }

    pub fn is_saas(self) -> bool {
        self.saas
    }

    /// Whether Odoo publishes a branch of this name: stable ones end in `.0`,
    /// SaaS ones never do.
    pub fn is_release_branch(self) -> bool {
        self.saas == (self.minor > 0)
    }

    /// The version a database's `base` module records: "19.0.1.3" -> 19.0,
    /// "saas~19.2.1.3" -> saas-19.2.
    pub fn from_module_version(latest: &str) -> Option<Self> {
        let latest = latest.trim().replace("saas~", "saas-");
        let mut parts = latest.splitn(3, '.');
        format!("{}.{}", parts.next()?, parts.next()?).parse().ok()
    }

    /// The view type of lists: Odoo called them `tree` up to 17.0.
    pub fn list_view_type(self) -> &'static str {
        if (self.major, self.minor) <= (17, 0) {
            "tree"
        } else {
            "list"
        }
    }
}

/// The newest Odoo Online (SaaS) version among `versions`; names that are not
/// versions are skipped.
pub fn latest_saas(versions: &[String]) -> Option<&String> {
    versions
        .iter()
        .filter_map(|v| Some((v.parse::<OdooVersion>().ok()?, v)))
        .filter(|(parsed, _)| parsed.is_saas())
        .max_by_key(|(parsed, _)| *parsed)
        .map(|(_, v)| v)
}

impl FromStr for OdooVersion {
    type Err = anyhow::Error;

    fn from_str(text: &str) -> anyhow::Result<Self> {
        let (number, saas) = match text.strip_prefix("saas-") {
            Some(number) => (number, true),
            None => (text, false),
        };
        let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
        let parsed = number
            .split_once('.')
            .filter(|(major, minor)| digits(major) && digits(minor))
            .and_then(|(major, minor)| Some((major.parse().ok()?, minor.parse().ok()?)));
        let Some((major, minor)) = parsed else {
            anyhow::bail!("\"{text}\" is not an Odoo version (like 19.0 or saas-19.2).");
        };
        Ok(Self { major, minor, saas })
    }
}

impl fmt::Display for OdooVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.saas {
            f.write_str("saas-")?;
        }
        write!(f, "{}.{}", self.major, self.minor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_latest_saas_is_the_newest_online_version() {
        let list: Vec<String> = ["19.0", "saas-18.4", "master", "saas-19.2", "saas-19.1"]
            .map(String::from)
            .into();
        assert_eq!(latest_saas(&list).map(String::as_str), Some("saas-19.2"));
        assert_eq!(latest_saas(&["19.0".to_string()]), None);
    }

    fn v(text: &str) -> OdooVersion {
        text.parse().unwrap()
    }

    #[test]
    fn parses_branch_names_and_nothing_else() {
        for ok in ["17.0", "19.0", "saas-18.2"] {
            assert_eq!(v(ok).to_string(), ok);
        }
        for bad in [
            "",
            "19",
            "19.",
            "v19.0",
            "saas-19",
            "--upload-pack=x",
            "19.0;x",
            "../19.0",
            "19.0.1",
        ] {
            assert!(bad.parse::<OdooVersion>().is_err(), "{bad}");
        }
    }

    #[test]
    fn orders_by_release() {
        let mut list = [
            v("19.0"),
            v("saas-18.2"),
            v("17.0"),
            v("18.0"),
            v("saas-17.2"),
        ];
        list.sort();
        let names: Vec<String> = list.iter().map(ToString::to_string).collect();
        assert_eq!(names, ["17.0", "saas-17.2", "18.0", "saas-18.2", "19.0"]);
    }

    #[test]
    fn tells_saas_and_release_branches_apart() {
        assert!(v("saas-18.2").is_saas() && !v("18.0").is_saas());
        assert_eq!(v("saas-18.2").major(), 18);
        assert!(v("18.0").is_release_branch() && v("saas-18.2").is_release_branch());
        assert!(!v("18.1").is_release_branch() && !v("saas-18.0").is_release_branch());
    }

    #[test]
    fn lists_were_trees_up_to_17() {
        for (version, kind) in [
            ("16.0", "tree"),
            ("17.0", "tree"),
            ("saas-17.2", "list"),
            ("18.0", "list"),
            ("19.0", "list"),
        ] {
            assert_eq!(v(version).list_view_type(), kind, "{version}");
        }
    }
}
