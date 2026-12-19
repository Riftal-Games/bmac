//! Which game versions run on this Mac, and the order versions are listed in.

use std::cmp::Ordering;

use crate::launch;
use crate::versiondb::RemoteVersion;

/// Game versions upstream supports on macOS arm64: 1.19.70 to 1.21.73.
///
/// Source: the requirements table in the mcpelauncher-manifest README (docs/PLAN.md facts table;
/// docs/upstream/client-cli.md, "Docs that differ from source"), confirmed by ADR-001
/// (docs/decisions/ADR-001-core-base.md).
///
/// Versions past this range run only through a launch recipe, so [`runs_on_this_mac`] also counts each version
/// the launch module has one for ([`launch::recipe_versions`]), such as 1.26.71.1, which loads a world on the
/// pinned engine (ADR-013, T-050, T-053).
pub const MACOS_ARM64: SupportedRange = SupportedRange {
    lowest: [1, 19, 70],
    highest: [1, 21, 73],
};

/// A range of game release lines, both ends included.
///
/// Each bound names a release line (`1.21.73`), so every build of that line (`1.21.73.01`) is inside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SupportedRange {
    lowest: [u32; 3],
    highest: [u32; 3],
}

impl SupportedRange {
    pub fn contains(&self, version: &VersionNumber) -> bool {
        let line = version.release_line();
        self.lowest <= line && line <= self.highest
    }
}

/// A game version name read as numbers, such as `1.21.72.01`.
///
/// Upstream's list mixes `1.21.72.01` and `1.21.80.3`, so names compare part by part as numbers, never as text:
/// `01` is 1 and `1.21.9` is older than `1.21.10`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct VersionNumber(Vec<u32>);

impl VersionNumber {
    /// `None` unless `name` is dot-separated decimal parts, each fitting in a `u32`.
    pub fn parse(name: &str) -> Option<Self> {
        name.split('.')
            .map(|part| {
                if part.is_empty() || !part.bytes().all(|byte| byte.is_ascii_digit()) {
                    return None;
                }
                part.parse().ok()
            })
            .collect::<Option<Vec<u32>>>()
            .map(Self)
    }

    /// The first three parts, with missing ones read as 0.
    fn release_line(&self) -> [u32; 3] {
        let mut line = [0; 3];
        for (slot, part) in line.iter_mut().zip(&self.0) {
            *slot = *part;
        }
        line
    }
}

/// Whether a game version of this name has a launch recipe or is inside [`MACOS_ARM64`]. A name that does not
/// parse is in neither.
///
/// Recipe versions match by exact name, as the launch looks them up: `1.26.71.01` is not `1.26.71.1`.
pub fn runs_on_this_mac(name: &str) -> bool {
    launch::recipe_versions().contains(&name)
        || VersionNumber::parse(name).is_some_and(|number| MACOS_ARM64.contains(&number))
}

/// Which versions to list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Selection {
    /// Releases that run on this Mac. Betas are left out: they need the Google account to be in the
    /// Play beta programme.
    ReleasesForThisMac,
    All,
}

/// Whether `version` is listed when the user asks for nothing more.
pub fn shown_by_default(version: &RemoteVersion) -> bool {
    version.runs_on_this_mac() && !version.beta()
}

/// Keeps the versions `selection` asks for and orders them newest first.
///
/// Names that do not parse go last, in the order they came in.
pub fn select(versions: Vec<RemoteVersion>, selection: Selection) -> Vec<RemoteVersion> {
    let mut selected: Vec<RemoteVersion> = match selection {
        Selection::ReleasesForThisMac => versions.into_iter().filter(shown_by_default).collect(),
        Selection::All => versions,
    };
    // A stable sort, so names that do not parse keep the order they came in.
    selected.sort_by(newest_first);
    selected
}

/// Newest first by name, then by version code. Names that do not parse sort after all others.
pub fn newest_first(a: &RemoteVersion, b: &RemoteVersion) -> Ordering {
    match (
        VersionNumber::parse(a.name()),
        VersionNumber::parse(b.name()),
    ) {
        (Some(a_number), Some(b_number)) => b_number
            .cmp(&a_number)
            .then_with(|| b.code().cmp(&a.code())),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn number(name: &str) -> VersionNumber {
        VersionNumber::parse(name).unwrap_or_else(|| panic!("{name:?} should parse"))
    }

    fn version(name: &str, code: u64, beta: bool) -> RemoteVersion {
        RemoteVersion::new(name, code, beta).unwrap()
    }

    fn names(versions: &[RemoteVersion]) -> Vec<&str> {
        versions.iter().map(RemoteVersion::name).collect()
    }

    #[test]
    fn two_digit_part_is_older_than_a_higher_one_digit_style_part() {
        assert!(number("1.21.72.01") < number("1.21.80.3"));
        assert!(number("1.21.80.3") > number("1.21.72.01"));
    }

    #[test]
    fn leading_zero_parts_compare_as_numbers() {
        assert_eq!(number("1.20.70.06"), number("1.20.70.6"));
        assert!(number("1.20.70.06") < number("1.20.70.10"));
        assert!(number("1.20.70.06") < number("1.21.72.01"));
    }

    #[test]
    fn parts_compare_as_numbers_not_text() {
        assert!(number("1.21.9") < number("1.21.10"));
        assert!(number("1.9.0.0") < number("1.10.0.0"));
    }

    #[test]
    fn lower_bound_line_is_inside_and_the_line_before_is_not() {
        assert!(runs_on_this_mac("1.19.70"));
        assert!(runs_on_this_mac("1.19.70.02"));
        assert!(!runs_on_this_mac("1.19.63.01"));
        assert!(!runs_on_this_mac("1.19.69.99"));
    }

    #[test]
    fn upper_bound_line_is_inside_and_the_line_after_is_not() {
        assert!(runs_on_this_mac("1.21.73"));
        assert!(runs_on_this_mac("1.21.73.01"));
        assert!(runs_on_this_mac("1.21.72.01"));
        assert!(!runs_on_this_mac("1.21.74.0"));
        assert!(!runs_on_this_mac("1.21.80.3"));
        assert!(!runs_on_this_mac("1.26.0.2"));
    }

    #[test]
    fn every_version_with_a_launch_recipe_runs_on_this_mac() {
        let versions = launch::recipe_versions();
        assert!(versions.contains(&"1.26.71.1"), "{versions:?}");
        for name in versions {
            assert!(runs_on_this_mac(name), "for {name:?}");
        }
    }

    #[test]
    fn release_outside_the_range_without_a_recipe_does_not_run_on_this_mac() {
        for name in [
            "1.26.0.2",
            "1.26.70.26",
            "1.26.71.2",
            "1.26.72.1",
            "1.26.80.1",
        ] {
            assert!(!runs_on_this_mac(name), "for {name:?}");
        }
    }

    #[test]
    fn recipe_version_matches_by_exact_name_as_the_launch_does() {
        assert!(runs_on_this_mac("1.26.71.1"));
        assert!(!runs_on_this_mac("1.26.71.01"));
        assert!(!runs_on_this_mac("1.26.71"));
    }

    #[test]
    fn default_selection_lists_the_recipe_version_first() {
        let mut versions = mixed_list();
        versions.push(version("1.26.71.1", 972607101, false));
        versions.push(version("1.26.0.2", 972600002, false));
        let selected = select(versions, Selection::ReleasesForThisMac);
        assert_eq!(
            names(&selected),
            ["1.26.71.1", "1.21.72.01", "1.21.71.01", "1.20.70.06"]
        );
    }

    #[test]
    fn beta_inside_the_range_runs_on_this_mac_but_is_not_shown_by_default() {
        let beta = version("1.21.70.20", 972107020, true);
        assert!(beta.runs_on_this_mac());
        assert!(!shown_by_default(&beta));
        assert!(shown_by_default(&version("1.21.70.03", 972107003, false)));
    }

    #[test]
    fn name_that_does_not_parse_is_not_a_number_and_does_not_run_on_this_mac() {
        for name in [
            "1.21.beta",
            "1.21.72-beta",
            "1..21",
            "1.21.",
            "v1.21.72",
            "1.21.99999999999",
        ] {
            assert_eq!(VersionNumber::parse(name), None, "for {name:?}");
            assert!(!runs_on_this_mac(name), "for {name:?}");
        }
        let version = version("1.21.beta", 972107020, false);
        assert!(!version.runs_on_this_mac());
        assert!(!shown_by_default(&version));
    }

    fn mixed_list() -> Vec<RemoteVersion> {
        vec![
            version("1.19.63.01", 971906301, false),
            version("1.20.70.06", 972007006, false),
            version("1.21.70.20", 972107020, true),
            version("1.21.72.01", 972107201, false),
            version("1.21.beta", 1, false),
            version("1.21.80.3", 972108003, false),
            version("1.21.80.20", 972108020, true),
            version("1.21.71.01", 972107101, false),
        ]
    }

    #[test]
    fn default_selection_keeps_releases_in_range_newest_first() {
        let selected = select(mixed_list(), Selection::ReleasesForThisMac);
        assert_eq!(names(&selected), ["1.21.72.01", "1.21.71.01", "1.20.70.06"]);
    }

    #[test]
    fn all_selection_keeps_everything_newest_first_with_unparsed_names_last() {
        let selected = select(mixed_list(), Selection::All);
        assert_eq!(
            names(&selected),
            [
                "1.21.80.20",
                "1.21.80.3",
                "1.21.72.01",
                "1.21.71.01",
                "1.21.70.20",
                "1.20.70.06",
                "1.19.63.01",
                "1.21.beta",
            ]
        );
    }

    #[test]
    fn equal_names_order_by_version_code_and_unparsed_names_keep_their_order() {
        let selected = select(
            vec![
                version("x.2", 5, false),
                version("1.21.70.6", 10, false),
                version("x.1", 6, false),
                version("1.21.70.06", 20, false),
            ],
            Selection::All,
        );
        assert_eq!(
            selected.iter().map(RemoteVersion::code).collect::<Vec<_>>(),
            [20, 10, 5, 6]
        );
    }

    #[test]
    fn empty_list_selects_nothing() {
        assert!(select(Vec::new(), Selection::ReleasesForThisMac).is_empty());
        assert!(select(Vec::new(), Selection::All).is_empty());
    }
}
