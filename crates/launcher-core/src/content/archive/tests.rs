use std::collections::BTreeMap;
use std::io::Cursor;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::thread;

use zip::ZipWriter;
use zip::write::SimpleFileOptions;

use super::*;
use crate::apk::extract::NameProblem;
use crate::content::fixture::{
    Entry, LEVEL_DAT, Patch, pack_zip, patch_entry, world_zip, zip, zip_entries,
};
use crate::content::tests::{PROFILE, data_with_profiles};

const S_IFIFO: u32 = 0o010_000;

/// A data folder with the profile `p2`, and archives to unpack for it.
struct Setup {
    data: PathBuf,
}

impl Setup {
    fn new(test: &str) -> Self {
        Self {
            data: data_with_profiles(&format!("archive-{test}")),
        }
    }

    fn file(&self, bytes: &[u8]) -> PathBuf {
        let file = self.data.join("picked.mcworld");
        fs::write(&file, bytes).unwrap();
        file
    }

    fn unpack(&self, bytes: &[u8]) -> Result<Unpacked, ArchiveError> {
        self.unpack_within(bytes, &Limits::default())
    }

    fn unpack_within(&self, bytes: &[u8], limits: &Limits) -> Result<Unpacked, ArchiveError> {
        unpack(&self.data, PROFILE, &self.file(bytes), limits)
    }

    /// Unpacks, expects a refusal by the first pass, and returns the error. Only the second pass makes the
    /// profile's data folder, so its absence shows that nothing was written.
    fn refused_unwritten(&self, bytes: &[u8]) -> ArchiveError {
        let error = self.unpack(bytes).unwrap_err();
        assert!(!self.profile_folder().exists(), "written before {error:?}");
        error
    }

    fn profile_folder(&self) -> PathBuf {
        paths::profile_data_dir(&self.data, PROFILE)
    }

    /// The names in the profile's data folder, none when it does not exist.
    fn listing(&self) -> Vec<String> {
        let Ok(entries) = fs::read_dir(self.profile_folder()) else {
            return Vec::new();
        };
        let mut names: Vec<String> = entries
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    /// A folder in the profile's data folder with one file in it.
    fn folder_with_file(&self, name: &str) -> PathBuf {
        let folder = self.profile_folder().join(name);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("file"), b"left").unwrap();
        folder
    }
}

/// Every path under `root`: a file's contents, or `None` for a folder. Fails on anything else, links included.
fn tree(root: &Path) -> BTreeMap<String, Option<Vec<u8>>> {
    fn walk(root: &Path, folder: &Path, out: &mut BTreeMap<String, Option<Vec<u8>>>) {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            let kind = fs::symlink_metadata(&path).unwrap().file_type();
            let name = path.strip_prefix(root).unwrap().to_str().unwrap();
            if kind.is_dir() {
                out.insert(name.to_owned(), None);
                walk(root, &path, out);
            } else {
                assert!(kind.is_file(), "{name}");
                out.insert(name.to_owned(), Some(fs::read(&path).unwrap()));
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}

fn names(unpacked: &Unpacked) -> Vec<String> {
    tree(unpacked.path()).into_keys().collect()
}

fn small(max_entries: u64, max_file_bytes: u64, max_total_bytes: u64) -> Limits {
    Limits {
        max_entries,
        max_file_bytes,
        max_total_bytes,
    }
}

#[test]
fn a_world_is_unpacked_into_a_temp_folder_beside_games() {
    let setup = Setup::new("world");
    let unpacked = setup.unpack(&world_zip("My World/", "Home")).unwrap();

    let folder = unpacked.path().to_owned();
    assert_eq!(folder.parent(), Some(&*setup.profile_folder()));
    let name = folder.file_name().unwrap().to_str().unwrap();
    let suffix = name.strip_prefix(".import-").unwrap();
    assert_eq!(suffix.len(), 16, "{name}");
    assert!(suffix.bytes().all(|b| b.is_ascii_hexdigit()), "{name}");

    let current = b"MANIFEST-000001\n";
    assert_eq!(
        tree(&folder),
        BTreeMap::from([
            ("My World".to_owned(), None),
            ("My World/db".to_owned(), None),
            ("My World/db/CURRENT".to_owned(), Some(current.to_vec())),
            ("My World/level.dat".to_owned(), Some(LEVEL_DAT.to_vec())),
            ("My World/levelname.txt".to_owned(), Some(b"Home".to_vec())),
        ])
    );
    assert_eq!(unpacked.files(), 3);
    assert_eq!(
        unpacked.bytes(),
        (LEVEL_DAT.len() + 4 + current.len()) as u64
    );

    drop(unpacked);
    assert_eq!(setup.listing(), Vec::<String>::new());
}

#[test]
fn a_pack_fixture_has_a_manifest_bmac_reads() {
    let setup = Setup::new("pack");
    let uuid = "00000000-0000-4000-8000-000000000002";
    let unpacked = setup
        .unpack(&pack_zip("", "Shiny", uuid, "resources"))
        .unwrap();
    let bytes = fs::read(unpacked.path().join("manifest.json")).unwrap();
    let manifest = crate::content::manifest::parse(&bytes).unwrap();
    assert_eq!(manifest.name(), Some("Shiny"));
    assert_eq!(manifest.uuid(), Some(uuid));
}

#[test]
fn a_renamed_away_folder_survives_the_drop() {
    let setup = Setup::new("renamed");
    let unpacked = setup.unpack(&world_zip("", "Home")).unwrap();
    let kept = setup.profile_folder().join("kept");
    fs::rename(unpacked.path(), &kept).unwrap();
    drop(unpacked);
    assert_eq!(setup.listing(), ["kept"]);
    assert_eq!(fs::read(kept.join("level.dat")).unwrap(), LEVEL_DAT);
}

#[test]
fn stored_entries_and_empty_folders_are_unpacked() {
    let setup = Setup::new("stored");
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    writer.add_directory("empty/inner/", options).unwrap();
    writer.start_file("plain", options).unwrap();
    writer.write_all(b"plain bytes").unwrap();
    let unpacked = setup
        .unpack(&writer.finish().unwrap().into_inner())
        .unwrap();
    assert_eq!(
        tree(unpacked.path()),
        BTreeMap::from([
            ("empty".to_owned(), None),
            ("empty/inner".to_owned(), None),
            ("plain".to_owned(), Some(b"plain bytes".to_vec())),
        ])
    );
}

#[test]
fn unsafe_names_are_refused_before_anything_is_written() {
    let long_component = "x".repeat(name::MAX_COMPONENT_BYTES + 1);
    let long_name = "x/".repeat(name::MAX_NAME_BYTES / 2) + "x";
    let cases: &[(&str, &[u8], NameProblem)] = &[
        ("absolute", b"/etc/evil", NameProblem::Absolute),
        ("parent", b"../../evil", NameProblem::DotComponent),
        ("inner-parent", b"a/../../b", NameProblem::DotComponent),
        ("dot", b"a/./b", NameProblem::DotComponent),
        ("empty-component", b"a//b", NameProblem::EmptyComponent),
        ("backslash", b"..\\evil", NameProblem::Backslash),
        ("control", b"a\nb", NameProblem::Control),
        ("nul", b"a\0b", NameProblem::Control),
        ("not-utf8", b"a\xffb", NameProblem::NotUtf8),
        (
            "long-component",
            long_component.as_bytes(),
            NameProblem::TooLong,
        ),
        ("long-name", long_name.as_bytes(), NameProblem::TooLong),
        // Skipped entries are checked too.
        ("metadata", b"__MACOSX/../../a", NameProblem::DotComponent),
    ];
    for (test, raw, problem) in cases {
        let setup = Setup::new(&format!("name-{test}"));
        // The zip writer may refuse or change a bad name, so a plain one is patched.
        let plain = "p".repeat(raw.len());
        let mut bytes = zip(&[("level.dat", LEVEL_DAT), (&plain, b"evil")]);
        patch_entry(&mut bytes, &plain, Patch::Rename(raw));
        let error = setup.refused_unwritten(&bytes);
        assert!(
            matches!(
                &error,
                ArchiveError::Entry { entry: 1, problem: EntryProblem::Name(found) } if found == problem
            ),
            "{test}: {error:?}"
        );
    }
}

#[test]
fn entries_that_land_on_one_file_are_refused_before_anything_is_written() {
    let cases: &[(&str, &[Entry<'_>])] = &[
        (
            "case",
            &[
                Entry::File("Level.dat", b"1"),
                Entry::File("level.DAT", b"2"),
            ],
        ),
        (
            "folder-case",
            &[Entry::File("DB/log", b"1"), Entry::File("db/LOG", b"2")],
        ),
        (
            "non-ascii-case",
            &[
                Entry::File("\u{c9}t\u{e9}", b"1"),
                Entry::File("\u{e9}T\u{c9}", b"2"),
            ],
        ),
        (
            "file-then-folder",
            &[Entry::File("db", b"1"), Entry::File("DB/log", b"2")],
        ),
        (
            "folder-then-file",
            &[Entry::File("db/a/log", b"1"), Entry::File("Db", b"2")],
        ),
        (
            "file-then-folder-entry",
            &[Entry::File("db", b"1"), Entry::Dir("DB/")],
        ),
        (
            "folder-entry-then-file",
            &[Entry::Dir("DB/"), Entry::File("db", b"1")],
        ),
    ];
    for (test, entries) in cases {
        let setup = Setup::new(&format!("collision-{test}"));
        let error = setup.refused_unwritten(&zip_entries(entries));
        assert!(
            matches!(error, ArchiveError::Collision { entry: 1 }),
            "{test}: {error:?}"
        );
    }
}

#[test]
fn a_repeated_name_is_refused_before_anything_is_written() {
    let setup = Setup::new("repeated");
    let mut bytes = zip(&[("level1", b"1"), ("level2", b"2")]);
    patch_entry(&mut bytes, "level2", Patch::Rename(b"level1"));
    let error = setup.refused_unwritten(&bytes);
    assert!(matches!(error, ArchiveError::DuplicateNames), "{error:?}");
}

#[test]
fn names_only_the_file_system_folds_together_are_refused_and_cleaned_up() {
    // One accented letter, composed and decomposed. APFS takes both as one name on every kind of volume.
    for (test, first, second) in [
        ("file", "caf\u{e9}", "cafe\u{301}"),
        ("folder", "caf\u{e9}", "cafe\u{301}/log"),
    ] {
        let setup = Setup::new(&format!("normalization-{test}"));
        let error = setup
            .unpack(&zip(&[(first, b"1"), (second, b"2")]))
            .unwrap_err();
        assert!(
            matches!(error, ArchiveError::Collision { entry: 1 }),
            "{test}: {error:?}"
        );
        assert_eq!(setup.listing(), Vec::<String>::new(), "{test}");
    }
}

#[test]
fn folders_that_differ_in_case_share_their_files() {
    let setup = Setup::new("shared-folder");
    let bytes = zip_entries(&[
        Entry::Dir("db/"),
        Entry::File("db/one", b"1"),
        Entry::File("DB/two", b"2"),
    ]);
    let unpacked = setup.unpack(&bytes).unwrap();
    assert_eq!(unpacked.files(), 2);
    assert_eq!(fs::read(unpacked.path().join("DB/two")).unwrap(), b"2");
}

#[test]
fn links_and_special_files_are_refused_before_anything_is_written() {
    let link = zip_entries(&[
        Entry::File("level.dat", LEVEL_DAT),
        Entry::Symlink("db", "/etc"),
    ]);
    // The same mode on an entry that says it was made on MS-DOS, where the zip reader ignores it.
    let mut dos_link = link.clone();
    let central = dos_link
        .windows(4)
        .rposition(|window| window == b"PK\x01\x02")
        .unwrap();
    dos_link[central + 5] = 0;
    let mut metadata_link = zip(&[("level.dat", LEVEL_DAT), ("__MACOSX/a", b"/etc")]);
    patch_entry(
        &mut metadata_link,
        "__MACOSX/a",
        Patch::UnixMode(S_IFLNK | 0o777),
    );
    for (test, bytes) in [
        ("unix", link),
        ("dos", dos_link),
        ("metadata", metadata_link),
    ] {
        let setup = Setup::new(&format!("link-{test}"));
        let error = setup.refused_unwritten(&bytes);
        assert!(
            matches!(
                error,
                ArchiveError::Entry {
                    entry: 1,
                    problem: EntryProblem::Symlink
                }
            ),
            "{test}: {error:?}"
        );
    }

    let setup = Setup::new("fifo");
    let mut fifo = zip(&[("pipe", b"")]);
    patch_entry(&mut fifo, "pipe", Patch::UnixMode(S_IFIFO | 0o644));
    let error = setup.refused_unwritten(&fifo);
    assert!(
        matches!(
            error,
            ArchiveError::Entry {
                entry: 0,
                problem: EntryProblem::SpecialFile
            }
        ),
        "{error:?}"
    );
}

#[test]
fn encrypted_entries_and_other_compression_are_refused_before_anything_is_written() {
    const BZIP2: u16 = 12;
    const LZMA: u16 = 14;
    const ZSTD: u16 = 93;
    let patched = |patch| {
        let mut bytes = zip(&[("level.dat", LEVEL_DAT)]);
        patch_entry(&mut bytes, "level.dat", patch);
        bytes
    };

    let setup = Setup::new("encrypted");
    let error = setup.refused_unwritten(&patched(Patch::Encrypted));
    assert!(
        matches!(
            error,
            ArchiveError::Entry {
                entry: 0,
                problem: EntryProblem::Encrypted
            }
        ),
        "{error:?}"
    );
    for method in [BZIP2, LZMA, ZSTD, 4242] {
        let setup = Setup::new(&format!("method-{method}"));
        let error = setup.refused_unwritten(&patched(Patch::Method(method)));
        assert!(
            matches!(
                error,
                ArchiveError::Entry {
                    entry: 0,
                    problem: EntryProblem::Compression
                }
            ),
            "{method}: {error:?}"
        );
    }
}

#[test]
fn macos_metadata_is_left_out() {
    let setup = Setup::new("metadata");
    let bytes = zip_entries(&[
        Entry::Dir("__MACOSX/"),
        Entry::File("__MACOSX/._level.dat", b"fork"),
        Entry::File(".DS_Store", b"finder"),
        Entry::File("db/.DS_Store", b"finder"),
        Entry::File("level.dat", LEVEL_DAT),
        Entry::File("db/.DS_Store.txt", b"kept"),
        Entry::File("db/__MACOSX/kept", b"kept"),
    ]);
    let unpacked = setup.unpack(&bytes).unwrap();
    assert_eq!(
        names(&unpacked),
        [
            "db",
            "db/.DS_Store.txt",
            "db/__MACOSX",
            "db/__MACOSX/kept",
            "level.dat"
        ]
    );
    assert_eq!(unpacked.files(), 3);
}

#[test]
fn the_default_limits_are_the_documented_ones() {
    assert_eq!(
        Limits::default(),
        small(100_000, 1_073_741_824, 4_294_967_296)
    );
}

#[test]
fn an_archive_at_every_limit_is_unpacked_and_one_past_any_is_refused() {
    let bytes = zip(&[("a", &[1; 100]), ("b", &[2; 100]), ("c", &[3; 50])]);
    let setup = Setup::new("limits");
    let unpacked = setup.unpack_within(&bytes, &small(3, 100, 250)).unwrap();
    assert_eq!(unpacked.bytes(), 250);
    drop(unpacked);

    let error = setup
        .unpack_within(&bytes, &small(2, 100, 250))
        .unwrap_err();
    assert!(
        matches!(error, ArchiveError::TooManyEntries { limit: 2 }),
        "{error:?}"
    );
    let error = setup.unpack_within(&bytes, &small(3, 99, 250)).unwrap_err();
    assert!(
        matches!(
            error,
            ArchiveError::FileTooLarge {
                entry: 0,
                limit: 99
            }
        ),
        "{error:?}"
    );
    let error = setup
        .unpack_within(&bytes, &small(3, 100, 249))
        .unwrap_err();
    assert!(
        matches!(error, ArchiveError::TooLarge { limit: 249 }),
        "{error:?}"
    );
    assert_eq!(setup.listing(), Vec::<String>::new());
}

#[test]
fn one_name_cannot_call_for_more_folders_than_the_entry_limit() {
    let bytes = zip(&[("a/b/c/d/file", b"1")]);
    let setup = Setup::new("folders");
    drop(setup.unpack_within(&bytes, &small(4, 100, 100)).unwrap());
    let error = setup
        .unpack_within(&bytes, &small(3, 100, 100))
        .unwrap_err();
    assert!(
        matches!(error, ArchiveError::TooManyFolders { limit: 3 }),
        "{error:?}"
    );
    assert_eq!(setup.listing(), Vec::<String>::new());
}

#[test]
fn folders_are_counted_as_they_are_made() {
    let setup = Setup::new("folders-made");
    let limits = small(2, 100, 100);
    let mut output = Output {
        root: &setup.data,
        limits: &limits,
        folders: 0,
        files: 0,
        bytes: 0,
    };
    output.make_folder("a/b", 0).unwrap();
    output.make_folder("a", 0).unwrap();
    let error = output.make_folder("a/c", 0).unwrap_err();
    assert!(
        matches!(error, ArchiveError::TooManyFolders { limit: 2 }),
        "{error:?}"
    );
}

#[test]
fn an_entry_that_inflates_past_its_declared_size_is_refused() {
    let setup = Setup::new("bomb");
    let mut bytes = zip(&[("level.dat", LEVEL_DAT), ("bomb", &vec![0; 1 << 20])]);
    patch_entry(&mut bytes, "bomb", Patch::DeclaredSize(10));
    let error = setup.unpack(&bytes).unwrap_err();
    assert!(
        matches!(
            error,
            ArchiveError::Entry {
                entry: 1,
                problem: EntryProblem::Read(_)
            }
        ),
        "{error:?}"
    );
    assert_eq!(setup.listing(), Vec::<String>::new());
}

#[test]
fn a_false_declared_size_does_not_move_the_limits() {
    // The zip reader fails the read that passes an entry's declared size, so an entry that declares no more than the
    // limit never reaches bmac's cap. These declare enough for the cap to be passed first.
    const LIMIT: u64 = 50_000;
    const HELD: usize = 1 << 20;
    const {
        assert!(LIMIT + (COPY_BUFFER as u64) < 200_000);
    }
    for (test, declared) in [("under", 200_000), ("over", 3_000_000_000)] {
        let setup = Setup::new(&format!("false-size-{test}"));
        let mut bytes = zip(&[("level.dat", LEVEL_DAT), ("bomb", &vec![0; HELD])]);
        patch_entry(&mut bytes, "bomb", Patch::DeclaredSize(declared));

        let one_file = small(2, LIMIT, 4 << 30);
        let error = setup.unpack_within(&bytes, &one_file).unwrap_err();
        assert!(
            matches!(
                error,
                ArchiveError::FileTooLarge {
                    entry: 1,
                    limit: LIMIT
                }
            ),
            "{test}: {error:?}"
        );
        assert_eq!(setup.listing(), Vec::<String>::new(), "{test}");

        let in_all = small(2, 4 << 30, LIMIT);
        let error = setup.unpack_within(&bytes, &in_all).unwrap_err();
        assert!(
            matches!(error, ArchiveError::TooLarge { limit: LIMIT }),
            "{test}: {error:?}"
        );
        assert_eq!(setup.listing(), Vec::<String>::new(), "{test}");
    }
}

#[test]
fn limits_count_the_bytes_written_not_the_size_declared() {
    // An entry that declares 3 GB and holds 10 bytes is refused for the mismatch, not for a limit it never reached.
    let setup = Setup::new("declared");
    let mut bytes = zip(&[("level.dat", &[0; 10])]);
    patch_entry(&mut bytes, "level.dat", Patch::DeclaredSize(3_000_000_000));
    let error = setup.unpack(&bytes).unwrap_err();
    assert!(
        matches!(
            error,
            ArchiveError::Entry {
                entry: 0,
                problem: EntryProblem::SizeMismatch
            }
        ),
        "{error:?}"
    );
    assert_eq!(setup.listing(), Vec::<String>::new());
}

#[test]
fn copying_stops_at_the_cap_whatever_the_zip_reader_allows() {
    let cap = 3 * COPY_BUFFER as u64 / 2;
    let mut written = Vec::new();
    assert!(matches!(
        copy_capped(io::repeat(7), cap, &mut written),
        Err(CopyError::OverCap)
    ));
    assert!(written.len() as u64 <= cap, "{} bytes", written.len());

    let mut written = Vec::new();
    let copied = copy_capped(io::repeat(7).take(cap), cap, &mut written).unwrap();
    assert_eq!(copied, cap);
    assert_eq!(written.len() as u64, cap);
}

#[test]
fn damaged_data_is_refused_and_cleaned_up() {
    let setup = Setup::new("damaged");
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    writer.start_file("a", options).unwrap();
    writer.write_all(b"checksummed").unwrap();
    let mut bytes = writer.finish().unwrap().into_inner();
    let at = bytes
        .windows(11)
        .position(|window| window == b"checksummed")
        .unwrap();
    bytes[at] = b'X';
    let error = setup.unpack(&bytes).unwrap_err();
    assert!(
        matches!(
            error,
            ArchiveError::Entry {
                entry: 0,
                problem: EntryProblem::Read(_)
            }
        ),
        "{error:?}"
    );
    assert_eq!(setup.listing(), Vec::<String>::new());
}

#[test]
fn files_that_are_not_zips_are_refused() {
    let setup = Setup::new("not-a-zip");
    let error = setup.refused_unwritten(b"not a zip");
    assert!(matches!(error, ArchiveError::Zip(_)), "{error:?}");

    let limits = Limits::default();
    let error = unpack(&setup.data, PROFILE, &setup.data, &limits).unwrap_err();
    assert!(matches!(error, ArchiveError::NotAFile), "{error:?}");
    let missing = setup.data.join("missing.mcworld");
    let error = unpack(&setup.data, PROFILE, &missing, &limits).unwrap_err();
    assert!(matches!(error, ArchiveError::Open(_)), "{error:?}");
    assert!(!error.to_string().contains("missing"), "{error}");
}

#[test]
fn an_unknown_profile_gets_no_folder() {
    let setup = Setup::new("unknown-profile");
    let file = setup.file(&world_zip("", "Home"));
    for id in ["p9", "../p2", ""] {
        let error = unpack(&setup.data, id, &file, &Limits::default()).unwrap_err();
        assert!(
            matches!(
                error,
                ArchiveError::Content(ContentError::UnknownProfile { .. })
            ),
            "{id}: {error:?}"
        );
    }
    assert!(!setup.data.join(paths::PROFILE_DATA_DIR).exists());
}

#[test]
fn a_linked_profile_data_folder_is_refused_and_its_target_untouched() {
    for (label, linked) in [
        ("profile-data", "profile-data"),
        ("profile", "profile-data/p2"),
    ] {
        let setup = Setup::new(&format!("linked-{label}"));
        let target = setup.data.join("elsewhere");
        // A leftover's name, in both places the profile's folder could turn out to be.
        fs::create_dir_all(target.join(".import-1")).unwrap();
        fs::create_dir_all(target.join("p2/.import-1")).unwrap();
        let before = tree(&target);
        let link = setup.data.join(linked);
        fs::create_dir_all(link.parent().unwrap()).unwrap();
        symlink(&target, &link).unwrap();

        let error = setup.unpack(&world_zip("", "Home")).unwrap_err();
        assert!(
            matches!(
                error,
                ArchiveError::Content(ContentError::LinkedFolder { folder }) if folder == label
            ),
            "{error:?}"
        );
        assert_eq!(tree(&target), before);
    }
}

#[test]
fn leftover_temp_folders_are_removed_by_the_next_unpack() {
    let setup = Setup::new("leftovers");
    setup.folder_with_file(".import-0123456789abcdef");
    setup.folder_with_file(".import-old");
    setup.folder_with_file("games");
    setup.folder_with_file(".imports");
    let outside = setup.data.join("outside");
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("file"), b"kept").unwrap();
    symlink(&outside, setup.profile_folder().join(".import-link")).unwrap();

    drop(setup.unpack(&world_zip("", "Home")).unwrap());
    assert_eq!(setup.listing(), [".import-link", ".imports", "games"]);
    assert_eq!(fs::read(outside.join("file")).unwrap(), b"kept");
}

#[test]
fn a_leftover_that_cannot_be_removed_does_not_fail_the_unpack() {
    let setup = Setup::new("stuck-leftover");
    let stuck = setup.folder_with_file(".import-0");
    setup.folder_with_file(".import-1");
    fs::set_permissions(&stuck, fs::Permissions::from_mode(0o500)).unwrap();

    let unpacked = setup.unpack(&world_zip("", "Home"));
    let listing = setup.listing();
    fs::set_permissions(&stuck, fs::Permissions::from_mode(0o700)).unwrap();

    let unpacked = unpacked.unwrap();
    let own = unpacked.path().file_name().unwrap().to_str().unwrap();
    assert_eq!(listing.len(), 2, "{listing:?}");
    assert!(listing.iter().any(|name| name == ".import-0"));
    assert!(listing.iter().any(|name| name == own));
}

#[test]
fn an_unpack_leaves_one_still_in_use_alone() {
    let setup = Setup::new("in-use");
    let first = setup.unpack(&world_zip("", "First")).unwrap();
    let second = setup.unpack(&world_zip("", "Second")).unwrap();
    assert_ne!(first.path(), second.path());
    for (unpacked, name) in [(&first, "First"), (&second, "Second")] {
        let written = fs::read_to_string(unpacked.path().join("levelname.txt")).unwrap();
        assert_eq!(written, name);
    }
}

#[test]
fn unpacks_at_the_same_time_all_succeed() {
    let setup = Setup::new("parallel");
    let file = setup.file(&world_zip("", "Home"));
    thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(|| {
                for _ in 0..25 {
                    let unpacked = unpack(&setup.data, PROFILE, &file, &Limits::default()).unwrap();
                    assert_eq!(tree(unpacked.path()).len(), 4);
                }
            });
        }
    });
    assert_eq!(setup.listing(), Vec::<String>::new());
}

#[test]
fn messages_hold_no_text_from_the_archive() {
    let setup = Setup::new("messages");
    let mut bytes = zip(&[("secret-name", b"1")]);
    patch_entry(&mut bytes, "secret-name", Patch::Rename(b"../secret/x"));
    let message = setup.unpack(&bytes).unwrap_err().to_string();
    assert_eq!(
        message,
        "entry 1 of the archive: the name has a . or .. path component"
    );
}
