//! The launch files of one game version, both kinds: the archives of the sources table and the substitute libraries.
//! [`install::make_ready`] asks which are [`Missing`], counts them in the download's plan, and fetches them.
//!
//! Each is named in events by its source id: `playfab`, `graphics`, `mod` or `libmaesdk`.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

#[cfg(debug_assertions)]
use super::overridden;
use super::{Archive, Event, FetchError, Sources, fetch_archive, needed, substitutes};
use crate::endpoints::Google;
use crate::google::play::delivery::Plan;
use crate::http::Http;
use crate::install;
use crate::keychain::TokenStore;
use crate::launch::{self, HashedFile, LAUNCH_FILES_DIR, Role, SubstituteFile};

/// What a version's launch recipe needs under [`LAUNCH_FILES_DIR`], and where each file comes from. Empty for a version
/// without a recipe.
#[derive(Debug, Clone)]
pub struct LaunchFiles {
    sources: Sources,
    substitutes: Vec<SubstituteFile>,
}

impl LaunchFiles {
    /// The launch files of the version `name`, looked up by that exact name in [`launch::recipe_versions`], with the
    /// debug-only overrides applied. The sources table and the recipes' files carry no version, so this is every
    /// recipe's files; a test holds that to the one recipe there is.
    pub fn for_version(name: &str) -> Result<Self, FetchError> {
        if !launch::recipe_versions().contains(&name) {
            return Ok(Self {
                sources: Sources {
                    archives: Vec::new(),
                    allowed_hosts: Vec::new(),
                    http_origins: Vec::new(),
                },
                substitutes: Vec::new(),
            });
        }
        Self::new(Sources::for_this_build()?, launch::substitute_files()?)
    }

    /// Debug builds only, for tests: the files of `archives`, which may be served over plain http as with
    /// `$BMAC_LAUNCH_SOURCES` and must be among `hashed`, and the libraries `substitutes`.
    #[cfg(debug_assertions)]
    #[doc(hidden)]
    pub fn from_parts(
        archives: Vec<Archive>,
        hashed: &[HashedFile],
        substitutes: Vec<SubstituteFile>,
    ) -> Result<Self, FetchError> {
        Self::new(overridden(archives, hashed)?, substitutes)
    }

    fn new(sources: Sources, substitutes: Vec<SubstituteFile>) -> Result<Self, FetchError> {
        substitutes::check_conflicts(&substitutes)?;
        Ok(Self {
            sources,
            substitutes,
        })
    }

    /// What is missing or not the expected build under `<data_dir>/launch-files`. Asks no server. Where a folder set
    /// is whole, removes what a killed run left at its temp path.
    pub(crate) fn missing(&self, data_dir: &Path) -> Missing<'_> {
        let launch_files = data_dir.join(LAUNCH_FILES_DIR);
        let archives = self
            .sources
            .archives
            .iter()
            .filter(|(archive, files)| !needed(&launch_files, archive, files).is_empty())
            .map(|(archive, files)| (archive, files.as_slice()))
            .collect();
        Missing {
            data_dir: data_dir.to_path_buf(),
            sources: &self.sources,
            substitutes: substitutes::missing(&launch_files, &self.substitutes),
            archives,
        }
    }
}

/// The launch files a download still has to fetch.
pub(crate) struct Missing<'a> {
    data_dir: PathBuf,
    sources: &'a Sources,
    substitutes: Vec<&'a SubstituteFile>,
    archives: Vec<(&'a Archive, &'a [HashedFile])>,
}

impl Missing<'_> {
    pub(crate) fn is_empty(&self) -> bool {
        self.count() == 0
    }

    /// An archive counts as one file, however many launch files it yields.
    pub(crate) fn count(&self) -> usize {
        self.substitutes.len() + self.archives.len()
    }

    /// The bytes to fetch: an archive at its own size, a substitute at its recipe's.
    pub(crate) fn total(&self) -> u64 {
        let substitutes = self.substitutes.iter().map(|file| expected_size(file));
        let archives = self.archives.iter().map(|(archive, _)| archive.size);
        substitutes
            .chain(archives)
            .fold(0, |total, size| total.saturating_add(size))
    }

    /// Refuses a folder a missing substitute goes in that is a symbolic link, as [`Missing::plan`] does first.
    pub(crate) fn check_folders(&self) -> Result<(), FetchError> {
        let launch_files = self.data_dir.join(LAUNCH_FILES_DIR);
        self.substitutes
            .iter()
            .try_for_each(|file| substitutes::check_folders(&launch_files, file))
    }

    /// Google Play's delivery for each missing substitute, in order, for [`Missing::fetch`]. Asks nothing when none
    /// is missing. Never accepts Google's terms.
    pub(crate) fn plan(
        &self,
        http: &Http,
        google: &Google,
        store: &dyn TokenStore,
    ) -> Result<Vec<Plan>, FetchError> {
        let launch_files = self.data_dir.join(LAUNCH_FILES_DIR);
        self.substitutes
            .iter()
            .map(|file| substitutes::plan(http, google, store, &launch_files, file))
            .collect()
    }

    /// Fetches the substitutes out of their `plans`, which expire, then the archives. Stops at the first that fails,
    /// leaving those before it in place.
    pub(crate) fn fetch(
        &self,
        http: &Http,
        plans: &[Plan],
        on_event: &mut dyn FnMut(install::Event<'_>),
        cancel: &AtomicBool,
    ) -> Result<(), FetchError> {
        let launch_files = self.data_dir.join(LAUNCH_FILES_DIR);
        for (file, plan) in self.substitutes.iter().zip(plans) {
            let id = source_id(file.role);
            start(id, expected_size(file), on_event);
            let mut progress = named(id, on_event);
            substitutes::fetch_planned(http, plan, &launch_files, file, &mut progress, cancel)?;
        }
        for (archive, files) in &self.archives {
            let id = files.first().map_or("", |file| source_id(file.role));
            start(id, archive.size, on_event);
            let mut progress = named(id, on_event);
            fetch_archive(
                http,
                &self.data_dir,
                self.sources,
                archive,
                files,
                &mut progress,
                cancel,
            )?;
        }
        Ok(())
    }
}

/// The recipe's size, unknown only when a debug build's `$BMAC_LAUNCH_HASHES` replaced the hash.
fn expected_size(file: &SubstituteFile) -> u64 {
    file.size.unwrap_or(0)
}

fn start(id: &str, size: u64, on_event: &mut dyn FnMut(install::Event<'_>)) {
    on_event(install::Event::File {
        name: id,
        size,
        no_digest: None,
    });
}

/// Passes a fetch's progress on under the source id `id`.
fn named<'e>(
    id: &'e str,
    on_event: &'e mut dyn FnMut(install::Event<'_>),
) -> impl FnMut(Event<'_>) + 'e {
    move |Event::Progress { done, size, .. }| {
        on_event(install::Event::Progress {
            name: id,
            done,
            size,
        });
    }
}

/// The name events give the source of a role's files. A recipe takes each role's files from one source.
fn source_id(role: Role) -> &'static str {
    match role {
        Role::PlayFab => "playfab",
        Role::Graphics => "graphics",
        Role::CompatibilityMod => "mod",
        Role::Libmaesdk { .. } => "libmaesdk",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_version_without_a_recipe_needs_no_launch_files() {
        for name in ["1.21.72.01", "1.26.71", "1.26.71.1 ", ""] {
            let launch_files = LaunchFiles::for_version(name).unwrap();
            let missing = launch_files.missing(Path::new("/nonexistent"));
            assert!(missing.is_empty(), "{name:?}");
            assert_eq!(missing.total(), 0, "{name:?}");
        }
    }

    /// `for_version` hands out every recipe's files, which is right only while there is one recipe.
    #[test]
    fn there_is_one_recipe() {
        assert_eq!(launch::recipe_versions(), ["1.26.71.1"]);
    }

    #[test]
    fn the_recipe_versions_files_all_have_a_source_and_are_counted_at_their_download_sizes() {
        let launch_files = LaunchFiles::for_version("1.26.71.1").unwrap();
        let sourced: Vec<&str> = launch_files
            .sources
            .archives
            .iter()
            .flat_map(|(_, files)| files)
            .map(|file| file.file)
            .collect();
        for file in launch::hashed_launch_files().unwrap() {
            assert!(sourced.contains(&file.file), "{} has no source", file.file);
        }

        let missing = launch_files.missing(Path::new("/nonexistent"));
        let ids: Vec<&str> = missing
            .archives
            .iter()
            .map(|(_, files)| source_id(files[0].role))
            .collect();
        assert_eq!(ids, ["playfab", "graphics", "mod"]);
        assert_eq!(source_id(missing.substitutes[0].role), "libmaesdk");
        assert_eq!(missing.count(), 4);
        // PlayFab's zip, mvk-angle.zip and the mod, then 1.26.0.2's libmaesdk.so: ADR-015 and ADR-016.
        assert_eq!(
            missing.total(),
            20_552_544 + 9_464_213 + 1_002_672 + 6_621_376
        );
    }
}
