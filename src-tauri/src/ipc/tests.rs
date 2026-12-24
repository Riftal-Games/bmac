use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use launcher_core::apk::MANIFEST_ENTRY;
use launcher_core::apk::extract::{EntryProblem, ExtractError, GAME_LIBRARY, NameProblem};
use launcher_core::apk::manifest::ManifestError;
use launcher_core::apk::{self, ApkError};
use launcher_core::content::archive::ArchiveError;
use launcher_core::content::{ContentError, CopyError, ItemKind};
use launcher_core::endpoints::Google;
use launcher_core::google::auth::{AuthError, Refusal};
use launcher_core::google::play::PlayError;
use launcher_core::google::play::delivery::DeliveryError;
use launcher_core::google::signin::WINDOW_LABEL;
use launcher_core::http::{Http, HttpError};
use launcher_core::install::{self, InstallError, ReadyError};
use launcher_core::installed::{DeleteError, InstalledError};
use launcher_core::keychain::{self, Backend, Key, Secret};
use launcher_core::launch::{HashedFile, LaunchError, Role};
use launcher_core::launch_files::{Archive, FetchError, LaunchFiles};
use launcher_core::profiles::{BadWindowSize, DeleteDataError, DuplicateError, ProfileError};
use launcher_core::version_import::{ApkImportError, ImportError, ItemProblem, NotAVersion};
use launcher_core::versiondb::VersionDbError;
use serde_json::json;

use super::{ApkImportFailure, ErrorKind, MAIN_WINDOW, Tokens, main_only};

#[test]
fn only_the_main_window_may_call_a_command() {
    assert_eq!(main_only(MAIN_WINDOW), Ok(()));
    for label in [WINDOW_LABEL, "Main", "main ", "", "other"] {
        assert_eq!(main_only(label), Err(ErrorKind::Forbidden), "{label:?}");
    }
    assert_eq!(
        serde_json::to_value(ErrorKind::Forbidden).unwrap(),
        json!("forbidden")
    );
}

#[test]
fn every_command_shares_one_store() {
    let tokens = Tokens::new(Ok(Backend::Memory));
    let first = tokens.store().unwrap();
    first
        .set(Key::Email, &Secret::new("player@example.test"))
        .unwrap();
    let second = tokens.store().unwrap();
    assert_eq!(
        second
            .get(Key::Email)
            .unwrap()
            .map(|email| email.expose().to_owned()),
        Some("player@example.test".to_owned())
    );
    let broken = Tokens::new(Err(keychain::Error::UnknownStore));
    assert_eq!(broken.store().err(), Some(keychain::Error::UnknownStore));
}

#[test]
fn error_kinds_are_fixed_snake_case_strings() {
    let kinds = [
        (
            ErrorKind::from(PlayError::TermsNotAccepted),
            "terms_not_accepted",
        ),
        (ErrorKind::from(PlayError::NotCheckedIn), "not_checked_in"),
        (ErrorKind::from(PlayError::TermsChanged), "terms_changed"),
        (
            ErrorKind::from(VersionDbError::NotListed),
            "unknown_version",
        ),
        (ErrorKind::from(PlayError::NoEmail), "not_signed_in"),
        (
            ErrorKind::from(PlayError::Refused("Google's own words".to_owned())),
            "refused",
        ),
        (ErrorKind::Busy, "busy"),
        (ErrorKind::from(ProfileError::BadName), "bad_profile_name"),
        (
            ErrorKind::from(ProfileError::UnknownId { id: "p9".into() }),
            "unknown_profile",
        ),
        (ErrorKind::from(BadWindowSize), "bad_window_size"),
        (ErrorKind::UnknownItem, "unknown_item"),
        (ErrorKind::from(ProfileError::LastProfile), "last_profile"),
        (ErrorKind::TimedOut, "timed_out"),
        (ErrorKind::NoVersion, "no_version"),
        (ErrorKind::NotInstalled, "not_installed"),
        (ErrorKind::NoRecipe, "no_recipe"),
        (ErrorKind::EngineMissing, "engine_missing"),
        (ErrorKind::FilesMissing, "files_missing"),
        (ErrorKind::FilesWrong, "files_wrong"),
        (ErrorKind::Playing, "playing"),
        (ErrorKind::NotContent, "not_content"),
        (ErrorKind::UnsupportedContent, "unsupported_content"),
        (ErrorKind::TooLarge, "too_large"),
    ];
    for (kind, text) in kinds {
        assert_eq!(serde_json::to_value(kind).unwrap(), json!(text));
    }
}

#[test]
fn every_profile_error_is_a_fixed_kind() {
    let disk = || io::Error::from(io::ErrorKind::PermissionDenied);
    let errors = [
        (ProfileError::BadName, "bad_profile_name"),
        (ProfileError::BadVersion, "bad_name"),
        (
            ProfileError::UnknownId {
                id: "p9".to_owned(),
            },
            "unknown_profile",
        ),
        (ProfileError::LastProfile, "last_profile"),
        (ProfileError::LinkedFolder, "disk"),
        (ProfileError::LinkedFile, "disk"),
        (ProfileError::Read(disk()), "disk"),
        (ProfileError::Write(disk()), "disk"),
        (ProfileError::Versions(InstalledError::Read(disk())), "disk"),
        (
            ProfileError::Invalid("the file's own words".to_owned()),
            "unusable",
        ),
        (ProfileError::NewerSchema { schema: 2 }, "unusable"),
    ];
    for (error, text) in errors {
        let shown = error.to_string();
        assert_eq!(
            serde_json::to_value(ErrorKind::from(error)).unwrap(),
            json!(text),
            "{shown}"
        );
    }
}

#[test]
fn every_duplicate_error_is_a_fixed_kind() {
    let disk = || io::Error::from(io::ErrorKind::PermissionDenied);
    let path = || PathBuf::from("/Users/player/bmac/game-running.json");
    let content = |error| DuplicateError::Copy(CopyError::Content(error));
    let errors = [
        (
            DuplicateError::Profiles(ProfileError::UnknownId {
                id: "p9".to_owned(),
            }),
            "unknown_profile",
        ),
        (
            DuplicateError::Profiles(ProfileError::NewerSchema { schema: 3 }),
            "unusable",
        ),
        (DuplicateError::Profiles(ProfileError::Read(disk())), "disk"),
        (
            DuplicateError::Profiles(ProfileError::Write(disk())),
            "disk",
        ),
        (
            DuplicateError::Claim(LaunchError::Playing {
                profile: "p1".to_owned(),
            }),
            "playing",
        ),
        (
            DuplicateError::Claim(LaunchError::ProcessCheck(disk())),
            "disk",
        ),
        (
            DuplicateError::Claim(LaunchError::LinkedRunningRecord(path())),
            "disk",
        ),
        (
            DuplicateError::Claim(LaunchError::BadRunningRecord {
                path: path(),
                reason: "the file's own words".to_owned(),
            }),
            "disk",
        ),
        (
            DuplicateError::Claim(LaunchError::Write {
                path: path(),
                source: disk(),
            }),
            "disk",
        ),
        (DuplicateError::Copy(CopyError::Changed), "changed"),
        (
            DuplicateError::Copy(CopyError::Uncopyable {
                item: "minecraftWorlds/w1/linked".to_owned(),
            }),
            "uncopyable",
        ),
        (
            content(ContentError::LinkedFolder {
                folder: "minecraftWorlds",
            }),
            "uncopyable",
        ),
        (content(ContentError::Read(disk())), "disk"),
        (content(ContentError::Write(disk())), "folder_unwritable"),
        (
            content(ContentError::Write(io::Error::from(
                io::ErrorKind::StorageFull,
            ))),
            "no_space",
        ),
        (
            content(ContentError::Write(io::Error::from(
                io::ErrorKind::QuotaExceeded,
            ))),
            "no_space",
        ),
    ];
    for (error, text) in errors {
        let shown = error.to_string();
        assert_eq!(
            serde_json::to_value(ErrorKind::from(error)).unwrap(),
            json!(text),
            "{shown}"
        );
    }
}

#[test]
fn every_error_of_a_profile_delete_with_data_is_a_fixed_kind() {
    let disk = || io::Error::from(io::ErrorKind::PermissionDenied);
    let errors = [
        (
            DeleteDataError::Profiles(ProfileError::LastProfile),
            "last_profile",
        ),
        (
            DeleteDataError::Profiles(ProfileError::Write(disk())),
            "disk",
        ),
        (
            DeleteDataError::Claim(LaunchError::Playing {
                profile: "p1".to_owned(),
            }),
            "playing",
        ),
        (
            DeleteDataError::Claim(LaunchError::ProcessCheck(disk())),
            "disk",
        ),
        (
            DeleteDataError::LinkedFolder {
                folder: "profile-data/p1".to_owned(),
            },
            "folder_unwritable",
        ),
        (DeleteDataError::Move(disk()), "folder_unwritable"),
        (
            DeleteDataError::Move(io::Error::from(io::ErrorKind::StorageFull)),
            "no_space",
        ),
        (
            DeleteDataError::Move(io::Error::from(io::ErrorKind::QuotaExceeded)),
            "no_space",
        ),
        (DeleteDataError::Leftover(disk()), "disk"),
        (DeleteDataError::NotMoved(disk()), "disk"),
    ];
    for (error, text) in errors {
        let shown = error.to_string();
        assert_eq!(
            serde_json::to_value(ErrorKind::from(error)).unwrap(),
            json!(text),
            "{shown}"
        );
    }
}

#[test]
fn every_delete_error_is_a_fixed_kind() {
    let disk = || io::Error::from(io::ErrorKind::PermissionDenied);
    let path = || PathBuf::from("/Users/player/bmac/game-running.json");
    let errors = [
        (DeleteError::BadName, "bad_name"),
        (
            DeleteError::NotInstalled {
                version: "1.26.71.1".to_owned(),
            },
            "unknown_version",
        ),
        (
            DeleteError::LinkedFolder { folder: "versions" },
            "folder_unwritable",
        ),
        (DeleteError::List(InstalledError::Read(disk())), "disk"),
        (
            DeleteError::Claim(LaunchError::Playing {
                profile: "p1".to_owned(),
            }),
            "playing",
        ),
        (
            DeleteError::Claim(LaunchError::ProcessCheck(disk())),
            "disk",
        ),
        (
            DeleteError::Claim(LaunchError::LinkedRunningRecord(path())),
            "disk",
        ),
        (
            DeleteError::Claim(LaunchError::Write {
                path: path(),
                source: disk(),
            }),
            "disk",
        ),
        (DeleteError::InUse, "busy"),
        (DeleteError::Write(disk()), "folder_unwritable"),
        (
            DeleteError::Leftover {
                version: "1.26.71.1".to_owned(),
                source: disk(),
            },
            "disk",
        ),
    ];
    for (error, text) in errors {
        let shown = error.to_string();
        assert_eq!(
            serde_json::to_value(ErrorKind::from(error)).unwrap(),
            json!(text),
            "{shown}"
        );
    }
}

#[test]
fn every_content_error_is_a_fixed_kind() {
    let disk = || io::Error::from(io::ErrorKind::PermissionDenied);
    let archive = |error| ContentError::Archive(Box::new(error));
    let errors = [
        (
            ContentError::UnknownProfile {
                id: "p9".to_owned(),
            },
            "unknown_profile",
        ),
        (
            ContentError::LinkedFolder {
                folder: "profile-data",
            },
            "disk",
        ),
        (
            ContentError::LinkedFolder {
                folder: "minecraftWorlds",
            },
            "disk",
        ),
        (ContentError::Read(disk()), "disk"),
        (
            ContentError::Profiles(ProfileError::Invalid("the file's own words".to_owned())),
            "unusable",
        ),
        (
            ContentError::Profiles(ProfileError::NewerSchema { schema: 2 }),
            "unusable",
        ),
        (ContentError::Profiles(ProfileError::Read(disk())), "disk"),
        (ContentError::Profiles(ProfileError::LinkedFile), "disk"),
        (
            ContentError::UnknownItem {
                kind: ItemKind::World,
                id: "w9".to_owned(),
            },
            "unknown_item",
        ),
        (ContentError::NotContent, "not_content"),
        (ContentError::RepeatedPack, "not_content"),
        (ContentError::Unsupported, "unsupported_content"),
        (ContentError::Playing, "playing"),
        (ContentError::GameCheck("ps failed".to_owned()), "disk"),
        (ContentError::Write(disk()), "folder_unwritable"),
        (
            ContentError::Write(io::Error::from(io::ErrorKind::StorageFull)),
            "no_space",
        ),
        (
            ContentError::Write(io::Error::from(io::ErrorKind::QuotaExceeded)),
            "no_space",
        ),
        (archive(ArchiveError::Open(disk())), "disk"),
        (archive(ArchiveError::DuplicateNames), "unusable"),
        (
            archive(ArchiveError::Entry {
                entry: 0,
                problem: EntryProblem::Encrypted,
            }),
            "unusable",
        ),
        (archive(ArchiveError::Collision { entry: 1 }), "unusable"),
        (
            archive(ArchiveError::TooManyEntries { limit: 1 }),
            "too_large",
        ),
        (
            archive(ArchiveError::TooManyFolders { limit: 1 }),
            "too_large",
        ),
        (
            archive(ArchiveError::DirectoryTooLarge { limit: 1 }),
            "too_large",
        ),
        (
            archive(ArchiveError::FileTooLarge { entry: 0, limit: 1 }),
            "too_large",
        ),
        (archive(ArchiveError::TooLarge { limit: 1 }), "too_large"),
        // launcher-core gives these their own variants, not a boxed error.
        (
            archive(ArchiveError::Content(ContentError::Playing)),
            "playing",
        ),
        (archive(ArchiveError::NotAFile), "not_content"),
        (
            archive(ArchiveError::Write(io::Error::from(
                io::ErrorKind::StorageFull,
            ))),
            "no_space",
        ),
    ];
    for (error, text) in errors {
        let shown = error.to_string();
        assert_eq!(
            serde_json::to_value(ErrorKind::from(error)).unwrap(),
            json!(text),
            "{shown}"
        );
    }
}

#[test]
fn every_version_import_error_is_a_fixed_kind() {
    let disk = || io::Error::from(io::ErrorKind::PermissionDenied);
    let item = |problem| ImportError::Item {
        item: "assets/players-own.json".to_owned(),
        problem,
    };
    let errors = [
        (ImportError::Open(disk()), "disk"),
        (
            ImportError::Read {
                item: "assets/players-own.json".to_owned(),
                error: disk(),
            },
            "disk",
        ),
        (NotAVersion::NotAFolder.into(), "not_a_version"),
        (NotAVersion::NoManifest.into(), "not_a_version"),
        (
            NotAVersion::NotAGame {
                package: "com.example.players.own".to_owned(),
            }
            .into(),
            "not_a_version",
        ),
        (
            NotAVersion::Manifest(ManifestError::TooLarge { size: 1 }).into(),
            "not_a_version",
        ),
        (NotAVersion::SplitManifest.into(), "not_a_version"),
        (NotAVersion::NoVersionName.into(), "not_a_version"),
        (NotAVersion::BadVersionName.into(), "not_a_version"),
        (NotAVersion::NoAssets.into(), "not_a_version"),
        (NotAVersion::NoGameLibrary.into(), "not_a_version"),
        (item(ItemProblem::Symlink), "uncopyable"),
        (item(ItemProblem::WrongType), "uncopyable"),
        (
            item(ItemProblem::Name(NameProblem::Backslash)),
            "uncopyable",
        ),
        (item(ItemProblem::Collision), "uncopyable"),
        (ImportError::TooManyFiles { limit: 1 }, "too_large"),
        (ImportError::TooLarge { limit: 1 }, "too_large"),
        (
            ImportError::AlreadyInstalled {
                version: "1.26.71.1".to_owned(),
            },
            "already_installed",
        ),
        (ImportError::Overlaps, "own_folder"),
        (
            ImportError::LinkedFolder { folder: "versions" },
            "folder_unwritable",
        ),
        (ImportError::Changed, "changed"),
        (ImportError::InUse, "busy"),
        (ImportError::Write(disk()), "folder_unwritable"),
        (
            ImportError::Write(io::Error::from(io::ErrorKind::StorageFull)),
            "no_space",
        ),
        (
            ImportError::Write(io::Error::from(io::ErrorKind::QuotaExceeded)),
            "no_space",
        ),
    ];
    for (error, text) in errors {
        let shown = error.to_string();
        assert_eq!(
            serde_json::to_value(ErrorKind::from(error)).unwrap(),
            json!(text),
            "{shown}"
        );
    }
}

fn disk() -> io::Error {
    io::ErrorKind::PermissionDenied.into()
}

/// Checks the whole of what the UI gets: `file` is null with every kind but `missing_apk`.
fn assert_apk_failures(errors: Vec<(ApkImportError, &str)>) {
    for (error, text) in errors {
        let shown = format!("{error:?}");
        assert_eq!(
            json!(ApkImportFailure::from(error)),
            json!({ "kind": text, "file": null }),
            "{shown}"
        );
    }
}

#[test]
fn every_way_apks_are_no_usable_set_is_a_fixed_kind() {
    let Err(ApkError::Zip(not_a_zip)) = apk::read_info_from(io::Cursor::new(b"not a zip")) else {
        panic!("nine bytes were read as an APK");
    };
    let Err(ApkError::Zip(unreadable)) = apk::read_info_from(io::Cursor::new(b"")) else {
        panic!("no bytes were read as an APK");
    };
    let entry = |problem| ExtractError::Entry {
        apk: 0,
        entry: 0,
        problem,
    };
    let version = || "1.26.71.1".to_owned();
    let errors = [
        (ExtractError::NoApks, "internal"),
        (
            ExtractError::Open {
                apk: 0,
                error: disk(),
            },
            "disk",
        ),
        (
            ExtractError::Zip {
                apk: 0,
                error: not_a_zip,
            },
            "bad_apk",
        ),
        (
            ExtractError::Manifest {
                apk: 0,
                error: ApkError::NoManifest,
            },
            "bad_apk",
        ),
        (ExtractError::DuplicateNames { apk: 0 }, "bad_apk"),
        (ExtractError::NoVersionName, "bad_apk"),
        (ExtractError::Collision { apk: 0, entry: 0 }, "bad_apk"),
        (entry(EntryProblem::Name(NameProblem::Backslash)), "bad_apk"),
        (entry(EntryProblem::Symlink), "bad_apk"),
        (entry(EntryProblem::SpecialFile), "bad_apk"),
        (entry(EntryProblem::DirectoryWithData), "bad_apk"),
        (entry(EntryProblem::Encrypted), "bad_apk"),
        (entry(EntryProblem::Compression), "bad_apk"),
        (entry(EntryProblem::SizeMismatch), "bad_apk"),
        (entry(EntryProblem::Read(unreadable)), "bad_apk"),
        (
            entry(EntryProblem::TooLarge { size: 2, limit: 1 }),
            "too_large",
        ),
        (ExtractError::TooManyEntries { limit: 1 }, "too_large"),
        (ExtractError::TooLarge { limit: 1 }, "too_large"),
        (ExtractError::SeveralBases, "mixed_apks"),
        (ExtractError::RepeatedSplit { apk: 1 }, "mixed_apks"),
        (ExtractError::MixedPackage { apk: 1 }, "mixed_apks"),
        (ExtractError::MixedVersionCode { apk: 1 }, "mixed_apks"),
        (
            ExtractError::NotAGame {
                package: "com.example.players.own".to_owned(),
            },
            "other_app",
        ),
        (
            ExtractError::VersionExists { version: version() },
            "already_installed",
        ),
        (
            ExtractError::LinkedFolder { folder: "versions" },
            "folder_unwritable",
        ),
        (ExtractError::Write(disk()), "folder_unwritable"),
        (
            ExtractError::Write(io::ErrorKind::StorageFull.into()),
            "no_space",
        ),
    ];
    let mut errors: Vec<_> = errors
        .into_iter()
        .map(|(error, text)| (ApkImportError::Apks(error), text))
        .collect();
    errors.extend([
        (
            ApkImportError::OtherApp {
                package: "com.example.players.own".to_owned(),
            },
            "other_app",
        ),
        (
            ApkImportError::BadVersionCode { version_code: 0 },
            "bad_apk",
        ),
        (
            ApkImportError::Import(NotAVersion::BadVersionName.into()),
            "bad_apk",
        ),
        (
            ApkImportError::Import(ImportError::AlreadyInstalled { version: version() }),
            "already_installed",
        ),
        (ApkImportError::Import(ImportError::Overlaps), "own_folder"),
        (ApkImportError::Import(ImportError::Changed), "changed"),
        (ApkImportError::Import(ImportError::InUse), "busy"),
        (
            ApkImportError::Import(ImportError::LinkedFolder { folder: "versions" }),
            "folder_unwritable",
        ),
        (
            ApkImportError::Import(ImportError::Write(disk())),
            "folder_unwritable",
        ),
        (
            ApkImportError::Import(ImportError::Write(io::ErrorKind::StorageFull.into())),
            "no_space",
        ),
    ]);
    assert_apk_failures(errors);
}

#[test]
fn a_missing_apk_is_named_as_a_download_calls_it() {
    let offered = ApkImportError::MissingSplit {
        split: "install_pack".to_owned(),
        file: "split_install_pack.apk".to_owned(),
    };
    for (error, file) in [
        (offered, "split_install_pack.apk"),
        (ApkImportError::Apks(ExtractError::NoBase), "base.apk"),
        (
            ApkImportError::Apks(ExtractError::NoGameLibrary),
            "split_config.arm64_v8a.apk",
        ),
    ] {
        assert_eq!(
            json!(ApkImportFailure::from(error)),
            json!({ "kind": "missing_apk", "file": file })
        );
    }
}

#[test]
fn every_outcome_of_the_licence_check_but_an_offer_is_a_fixed_kind() {
    let store = || keychain::Error::UnknownStore;
    let play = [
        (PlayError::NotSignedIn, "not_signed_in"),
        (PlayError::NoEmail, "not_signed_in"),
        (PlayError::NotCheckedIn, "not_signed_in"),
        (PlayError::TermsNotAccepted, "terms_not_accepted"),
        (PlayError::TermsChanged, "terms_changed"),
        (
            PlayError::Refused("Google's own words".to_owned()),
            "refused",
        ),
        (PlayError::Unreadable, "unusable"),
        (PlayError::Missing("toc answer"), "unusable"),
        (PlayError::Store(store()), "store"),
        (
            PlayError::ServiceToken(AuthError::Refused(Refusal::BadAuthentication)),
            "not_signed_in",
        ),
        (
            PlayError::ServiceToken(AuthError::Refused(Refusal::MissingDroidguard)),
            "refused",
        ),
        (
            PlayError::ServiceToken(AuthError::Refused(Refusal::Other)),
            "refused",
        ),
        (
            PlayError::ServiceToken(AuthError::Missing("Auth")),
            "unusable",
        ),
        (PlayError::ServiceToken(AuthError::Store(store())), "store"),
        (PlayError::Http(HttpError::Status(401)), "not_signed_in"),
    ];
    let http = [
        (HttpError::Connect, "network"),
        (HttpError::Timeout, "network"),
        (HttpError::Tls, "network"),
        (HttpError::Io(io::ErrorKind::ConnectionReset), "network"),
        (HttpError::Status(503), "unusable"),
        (HttpError::TooLarge, "unusable"),
        (HttpError::InvalidUrl, "unusable"),
        (HttpError::NotHttps, "unusable"),
        (HttpError::Other, "unusable"),
    ];
    let http = http.into_iter().flat_map(|(error, text)| {
        [
            (PlayError::Http(error.clone()), text),
            (PlayError::ServiceToken(AuthError::Http(error)), text),
        ]
    });
    let mut errors = vec![
        (DeliveryError::NotOffered { status: Some(3) }, "not_offered"),
        (
            DeliveryError::BadPlan("it is for another version"),
            "unusable",
        ),
    ];
    for (error, text) in play.into_iter().chain(http) {
        errors.push((DeliveryError::Setup(error.clone()), text));
        errors.push((DeliveryError::Request(error), text));
    }
    let errors = errors.into_iter();
    assert_apk_failures(
        errors
            .map(|(error, text)| (ApkImportError::Licence(error), text))
            .collect(),
    );
}

/// A 401 is about the account's sign-in, not the network, for Google Play's setup and terms as for a download.
#[test]
fn a_401_from_google_play_asks_for_a_sign_in() {
    for (status, text) in [(401, "not_signed_in"), (503, "network")] {
        let error = || PlayError::Http(HttpError::Status(status));
        assert_eq!(json!(ErrorKind::from(error())), json!(text), "{status}");
        for error in [
            DeliveryError::Setup(error()),
            DeliveryError::Request(error()),
        ] {
            let launch_file = FetchError::Plan {
                role: Role::PlayFab,
                file: "libmaesdk.so",
                error: error.clone(),
            };
            for error in [
                ReadyError::Version(InstallError::Plan(error)),
                ReadyError::LaunchFiles(launch_file),
            ] {
                assert_eq!(json!(ErrorKind::from(error)), json!(text), "{status}");
            }
        }
    }
}

/// The one call the app downloads with fails before any request, so the addresses here lead nowhere.
#[test]
fn a_download_another_bmac_already_runs_is_busy() {
    const VERSION: &str = "1.26.71.1";
    const NOWHERE: &str = "http://127.0.0.1:9";
    const MOD: &str = "mods/libmcpelauncher-updates.so";
    let data = std::env::temp_dir().join(format!("bmac-ipc-busy-{}", std::process::id()));
    let sha256 = "0".repeat(64);
    let launch_files = LaunchFiles::from_parts(
        vec![Archive {
            name: "mod.so".to_owned(),
            url: format!("{NOWHERE}/mod.so"),
            size: 10,
            sha256: sha256.clone(),
            folder: None,
            entries: Vec::new(),
            file: Some(MOD.to_owned()),
        }],
        &[HashedFile {
            role: Role::CompatibilityMod,
            file: MOD,
            sha256,
            size: Some(10),
        }],
        Vec::new(),
    )
    .unwrap();
    let download = || {
        let error = install::make_ready(
            &Http::new(),
            &Google {
                base: NOWHERE.to_owned(),
            },
            &*Backend::Memory.open(),
            &data,
            VERSION,
            972_607_101,
            &launch_files,
            &mut |_| {},
            &AtomicBool::new(false),
        )
        .unwrap_err();
        (format!("{error:?}"), json!(ErrorKind::from(error)))
    };

    let folder = data.join("downloads").join(VERSION);
    fs::create_dir_all(&folder).unwrap();
    let held = File::open(&folder).unwrap();
    held.try_lock().unwrap();
    let not_installed = download();
    for file in [GAME_LIBRARY, MANIFEST_ENTRY] {
        let path = data.join("versions").join(VERSION).join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "").unwrap();
    }
    let installed = download();
    held.unlock().unwrap();

    let archives = data.join("downloads/.launch-files");
    fs::create_dir_all(&archives).unwrap();
    let part = File::create(archives.join("mod.so.part")).unwrap();
    part.try_lock().unwrap();
    let launch_file = download();
    fs::remove_dir_all(&data).unwrap();

    for (case, (error, kind)) in [
        ("a version", not_installed),
        ("an installed version's launch files", installed),
        ("one launch file", launch_file),
    ] {
        assert!(error.contains("InUse"), "{case}: {error}");
        assert_eq!(kind, json!("busy"), "{case}: {error}");
    }
}

/// The app's command sources, without their test files.
const SOURCES: [(&str, &str); 7] = [
    ("lib.rs", include_str!("../lib.rs")),
    ("google.rs", include_str!("../google.rs")),
    ("download.rs", include_str!("../download.rs")),
    ("profiles.rs", include_str!("../profiles.rs")),
    ("game.rs", include_str!("../game.rs")),
    ("content.rs", include_str!("../content.rs")),
    ("version_import.rs", include_str!("../version_import.rs")),
];

struct Command {
    name: String,
    /// The parameter holding the window that called.
    caller: String,
    /// The first line of the body.
    first: String,
}

/// Every `#[tauri::command]` function.
fn commands() -> Vec<Command> {
    let mut found = Vec::new();
    for (file, source) in SOURCES {
        for item in source.split("#[tauri::command]\n").skip(1) {
            let name = item
                .split("fn ")
                .nth(1)
                .and_then(|rest| rest.split('(').next())
                .unwrap_or_else(|| panic!("no fn after a command attribute in {file}"));
            let (signature, body) = item
                .split_once(" {\n")
                .unwrap_or_else(|| panic!("no body for {name} in {file}"));
            let caller = signature
                .split_once(": WebviewWindow")
                .and_then(|(before, _)| before.rsplit(['(', ' ']).next())
                .unwrap_or_else(|| panic!("no calling window for {name} in {file}"));
            let first = body.lines().next().unwrap_or_default().trim();
            found.push(Command {
                name: name.to_owned(),
                caller: caller.to_owned(),
                first: first.to_owned(),
            });
        }
    }
    found
}

/// The quoted names in the part of `text` between `start` and the next `end`, in order.
fn names_between<'a>(text: &'a str, start: &str, end: &str) -> Vec<&'a str> {
    let list = text
        .split_once(start)
        .and_then(|(_, rest)| rest.split_once(end))
        .map(|(list, _)| list)
        .unwrap_or_else(|| panic!("no {start:?} list"));
    list.split(['\n', ','])
        .map(|line| line.trim().trim_matches('"'))
        .filter(|name| !name.is_empty() && !name.starts_with("//"))
        .collect()
}

#[test]
fn every_command_checks_the_window_before_anything_else() {
    let commands = commands();
    assert!(commands.len() >= 16, "{} commands", commands.len());
    for Command {
        name,
        caller,
        first,
    } in &commands
    {
        assert!(
            first.starts_with(&format!("ipc::main_only({caller}.label())")),
            "{name} starts with {first:?}"
        );
    }
}

#[test]
fn build_rs_permissions_and_the_handler_list_name_the_same_commands() {
    let mut defined: Vec<String> = commands().into_iter().map(|command| command.name).collect();
    defined.sort();
    let lib = include_str!("../lib.rs");
    let mut handled: Vec<&str> = names_between(lib, "generate_handler![", "]")
        .into_iter()
        .map(|path| path.rsplit("::").next().unwrap())
        .collect();
    handled.sort();
    let mut declared = names_between(include_str!("../../build.rs"), "= &[", "];");
    declared.sort();
    let mut granted: Vec<String> = names_between(
        include_str!("../../permissions/main-window.toml"),
        "permissions = [",
        "]",
    )
    .into_iter()
    .map(|permission| permission.trim_start_matches("allow-").replace('-', "_"))
    .collect();
    granted.sort();
    assert_eq!(handled, defined);
    assert_eq!(declared, defined);
    assert_eq!(granted, defined);
}

/// Every file under `folder` with its text, in the folders below it too.
fn texts_under(folder: &Path) -> Vec<(PathBuf, String)> {
    let mut found = Vec::new();
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.extend(texts_under(&path));
        } else {
            let text = fs::read_to_string(&path).unwrap();
            found.push((path, text));
        }
    }
    found
}

#[test]
fn no_capability_grants_a_dialog_or_fs_permission() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files: Vec<(PathBuf, String)> = ["capabilities", "capabilities-e2e", "permissions"]
        .into_iter()
        .flat_map(|folder| texts_under(&root.join(folder)))
        .collect();
    let config = root.join("tauri.conf.json");
    files.push((config.clone(), fs::read_to_string(config).unwrap()));
    for expected in [
        "capabilities/default.json",
        "capabilities-e2e/wdio.json",
        "permissions/main-window.toml",
    ] {
        assert!(
            files.iter().any(|(path, _)| path.ends_with(expected)),
            "{expected} was not checked"
        );
    }
    for (path, text) in files {
        for plugin in ["dialog:", "fs:"] {
            assert!(
                !text.contains(plugin),
                "{} grants a {plugin} permission",
                path.display()
            );
        }
    }
}
