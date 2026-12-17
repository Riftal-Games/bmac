//! `apk::extract` against synthetic APKs from `apk::fixture`. No real game file is used.
//!
//! Each test works in its own folder under Cargo's per-target temporary directory: an `apks` folder for the inputs,
//! a `data` folder standing in for bmac's data folder, and an `outside` folder that must stay empty.

mod extract {
    use std::collections::BTreeMap;
    use std::fs;
    use std::os::unix::fs::symlink;
    use std::path::{Path, PathBuf};

    use launcher_core::apk::extract::{
        EntryProblem, ExtractError, GAME_LIBRARY, Limits, NameProblem, extract_version,
    };
    use launcher_core::apk::fixture::{
        Encoding, Entry, Manifest, PACKAGE, Patch, SPLIT, VERSION_CODE, VERSION_NAME, Value,
        patch_entry, zip_entries,
    };
    use launcher_core::paths;

    const GAME: &str = "com.mojang.minecraftpe";

    struct Scratch {
        root: PathBuf,
        apks: PathBuf,
        data: PathBuf,
        outside: PathBuf,
    }

    impl Scratch {
        fn new(test: &str) -> Self {
            let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
                .join("extract")
                .join(test);
            if root.exists() {
                fs::remove_dir_all(&root).unwrap();
            }
            let scratch = Self {
                apks: root.join("apks"),
                data: root.join("data"),
                outside: root.join("outside"),
                root,
            };
            fs::create_dir_all(&scratch.apks).unwrap();
            fs::create_dir_all(&scratch.outside).unwrap();
            scratch
        }

        fn apk(&self, name: &str, bytes: &[u8]) -> PathBuf {
            let path = self.apks.join(name);
            fs::write(&path, bytes).unwrap();
            path
        }

        /// A base APK with the given bytes, and the arm64 split with the game library.
        fn with_split(&self, base: &[u8]) -> Vec<PathBuf> {
            vec![
                self.apk("base.apk", base),
                self.apk("split.apk", &lib_split(&split_manifest(GAME, SPLIT), &[])),
            ]
        }

        /// A game base APK and its arm64 split, each with extra entries.
        fn game(&self, base: &[Entry<'_>], split: &[Entry<'_>]) -> Vec<PathBuf> {
            vec![
                self.apk("base.apk", &base_apk(&base_manifest(GAME), base)),
                self.apk("split.apk", &lib_split(&split_manifest(GAME, SPLIT), split)),
            ]
        }

        fn extract(&self, apks: &[PathBuf]) -> Result<PathBuf, ExtractError> {
            self.extract_with(apks, &Limits::default())
        }

        fn extract_with(&self, apks: &[PathBuf], limits: &Limits) -> Result<PathBuf, ExtractError> {
            extract_version(apks, &self.data, limits).map(|extracted| extracted.path)
        }

        /// Extracts, expects a refusal in the checking pass, and returns the error.
        fn refused(&self, apks: &[PathBuf], limits: &Limits) -> ExtractError {
            let error = self.extract_with(apks, limits).unwrap_err();
            self.assert_refused_before_writing();
            error
        }

        fn versions(&self) -> PathBuf {
            paths::versions_dir(&self.data)
        }

        fn version(&self) -> PathBuf {
            self.versions().join(VERSION_NAME)
        }

        fn versions_listing(&self) -> Vec<String> {
            let Ok(entries) = fs::read_dir(self.versions()) else {
                return Vec::new();
            };
            let mut names: Vec<String> = entries
                .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
                .collect();
            names.sort();
            names
        }

        /// Asserts that a refused extraction left nothing: no version or temp folder, nothing outside, no symlink.
        fn assert_nothing_written(&self) {
            assert_eq!(self.versions_listing(), Vec::<String>::new());
            assert_eq!(fs::read_dir(&self.outside).unwrap().count(), 0);
            for path in walk(&self.root) {
                let kind = fs::symlink_metadata(&path).unwrap().file_type();
                assert!(!kind.is_symlink(), "symlink at {path:?}");
                assert!(
                    path.starts_with(&self.apks) || kind.is_dir(),
                    "unexpected file {path:?}"
                );
            }
        }

        /// Asserts that the extraction was refused in the checking pass: not even the versions folder was made.
        fn assert_refused_before_writing(&self) {
            self.assert_nothing_written();
            assert!(!self.data.exists(), "the data folder was created");
        }
    }

    fn walk(dir: &Path) -> Vec<PathBuf> {
        let mut out = Vec::new();
        let Ok(entries) = fs::read_dir(dir) else {
            return out;
        };
        for entry in entries {
            let path = entry.unwrap().path();
            let is_dir = fs::symlink_metadata(&path).unwrap().file_type().is_dir();
            out.push(path.clone());
            if is_dir {
                out.extend(walk(&path));
            }
        }
        out
    }

    /// Relative path to contents for every regular file under `dir`.
    fn files(dir: &Path) -> BTreeMap<String, Vec<u8>> {
        walk(dir)
            .into_iter()
            .filter(|path| fs::symlink_metadata(path).unwrap().file_type().is_file())
            .map(|path| {
                let relative = path
                    .strip_prefix(dir)
                    .unwrap()
                    .to_string_lossy()
                    .into_owned();
                (relative, fs::read(&path).unwrap())
            })
            .collect()
    }

    fn base_manifest(package: &str) -> Manifest {
        Manifest::base(Encoding::Utf16).with("package", false, Value::Str(package.to_owned()))
    }

    fn split_manifest(package: &str, split: &str) -> Manifest {
        Manifest::split(Encoding::Utf8, split).with(
            "package",
            false,
            Value::Str(package.to_owned()),
        )
    }

    fn base_apk(manifest: &Manifest, entries: &[Entry<'_>]) -> Vec<u8> {
        let axml = manifest.to_axml();
        let mut all = vec![Entry::File("AndroidManifest.xml", &axml)];
        all.extend_from_slice(entries);
        zip_entries(&all)
    }

    fn lib_split(manifest: &Manifest, entries: &[Entry<'_>]) -> Vec<u8> {
        let axml = manifest.to_axml();
        let mut all = vec![
            Entry::File("AndroidManifest.xml", &axml),
            Entry::File(GAME_LIBRARY, b"not a real library"),
        ];
        all.extend_from_slice(entries);
        zip_entries(&all)
    }

    /// A base APK holding one entry, patched.
    fn patched_base(entry: Entry<'_>, name: &str, patch: Patch<'_>) -> Vec<u8> {
        let mut base = base_apk(&base_manifest(GAME), &[entry]);
        patch_entry(&mut base, name, patch);
        base
    }

    fn default() -> Limits {
        Limits::default()
    }

    #[test]
    fn entries_are_mapped_into_the_game_layout() {
        let scratch = Scratch::new("layout");
        let apks = scratch.game(
            &[
                Entry::Dir("assets/"),
                Entry::File("assets/a.txt", b"asset a"),
                Entry::File("assets/sub/b.json", b"{}"),
                Entry::File("res/raw/c.ogg", b"raw c"),
                Entry::File("res/drawable-xxxhdpi-v4/icon.png", b"icon"),
                Entry::File("res/drawable-hdpi-v4/icon.png", b"small icon"),
                Entry::File("classes.dex", b"dex"),
                Entry::File("META-INF/CERT.SF", b"sig"),
                Entry::File("lib/x86_64/libother.so", b"x86 lib"),
            ],
            &[Entry::File("lib/arm64-v8a/libc++_shared.so", b"libc++")],
        );

        let extracted = extract_version(&apks, &scratch.data, &default()).unwrap();

        assert_eq!(extracted.path, scratch.version());
        assert_eq!(
            (extracted.info.package(), extracted.info.version_code()),
            (GAME, VERSION_CODE)
        );
        let expected: BTreeMap<String, Vec<u8>> = [
            ("AndroidManifest.xml", base_manifest(GAME).to_axml()),
            ("assets/a.txt", b"asset a".to_vec()),
            ("assets/sub/b.json", b"{}".to_vec()),
            ("assets/c.ogg", b"raw c".to_vec()),
            ("assets/icon.png", b"icon".to_vec()),
            ("lib/x86_64/libother.so", b"x86 lib".to_vec()),
            ("lib/arm64-v8a/libc++_shared.so", b"libc++".to_vec()),
            (GAME_LIBRARY, b"not a real library".to_vec()),
        ]
        .into_iter()
        .map(|(name, bytes)| (name.to_owned(), bytes))
        .collect();
        assert_eq!(files(&extracted.path), expected);
        assert_eq!(extracted.files, expected.len() as u64);
        assert_eq!(
            extracted.bytes,
            expected.values().map(|b| b.len() as u64).sum::<u64>()
        );
        assert_eq!(scratch.versions_listing(), vec![VERSION_NAME.to_owned()]);
    }

    #[test]
    fn the_manifest_comes_from_the_base_apk_whatever_the_order() {
        let scratch = Scratch::new("manifest-from-base");
        let mut apks = scratch.game(&[], &[]);
        apks.reverse();
        let path = scratch.extract(&apks).unwrap();
        let written = fs::read(path.join("AndroidManifest.xml")).unwrap();
        assert_eq!(written, base_manifest(GAME).to_axml());
        assert_ne!(written, split_manifest(GAME, SPLIT).to_axml());
    }

    #[test]
    fn each_of_the_three_game_packages_is_accepted() {
        for package in [
            "com.mojang.minecraftpe",
            "com.mojang.minecrafttrialpe",
            "com.mojang.minecraftedu",
        ] {
            let scratch = Scratch::new(&format!("package-{package}"));
            let apks = vec![
                scratch.apk("base.apk", &base_apk(&base_manifest(package), &[])),
                scratch.apk(
                    "split.apk",
                    &lib_split(&split_manifest(package, SPLIT), &[]),
                ),
            ];
            let path = scratch.extract(&apks).unwrap();
            assert!(path.join(GAME_LIBRARY).is_file(), "{package}");
        }
    }

    #[test]
    fn the_apks_must_be_one_game_version() {
        let scratch = Scratch::new("one-version");
        let base = || base_apk(&base_manifest(GAME), &[]);
        let pair = |base: Vec<u8>, split: &Manifest| {
            vec![
                scratch.apk("base.apk", &base),
                scratch.apk("split.apk", &lib_split(split, &[])),
            ]
        };
        let other_package = split_manifest("com.mojang.minecrafttrialpe", SPLIT);
        let other_code =
            split_manifest(GAME, SPLIT).with("versionCode", true, Value::Int(VERSION_CODE + 1));
        let not_a_game = base_apk(&base_manifest(PACKAGE), &[]);
        let no_name = base_apk(&base_manifest(GAME).without("versionName"), &[]);
        let split = split_manifest(GAME, SPLIT);

        let error = scratch.refused(&pair(base(), &other_package), &default());
        assert!(
            matches!(error, ExtractError::MixedPackage { apk: 1 }),
            "{error:?}"
        );
        let error = scratch.refused(&pair(base(), &other_code), &default());
        assert!(
            matches!(error, ExtractError::MixedVersionCode { apk: 1 }),
            "{error:?}"
        );
        let error = scratch.refused(
            &pair(not_a_game, &split_manifest(PACKAGE, SPLIT)),
            &default(),
        );
        assert!(matches!(error, ExtractError::NotAGame { .. }), "{error:?}");
        let error = scratch.refused(&pair(no_name, &split), &default());
        assert!(matches!(error, ExtractError::NoVersionName), "{error:?}");

        let apks = pair(base(), &split);
        let error = scratch.refused(&apks[1..], &default());
        assert!(matches!(error, ExtractError::NoBase), "{error:?}");
        let twice = [apks[0].clone(), apks[0].clone(), apks[1].clone()];
        let error = scratch.refused(&twice, &default());
        assert!(matches!(error, ExtractError::SeveralBases), "{error:?}");
        let repeated = [apks[0].clone(), apks[1].clone(), apks[1].clone()];
        let error = scratch.refused(&repeated, &default());
        assert!(
            matches!(error, ExtractError::RepeatedSplit { apk: 2 }),
            "{error:?}"
        );
        let error = scratch.refused(&[] as &[PathBuf], &default());
        assert!(matches!(error, ExtractError::NoApks), "{error:?}");
    }

    #[test]
    fn a_missing_or_empty_arm64_game_library_is_refused() {
        let scratch = Scratch::new("no-game-library");
        let axml = split_manifest(GAME, "config.armeabi_v7a").to_axml();
        let only_32_bit = zip_entries(&[
            Entry::File("AndroidManifest.xml", &axml),
            Entry::File("lib/armeabi-v7a/libminecraftpe.so", b"32-bit"),
        ]);
        let apks = vec![
            scratch.apk("base.apk", &base_apk(&base_manifest(GAME), &[])),
            scratch.apk("split.apk", &only_32_bit),
        ];
        let error = scratch.refused(&apks, &default());
        assert!(matches!(error, ExtractError::NoGameLibrary), "{error:?}");

        let empty = base_apk(&base_manifest(GAME), &[Entry::File(GAME_LIBRARY, b"")]);
        let error = scratch.refused(&[scratch.apk("base.apk", &empty)], &default());
        assert!(matches!(error, ExtractError::NoGameLibrary), "{error:?}");
    }

    #[test]
    fn entry_names_that_leave_the_folder_are_refused_before_anything_is_written() {
        let scratch = Scratch::new("zip-slip");
        let absolute = format!("{}/pwned", scratch.outside.display());
        let cases = [
            ("../outside/pwned", NameProblem::DotComponent),
            (absolute.as_str(), NameProblem::Absolute),
            ("assets\\..\\..\\outside\\pwned", NameProblem::Backslash),
            // Unused by the layout, but still refused: an APK with such a name is not one bmac trusts.
            ("META-INF/../../outside/pwned", NameProblem::DotComponent),
        ];
        for (name, expected) in cases {
            let apks = scratch.game(&[Entry::File(name, b"pwned")], &[]);
            let error = scratch.refused(&apks, &default());
            assert!(
                matches!(&error, ExtractError::Entry { problem: EntryProblem::Name(problem), .. } if *problem == expected),
                "{name:?}: {error:?}"
            );
            assert!(
                !error.to_string().contains("pwned"),
                "the error repeats the name: {error}"
            );
        }
        let not_utf8 = patched_base(
            Entry::File("assets/xx", b"x"),
            "assets/xx",
            Patch::Rename(b"assets/\xff\xfe"),
        );
        let error = scratch.refused(&scratch.with_split(&not_utf8), &default());
        assert!(
            matches!(
                error,
                ExtractError::Entry {
                    problem: EntryProblem::Name(NameProblem::NotUtf8),
                    ..
                }
            ),
            "{error:?}"
        );
    }

    #[test]
    fn a_symlink_entry_is_refused_and_no_symlink_is_created() {
        let scratch = Scratch::new("symlink");
        let target = scratch.outside.display().to_string();
        for name in ["assets/link", "lib/arm64-v8a/link.so", "META-INF/link"] {
            let apks = scratch.game(&[Entry::Symlink(name, &target)], &[]);
            let error = scratch.refused(&apks, &default());
            assert!(
                matches!(
                    error,
                    ExtractError::Entry {
                        problem: EntryProblem::Symlink,
                        ..
                    }
                ),
                "{name}: {error:?}"
            );
        }
    }

    #[test]
    fn a_symlinked_data_or_versions_folder_is_refused() {
        let scratch = Scratch::new("linked-folders");
        let apks = scratch.game(&[], &[]);
        let elsewhere = scratch.outside.join("elsewhere");
        fs::create_dir(&elsewhere).unwrap();

        symlink(&elsewhere, &scratch.data).unwrap();
        let error = scratch.extract(&apks).unwrap_err();
        assert!(
            matches!(error, ExtractError::LinkedFolder { .. }),
            "{error:?}"
        );
        assert_eq!(fs::read_dir(&elsewhere).unwrap().count(), 0);

        fs::remove_file(&scratch.data).unwrap();
        fs::create_dir(&scratch.data).unwrap();
        symlink(&elsewhere, scratch.versions()).unwrap();
        let error = scratch.extract(&apks).unwrap_err();
        assert!(
            matches!(error, ExtractError::LinkedFolder { .. }),
            "{error:?}"
        );
        assert_eq!(fs::read_dir(&elsewhere).unwrap().count(), 0);
        assert!(
            !error.to_string().contains(&*scratch.root.to_string_lossy()),
            "{error}"
        );
    }

    #[test]
    fn entries_of_the_wrong_kind_are_refused() {
        let scratch = Scratch::new("entry-kinds");
        let special: fn(&EntryProblem) -> bool = |p| matches!(p, EntryProblem::SpecialFile);
        let encrypted: fn(&EntryProblem) -> bool = |p| matches!(p, EntryProblem::Encrypted);
        let compression: fn(&EntryProblem) -> bool = |p| matches!(p, EntryProblem::Compression);
        let dir_data: fn(&EntryProblem) -> bool = |p| matches!(p, EntryProblem::DirectoryWithData);
        let cases = [
            // 0o010_000 is a FIFO.
            (
                Entry::File("assets/x", b""),
                "assets/x",
                Patch::UnixMode(0o010_644),
                special,
            ),
            (
                Entry::File("assets/x", b"x"),
                "assets/x",
                Patch::Encrypted,
                encrypted,
            ),
            // 12 is bzip2, which bmac's zip reader is built without.
            (
                Entry::File("assets/x", b"x"),
                "assets/x",
                Patch::Method(12),
                compression,
            ),
            (
                Entry::Dir("assets/x/"),
                "assets/x/",
                Patch::DeclaredSize(5),
                dir_data,
            ),
        ];
        for (entry, name, patch, expected) in cases {
            let base = patched_base(entry, name, patch);
            let error = scratch.refused(&scratch.with_split(&base), &default());
            assert!(
                matches!(&error, ExtractError::Entry { problem, .. } if expected(problem)),
                "{name} {patch:?}: {error:?}"
            );
        }
        let regular = patched_base(
            Entry::File("assets/x", b"x"),
            "assets/x",
            Patch::UnixMode(0o100_755),
        );
        let path = scratch.extract(&scratch.with_split(&regular)).unwrap();
        assert_eq!(fs::read(path.join("assets/x")).unwrap(), b"x");
    }

    #[test]
    fn duplicate_names_in_one_apk_are_refused() {
        let scratch = Scratch::new("duplicate-names");
        let mut base = base_apk(
            &base_manifest(GAME),
            &[
                Entry::File("assets/one", b"1"),
                Entry::File("assets/two", b"2"),
            ],
        );
        patch_entry(&mut base, "assets/two", Patch::Rename(b"assets/one"));
        let error = scratch.refused(&scratch.with_split(&base), &default());
        assert!(
            matches!(error, ExtractError::DuplicateNames { apk: 0 }),
            "{error:?}"
        );
    }

    #[test]
    fn two_entries_that_land_on_one_file_are_refused() {
        let scratch = Scratch::new("collision");
        let cases: [(&str, &[Entry<'_>], &[Entry<'_>]); 7] = [
            (
                "case only",
                &[
                    Entry::File("assets/Texture.png", b"1"),
                    Entry::File("assets/texture.png", b"2"),
                ],
                &[],
            ),
            (
                "res/raw and assets",
                &[
                    Entry::File("assets/sound.ogg", b"1"),
                    Entry::File("res/raw/sound.ogg", b"2"),
                ],
                &[],
            ),
            (
                "icon",
                &[
                    Entry::File("assets/icon.png", b"1"),
                    Entry::File("res/drawable-xxxhdpi-v4/icon.png", b"2"),
                ],
                &[],
            ),
            (
                "same name in base and split",
                &[Entry::File("lib/arm64-v8a/libfmod.so", b"1")],
                &[Entry::File("lib/arm64-v8a/libfmod.so", b"2")],
            ),
            (
                "case only across APKs",
                &[Entry::File("assets/a.json", b"1")],
                &[Entry::File("assets/A.JSON", b"2")],
            ),
            (
                "a file where a folder goes",
                &[Entry::File("assets/textures", b"1")],
                &[Entry::File("assets/Textures/stone.png", b"2")],
            ),
            (
                "a folder where a file goes",
                &[Entry::File("assets/textures/stone.png", b"1")],
                &[Entry::File("assets/textures", b"2")],
            ),
        ];
        for (what, base, split) in cases {
            let error = scratch.refused(&scratch.game(base, split), &default());
            assert!(
                matches!(error, ExtractError::Collision { .. }),
                "{what}: {error:?}"
            );
        }
    }

    #[test]
    fn names_that_the_file_system_treats_as_one_are_refused() {
        // "café" with a precomposed é, and with e plus a combining accent. APFS compares names without regard to
        // Unicode normalization, so these are one file there; on a volume that tells them apart both are kept.
        let scratch = Scratch::new("normalization");
        let probe = scratch.root.join("probe");
        fs::create_dir(&probe).unwrap();
        fs::write(probe.join("caf\u{e9}"), b"").unwrap();
        let same_file = probe.join("cafe\u{301}").exists();
        fs::remove_dir_all(&probe).unwrap();

        let apks = scratch.game(
            &[
                Entry::File("assets/caf\u{e9}", b"1"),
                Entry::File("assets/cafe\u{301}", b"2"),
            ],
            &[],
        );
        let result = scratch.extract(&apks);
        if same_file {
            let error = result.unwrap_err();
            assert!(matches!(error, ExtractError::Collision { .. }), "{error:?}");
            scratch.assert_nothing_written();
        } else {
            let path = result.unwrap();
            assert_eq!(fs::read(path.join("assets/caf\u{e9}")).unwrap(), b"1");
            assert_eq!(fs::read(path.join("assets/cafe\u{301}")).unwrap(), b"2");
        }
    }

    #[test]
    fn counts_and_sizes_over_the_limits_are_refused_before_anything_is_written() {
        let scratch = Scratch::new("limits");
        // base: manifest and two assets; split: manifest and the library. Five entries in all.
        let part = vec![7u8; 60];
        let apks = scratch.game(
            &[
                Entry::File("assets/one", &part),
                Entry::File("assets/two", &part),
            ],
            &[],
        );
        let limits = Limits {
            max_entries: 4,
            ..default()
        };
        let error = scratch.refused(&apks, &limits);
        assert!(
            matches!(error, ExtractError::TooManyEntries { limit: 4 }),
            "{error:?}"
        );

        let limits = Limits {
            max_entry_bytes: 59,
            ..default()
        };
        let error = scratch.refused(&apks, &limits);
        assert!(
            matches!(
                error,
                ExtractError::Entry {
                    problem: EntryProblem::TooLarge {
                        size: 60,
                        limit: 59
                    },
                    ..
                }
            ),
            "{error:?}"
        );

        let limits = Limits {
            max_total_bytes: 100,
            ..default()
        };
        let error = scratch.refused(&apks, &limits);
        assert!(
            matches!(error, ExtractError::TooLarge { limit: 100 }),
            "{error:?}"
        );

        let limits = Limits {
            max_entries: 5,
            max_entry_bytes: 60,
            max_total_bytes: 200,
        };
        scratch.extract_with(&apks, &limits).unwrap();
    }

    #[test]
    fn a_deflated_entry_that_inflates_past_its_declared_size_is_refused() {
        let scratch = Scratch::new("deflate-bomb");
        // 16 MiB of zeros deflates to a few kilobytes; the headers claim 10 bytes.
        let zeros = vec![0u8; 16 * 1024 * 1024];
        let base = patched_base(
            Entry::File("assets/bomb", &zeros),
            "assets/bomb",
            Patch::DeclaredSize(10),
        );
        let error = scratch.extract(&scratch.with_split(&base)).unwrap_err();
        assert!(
            matches!(
                error,
                ExtractError::Entry {
                    problem: EntryProblem::SizeMismatch | EntryProblem::Read(_),
                    ..
                }
            ),
            "{error:?}"
        );
        scratch.assert_nothing_written();
    }

    #[test]
    fn an_entry_shorter_than_its_declared_size_is_refused() {
        let scratch = Scratch::new("short-entry");
        let base = patched_base(
            Entry::File("assets/short", b"short"),
            "assets/short",
            Patch::DeclaredSize(50),
        );
        let error = scratch.extract(&scratch.with_split(&base)).unwrap_err();
        assert!(
            matches!(
                error,
                ExtractError::Entry {
                    problem: EntryProblem::SizeMismatch | EntryProblem::Read(_),
                    ..
                }
            ),
            "{error:?}"
        );
        scratch.assert_nothing_written();
    }

    #[test]
    fn a_failure_after_files_were_written_leaves_no_version_folder() {
        let scratch = Scratch::new("late-failure");
        // Every check before writing passes; the last entry of the last APK lies about its size, so the failure
        // comes after the base's files and the library are already in the temp folder.
        let mut split = lib_split(
            &split_manifest(GAME, SPLIT),
            &[Entry::File("lib/arm64-v8a/zlast.so", &[1u8; 4096])],
        );
        patch_entry(
            &mut split,
            "lib/arm64-v8a/zlast.so",
            Patch::DeclaredSize(10),
        );
        let base = base_apk(
            &base_manifest(GAME),
            &[
                Entry::File("assets/a.txt", b"a"),
                Entry::File("assets/deep/b.txt", b"b"),
            ],
        );
        let apks = vec![
            scratch.apk("base.apk", &base),
            scratch.apk("split.apk", &split),
        ];
        let error = scratch.extract(&apks).unwrap_err();
        assert!(
            matches!(error, ExtractError::Entry { apk: 1, .. }),
            "{error:?}"
        );
        assert!(!scratch.version().exists());
        scratch.assert_nothing_written();
    }

    #[test]
    fn unreadable_apk_files_are_refused_and_named_by_position_only() {
        let scratch = Scratch::new("unreadable");
        let mut apks = scratch.game(&[], &[]);
        apks.push(scratch.apks.join("absent.apk"));
        let error = scratch.refused(&apks, &default());
        assert!(
            matches!(error, ExtractError::Open { apk: 2, .. }),
            "{error:?}"
        );
        let text = error.to_string();
        assert!(text.contains("APK 3"), "{text}");
        assert!(
            !text.contains(&*scratch.root.to_string_lossy()) && !text.contains("absent"),
            "{text}"
        );

        apks[2] = scratch.apk("junk.apk", b"this is not a zip file");
        let error = scratch.refused(&apks, &default());
        assert!(
            matches!(error, ExtractError::Zip { apk: 2, .. }),
            "{error:?}"
        );
    }

    #[test]
    fn an_existing_version_folder_is_refused_and_left_untouched() {
        let scratch = Scratch::new("existing");
        let apks = scratch.game(&[], &[]);
        fs::create_dir_all(scratch.version()).unwrap();
        let error = scratch.extract(&apks).unwrap_err();
        assert!(
            matches!(error, ExtractError::VersionExists { .. }),
            "{error:?}"
        );
        assert_eq!(fs::read_dir(scratch.version()).unwrap().count(), 0);

        fs::write(scratch.version().join("keep.txt"), b"mine").unwrap();
        let error = scratch.extract(&apks).unwrap_err();
        assert!(
            matches!(&error, ExtractError::VersionExists { version } if version == VERSION_NAME),
            "{error:?}"
        );
        assert_eq!(files(&scratch.version()).len(), 1);
        assert_eq!(
            fs::read(scratch.version().join("keep.txt")).unwrap(),
            b"mine"
        );
        assert_eq!(scratch.versions_listing(), vec![VERSION_NAME.to_owned()]);
    }

    #[test]
    fn a_leftover_temp_folder_from_an_interrupted_run_is_not_a_version_and_does_not_block() {
        let scratch = Scratch::new("interrupted");
        // What a run killed half way leaves: a temp folder next to where the version would go, never the version.
        let leftover = scratch
            .versions()
            .join(format!(".extract-{VERSION_NAME}-1-1"));
        fs::create_dir_all(leftover.join("assets")).unwrap();
        fs::write(leftover.join("assets/a.txt"), b"half").unwrap();
        assert!(!scratch.version().exists());

        let path = scratch
            .extract(&scratch.game(&[Entry::File("assets/a.txt", b"a")], &[]))
            .unwrap();
        assert_eq!(fs::read(path.join("assets/a.txt")).unwrap(), b"a");
        assert_eq!(fs::read(leftover.join("assets/a.txt")).unwrap(), b"half");
    }
}
