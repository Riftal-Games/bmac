//! What each game version needs beyond the engine and its own folder, and how [`verify`] checks that those files
//! are the builds the recipe was tested with.
//!
//! The expected size and sha256 of each file are compiled in.

use std::ffi::OsString;
use std::fmt;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use super::{LAUNCH_FILES_DIR, LaunchError, SUBSTITUTES_DIR};

/// Debug builds only: a file of `<sha256>  <path under the data folder>` lines, as `shasum -a 256` prints them,
/// that replaces the expected hash of each file it names. CLI tests point it at hashes of their fixture files.
pub const LAUNCH_HASHES_ENV: &str = "BMAC_LAUNCH_HASHES";

const ALLOW_OVERRIDE: bool = cfg!(debug_assertions);

/// docs/upstream/latest-release.md, "The MoltenVK set".
pub(super) const LIBEGL_SHA256: &str =
    "790a45539be9f94f27b9e145e1d73c00c69a8eeab65ccfc8b53a229a7af8010e";
/// docs/upstream/latest-release.md, "The MoltenVK set".
pub(super) const LIBGLESV2_SHA256: &str =
    "0450910c3570d2118a6de0cf24f247c215e1813be978fc0a367c0766149b0b92";
/// docs/upstream/latest-release.md, "The MoltenVK set".
pub(super) const LIBMOLTENVK_SHA256: &str =
    "6979d03daad0474786d7601c835db2d6830dc50b47df9fdbce61acbabae60487";
/// docs/upstream/latest-release.md, "The MoltenVK set".
pub(super) const MOLTENVK_ICD_SHA256: &str =
    "578ff08cd0d8734619357541771a5abc9c3470ca300030219a971a9e9dbbe466";
/// PlayFab 1.9.5's `bin/arm64-v8a/libPlayFabMultiplayer.so`: docs/upstream/latest-release-run.md, "Downloads". 1.9.0
/// lacks exports 1.26.71.1 calls and crashes it without a clear error (ADR-011), hence a hash, not a presence check.
pub(super) const PLAYFAB_SHA256: &str =
    "09265e74a9bff1b1b832a7c7f8338edc8951864ba4aa04e4b3fb5ba70e3c55ab";
/// The `libmcpelauncher-updates.so` asset of Riftal-Games/mcpelauncher-updates release `bmac-1`:
/// docs/upstream/compat-mod.md, "Release `bmac-1`". A rebuild from source gives the same bytes, so any other hash is
/// another build, such as S-11's copy.
pub(super) const COMPAT_MOD_SHA256: &str =
    "e86e24c3118686da3c41cb2bfc9994ddfdb3076252d97274dd189ec3c3b3420b";
/// 1.26.0.2's `lib/arm64-v8a/libmaesdk.so`: docs/upstream/latest-release-run.md, "Downloads".
pub(super) const LIBMAESDK_1_26_0_2_SHA256: &str =
    "2f0c734b3596758303b5bc884c02cc85b659ac97a173470b4add83a757291c87";

/// Sizes in bytes, from the same rows as the hashes: a file of another size is another build, found without hashing
/// it. docs/upstream/latest-release.md, "The MoltenVK set".
pub(super) const LIBEGL_SIZE: u64 = 239_664;
pub(super) const LIBGLESV2_SIZE: u64 = 15_264_800;
pub(super) const LIBMOLTENVK_SIZE: u64 = 10_646_416;
pub(super) const MOLTENVK_ICD_SIZE: u64 = 179;
/// docs/upstream/compat-mod.md, "Release `bmac-1`".
pub(super) const COMPAT_MOD_SIZE: u64 = 1_002_672;
/// docs/decisions/ADR-015-launch-files-delivery.md, the table of files in use.
pub(super) const PLAYFAB_SIZE: u64 = 37_265_208;
/// docs/decisions/ADR-015-launch-files-delivery.md, the table of files in use.
pub(super) const LIBMAESDK_1_26_0_2_SIZE: u64 = 6_621_376;

/// What a launch file is for. Refusals name a file by its role and file name, never by its path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// The OpenGL ES stack, ANGLE on Vulkan over MoltenVK.
    Graphics,
    /// bmac's build of mcpelauncher-updates, from its Riftal-Games release.
    CompatibilityMod,
    /// Microsoft's PlayFab multiplayer library, which the mod preloads.
    PlayFab,
    /// Another version's `libmaesdk.so`, which stands in for the game's own.
    Libmaesdk { from: &'static str },
}

impl fmt::Display for Role {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Graphics => f.write_str("graphics"),
            Self::CompatibilityMod => f.write_str("compatibility mod"),
            Self::PlayFab => f.write_str("PlayFab"),
            Self::Libmaesdk { from } => write!(f, "libmaesdk from {from}"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Expect {
    /// `hex` is lowercase. `size`, when known, is compared before the file is read.
    Sha256 { hex: String, size: Option<u64> },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Location {
    /// Under [`LAUNCH_FILES_DIR`].
    LaunchFiles(&'static str),
    /// Another version's library, kept under [`SUBSTITUTES_DIR`] as `<version>/<library>` and linked into the run
    /// folder in place of the game's own. [`crate::launch_files`] reads it out of Google Play's delivery of
    /// `version_code`.
    Substitute {
        version: &'static str,
        version_code: u64,
        library: &'static str,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct LaunchFile {
    pub(super) role: Role,
    pub(super) location: Location,
    pub(super) expect: Expect,
}

impl LaunchFile {
    /// The path under the data folder.
    pub(super) fn relative(&self) -> PathBuf {
        match self.location {
            Location::LaunchFiles(file) => Path::new(LAUNCH_FILES_DIR).join(file),
            Location::Substitute {
                version, library, ..
            } => Path::new(LAUNCH_FILES_DIR)
                .join(SUBSTITUTES_DIR)
                .join(version)
                .join(library),
        }
    }

    fn name(&self) -> &'static str {
        match self.location {
            Location::LaunchFiles(file) => file.rsplit('/').next().unwrap_or(file),
            Location::Substitute { library, .. } => library,
        }
    }
}

/// How one game version starts beyond the common arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Recipe {
    pub(super) version: &'static str,
    pub(super) files: Vec<LaunchFile>,
}

impl Recipe {
    /// The libraries the run folder links to another version's copy: (file name, path).
    pub(super) fn substitutes(&self, data_dir: &Path) -> Vec<(String, PathBuf)> {
        self.files
            .iter()
            .filter_map(|file| match file.location {
                Location::Substitute { library, .. } => {
                    Some((library.to_owned(), data_dir.join(file.relative())))
                }
                Location::LaunchFiles(_) => None,
            })
            .collect()
    }
}

fn kept(role: Role, file: &'static str, expect: Expect) -> LaunchFile {
    LaunchFile {
        role,
        location: Location::LaunchFiles(file),
        expect,
    }
}

fn sha(hex: &str, size: u64) -> Expect {
    Expect::Sha256 {
        hex: hex.to_owned(),
        size: Some(size),
    }
}

/// The recipes compiled into bmac.
pub(super) fn builtin() -> Vec<Recipe> {
    vec![Recipe {
        version: "1.26.71.1",
        files: vec![
            kept(
                Role::Graphics,
                "mvk-angle/libEGL.dylib",
                sha(LIBEGL_SHA256, LIBEGL_SIZE),
            ),
            kept(
                Role::Graphics,
                "mvk-angle/libGLESv2.dylib",
                sha(LIBGLESV2_SHA256, LIBGLESV2_SIZE),
            ),
            kept(
                Role::Graphics,
                "mvk-angle/libMoltenVK.dylib",
                sha(LIBMOLTENVK_SHA256, LIBMOLTENVK_SIZE),
            ),
            kept(
                Role::Graphics,
                "mvk-angle/MoltenVK_icd.json",
                sha(MOLTENVK_ICD_SHA256, MOLTENVK_ICD_SIZE),
            ),
            kept(
                Role::CompatibilityMod,
                "mods/libmcpelauncher-updates.so",
                sha(COMPAT_MOD_SHA256, COMPAT_MOD_SIZE),
            ),
            kept(
                Role::PlayFab,
                "mods/patches/libPlayFabMultiplayer.so",
                sha(PLAYFAB_SHA256, PLAYFAB_SIZE),
            ),
            // 1.26.71.1's own libmaesdk.so leaves imports for PairIP to fill, so it cannot load under the core;
            // 1.26.0.2's declares them all (ADR-013 decision 1).
            LaunchFile {
                role: Role::Libmaesdk { from: "1.26.0.2" },
                location: Location::Substitute {
                    version: "1.26.0.2",
                    // docs/upstream/latest-release.md, "What the public source does", step 5: upstream's mod asks
                    // Google Play for this version code's delivery to read the same library.
                    version_code: 972_600_002,
                    library: "libmaesdk.so",
                },
                expect: sha(LIBMAESDK_1_26_0_2_SHA256, LIBMAESDK_1_26_0_2_SIZE),
            },
        ],
    }]
}

/// The game versions [`builtin`] has a recipe for, by the exact name the launch looks them up by.
pub fn versions() -> Vec<&'static str> {
    builtin().iter().map(|recipe| recipe.version).collect()
}

/// [`builtin`], with `$BMAC_LAUNCH_HASHES` applied in a debug build.
pub(super) fn for_this_build() -> Result<Vec<Recipe>, LaunchError> {
    recipes_from(std::env::var_os(LAUNCH_HASHES_ENV), ALLOW_OVERRIDE)
}

pub(super) fn recipes_from(
    override_file: Option<OsString>,
    allow_override: bool,
) -> Result<Vec<Recipe>, LaunchError> {
    let recipes = builtin();
    let Some(file) = override_file.filter(|file| allow_override && !file.is_empty()) else {
        return Ok(recipes);
    };
    let file = PathBuf::from(file);
    let bad = |reason: String| LaunchError::BadHashOverride { reason };
    if !file.is_absolute() {
        return Err(bad("the path must be absolute".to_owned()));
    }
    let text = fs::read_to_string(&file).map_err(|error| bad(error.to_string()))?;
    with_hashes(recipes, &text).map_err(bad)
}

/// `recipes` with the expected hash of each file `text` names replaced, and its size left unchecked, as `shasum`
/// lines carry none. `text` holds `shasum -a 256` lines; a line that names a file no recipe checks by hash is an
/// error.
pub(super) fn with_hashes(mut recipes: Vec<Recipe>, text: &str) -> Result<Vec<Recipe>, String> {
    for line in text.lines().filter(|line| !line.trim().is_empty()) {
        let (hex, relative) = line
            .split_once("  ")
            .ok_or_else(|| format!("{line:?} is not \"<sha256>  <path>\""))?;
        if hex.len() != 64 || !hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
            return Err(format!("{hex:?} is not a lowercase sha256"));
        }
        let mut found = false;
        for file in recipes.iter_mut().flat_map(|recipe| &mut recipe.files) {
            if file.relative() == Path::new(relative) {
                file.expect = Expect::Sha256 {
                    hex: hex.to_owned(),
                    size: None,
                };
                found = true;
            }
        }
        if !found {
            return Err(format!("no recipe checks {relative} by hash"));
        }
    }
    Ok(recipes)
}

/// A file under [`LAUNCH_FILES_DIR`], outside [`SUBSTITUTES_DIR`], that a recipe checks by hash: what a fetch must
/// place there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HashedFile {
    pub role: Role,
    /// The path under [`LAUNCH_FILES_DIR`], `/`-separated.
    pub file: &'static str,
    /// Lowercase hex.
    pub sha256: String,
    /// `None` when `$BMAC_LAUNCH_HASHES` replaced the hash, as its lines carry no size.
    pub size: Option<u64>,
}

/// Every file under [`LAUNCH_FILES_DIR`], outside [`SUBSTITUTES_DIR`], that `recipes` check by hash, once per
/// recipe naming it. Recipes may disagree on a file's build; [`crate::launch_files`] refuses to fetch such a file.
pub(super) fn hashed_launch_files(recipes: &[Recipe]) -> Vec<HashedFile> {
    recipes
        .iter()
        .flat_map(|recipe| &recipe.files)
        .filter_map(|file| match (&file.location, &file.expect) {
            (Location::LaunchFiles(path), Expect::Sha256 { hex, size }) => Some(HashedFile {
                role: file.role,
                file: path,
                sha256: hex.clone(),
                size: *size,
            }),
            _ => None,
        })
        .collect()
}

/// A library a recipe takes from another version: what a fetch reads out of that version's Google Play delivery.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubstituteFile {
    pub role: Role,
    /// The version it comes from, as the version list names it.
    pub version: &'static str,
    /// Google Play's version code for [`SubstituteFile::version`].
    pub version_code: u64,
    /// The library's file name, as in the game's `lib/<abi>/`.
    pub library: &'static str,
    /// Lowercase hex.
    pub sha256: String,
    /// `None` when `$BMAC_LAUNCH_HASHES` replaced the hash, as its lines carry no size.
    pub size: Option<u64>,
}

impl SubstituteFile {
    /// The path under [`LAUNCH_FILES_DIR`], `/`-separated.
    pub fn file(&self) -> String {
        format!("{SUBSTITUTES_DIR}/{}/{}", self.version, self.library)
    }
}

/// Every substitute library `recipes` take, once per recipe naming it.
pub(super) fn substitute_files(recipes: &[Recipe]) -> Vec<SubstituteFile> {
    recipes
        .iter()
        .flat_map(|recipe| &recipe.files)
        .filter_map(|file| match (&file.location, &file.expect) {
            (
                Location::Substitute {
                    version,
                    version_code,
                    library,
                },
                Expect::Sha256 { hex, size },
            ) => Some(SubstituteFile {
                role: file.role,
                version,
                version_code: *version_code,
                library,
                sha256: hex.clone(),
                size: *size,
            }),
            _ => None,
        })
        .collect()
}

/// Refuses the first file of `recipe` that is missing, then the first that is not the expected build. Every file
/// is looked for before any is read, so a missing file is reported without hashing the others.
pub(super) fn verify(data_dir: &Path, recipe: &Recipe) -> Result<(), LaunchError> {
    for file in &recipe.files {
        if !data_dir.join(file.relative()).is_file() {
            return Err(LaunchError::MissingFile {
                role: file.role,
                file: file.name(),
            });
        }
    }
    for file in &recipe.files {
        let path = data_dir.join(file.relative());
        let unreadable = |source| LaunchError::UnreadableFile {
            role: file.role,
            file: file.name(),
            source,
        };
        let Expect::Sha256 { hex, size } = &file.expect;
        let size_matches = match size {
            Some(size) => fs::metadata(&path).map_err(unreadable)?.len() == *size,
            None => true,
        };
        let expected = size_matches && sha256_hex(&path).map_err(unreadable)? == *hex;
        if !expected {
            return Err(LaunchError::WrongBuild {
                role: file.role,
                file: file.name(),
            });
        }
    }
    Ok(())
}

pub(crate) fn sha256_hex(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; 64 * 1024];
    loop {
        match file.read(&mut buffer)? {
            0 => break,
            read => hasher.update(&buffer[..read]),
        }
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}
