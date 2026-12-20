use std::fs;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use launcher_core::apk::MANIFEST_ENTRY;
use launcher_core::apk::extract::{ExtractError, GAME_LIBRARY};
use launcher_core::apk::remote::RemoteZipError;
use launcher_core::download::DownloadError;
use launcher_core::endpoints::Endpoints;
use launcher_core::google::auth::{AuthError, Refusal};
use launcher_core::google::play::PlayError;
use launcher_core::google::play::delivery::DeliveryError;
use launcher_core::install::{InstallError, ReadyError};
use launcher_core::launch::Role;
use launcher_core::launch_files::{ArchiveProblem, FetchError};
use launcher_core::paths;
use serde_json::json;

use super::{versions_installed_from, versions_remote_from};
use crate::ipc::ErrorKind;

// Hand-written list in the upstream format, in file order (oldest first). Not copied from the versiondb repo.
const LIST: &str = concat!(
    r#"[[971906301,"1.19.63.01",0],[972107003,"1.21.70.03",0],[972107020,"1.21.70.20",1],"#,
    r#"[972107201,"1.21.72.01",0],[972108003,"1.21.80.3",0,972108099],[972607101,"1.26.71.1",0]]"#,
);
const LIST_PATH: &str = "/versions.arm64-v8a.json.min";

fn endpoints_at(base: String) -> Endpoints {
    Endpoints { versiondb: base }
}

fn serve_list() -> mockito::ServerGuard {
    let mut server = mockito::Server::new();
    server.mock("GET", LIST_PATH).with_body(LIST).create();
    server
}

#[test]
fn return_value_serialises_to_name_code_beta_runs_on_this_mac_objects() {
    let server = serve_list();
    let versions =
        tauri::async_runtime::block_on(versions_remote_from(endpoints_at(server.url()), true))
            .unwrap();
    assert_eq!(
        serde_json::to_value(&versions).unwrap(),
        json!([
            {"name": "1.26.71.1", "code": 972607101, "beta": false, "runs_on_this_mac": true},
            {"name": "1.21.80.3", "code": 972108003, "beta": false, "runs_on_this_mac": false},
            {"name": "1.21.72.01", "code": 972107201, "beta": false, "runs_on_this_mac": false},
            {"name": "1.21.70.20", "code": 972107020, "beta": true, "runs_on_this_mac": false},
            {"name": "1.21.70.03", "code": 972107003, "beta": false, "runs_on_this_mac": false},
            {"name": "1.19.63.01", "code": 971906301, "beta": false, "runs_on_this_mac": false},
        ])
    );
}

#[test]
fn without_all_returns_only_releases_bmac_can_launch() {
    let server = serve_list();
    let versions =
        tauri::async_runtime::block_on(versions_remote_from(endpoints_at(server.url()), false))
            .unwrap();
    let names: Vec<&str> = versions.iter().map(|version| version.name()).collect();
    assert_eq!(names, ["1.26.71.1"]);
}

#[test]
fn refused_connection_is_the_network_kind() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    drop(listener);
    let base = format!("http://{addr}");
    let error =
        tauri::async_runtime::block_on(versions_remote_from(endpoints_at(base), true)).unwrap_err();
    assert_eq!(error, ErrorKind::Network);
    assert_eq!(serde_json::to_value(error).unwrap(), json!("network"));
}

#[test]
fn malformed_list_is_the_unusable_kind_without_its_contents() {
    let mut server = mockito::Server::new();
    server
        .mock("GET", LIST_PATH)
        .with_body(r#"[[1,"1.0",0],"leaky-body-text"]"#)
        .create();
    let error =
        tauri::async_runtime::block_on(versions_remote_from(endpoints_at(server.url()), true))
            .unwrap_err();
    assert_eq!(serde_json::to_value(error).unwrap(), json!("unusable"));
}

fn scratch(test: &str) -> PathBuf {
    let dir = std::env::temp_dir()
        .join(format!("bmac-app-installed-{}", std::process::id()))
        .join(test);
    if dir.exists() {
        fs::remove_dir_all(&dir).unwrap();
    }
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// A version folder as an extraction leaves it, with empty stand-ins for the two files the listing checks.
fn install(data_dir: &Path, name: &str) {
    let folder = paths::versions_dir(data_dir).join(name);
    let library = folder.join(GAME_LIBRARY);
    fs::create_dir_all(library.parent().unwrap()).unwrap();
    fs::write(&library, b"").unwrap();
    fs::write(folder.join(MANIFEST_ENTRY), b"").unwrap();
}

#[test]
fn installed_versions_serialise_to_names_without_paths() {
    let data = scratch("names");
    install(&data, "1.21.9.0");
    install(&data, "1.21.72.01");
    let versions = tauri::async_runtime::block_on(versions_installed_from(data.clone())).unwrap();
    let value = serde_json::to_value(&versions).unwrap();
    assert_eq!(value, json!([{"name": "1.21.72.01"}, {"name": "1.21.9.0"}]));
    let text = value.to_string();
    assert!(!text.contains('/'), "a path reached the UI: {text}");
}

#[test]
fn nothing_installed_is_an_empty_list() {
    let data = scratch("empty");
    let versions = tauri::async_runtime::block_on(versions_installed_from(data)).unwrap();
    assert_eq!(serde_json::to_value(&versions).unwrap(), json!([]));
}

#[test]
fn an_unreadable_versions_folder_is_the_disk_kind() {
    let data = scratch("unreadable");
    install(&data, "1.21.72.01");
    let versions = paths::versions_dir(&data);
    fs::set_permissions(&versions, fs::Permissions::from_mode(0o000)).unwrap();
    let result = tauri::async_runtime::block_on(versions_installed_from(data));
    fs::set_permissions(&versions, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(
        serde_json::to_value(result.unwrap_err()).unwrap(),
        json!("disk")
    );
}

fn install_kind(error: InstallError) -> serde_json::Value {
    serde_json::to_value(ErrorKind::from(error)).unwrap()
}

fn download_failure(error: DownloadError) -> InstallError {
    InstallError::Download {
        file: "base.apk".into(),
        error,
    }
}

#[test]
fn a_linked_folder_is_the_folder_unwritable_kind() {
    let linked = InstallError::LinkedFolder { folder: "versions" };
    assert_eq!(install_kind(linked), json!("folder_unwritable"));
    let extract = InstallError::Extract(ExtractError::LinkedFolder { folder: "data" });
    assert_eq!(install_kind(extract), json!("folder_unwritable"));
}

#[test]
fn a_write_failure_that_is_not_out_of_space_is_the_folder_unwritable_kind() {
    let part = download_failure(DownloadError::Disk(io::ErrorKind::PermissionDenied));
    assert_eq!(install_kind(part), json!("folder_unwritable"));
    let version_folder = InstallError::Extract(ExtractError::Write(io::Error::from(
        io::ErrorKind::ReadOnlyFilesystem,
    )));
    assert_eq!(install_kind(version_folder), json!("folder_unwritable"));
}

#[test]
fn a_write_failure_from_a_full_disk_stays_the_no_space_kind() {
    let part = download_failure(DownloadError::Disk(io::ErrorKind::StorageFull));
    assert_eq!(install_kind(part), json!("no_space"));
    let quota = download_failure(DownloadError::Disk(io::ErrorKind::QuotaExceeded));
    assert_eq!(install_kind(quota), json!("no_space"));
    // ENOSPC, as the OS reports a full disk while the version folder is written.
    let version_folder =
        InstallError::Extract(ExtractError::Write(io::Error::from_raw_os_error(28)));
    assert_eq!(install_kind(version_folder), json!("no_space"));
    let checked = download_failure(DownloadError::NoSpace {
        needed: 2,
        available: 1,
    });
    assert_eq!(install_kind(checked), json!("no_space"));
}

#[test]
fn an_unreadable_free_space_stays_the_disk_kind() {
    let free_space = InstallError::FreeSpace(io::Error::from(io::ErrorKind::PermissionDenied));
    assert_eq!(install_kind(free_space), json!("disk"));
    assert_eq!(
        install_kind(download_failure(DownloadError::FreeSpaceUnknown)),
        json!("disk")
    );
}

fn ready_kind(error: ReadyError) -> serde_json::Value {
    serde_json::to_value(ErrorKind::from(error)).unwrap()
}

const LIBMAESDK: Role = Role::Libmaesdk { from: "1.26.0.2" };

/// `error` as Google Play's setup returns it for the version itself, and for a substitute's version.
fn both_shapes(error: &PlayError) -> [ReadyError; 2] {
    [
        ReadyError::Version(InstallError::Plan(DeliveryError::Setup(error.clone()))),
        ReadyError::LaunchFiles(FetchError::Plan {
            role: LIBMAESDK,
            file: "substitutes/1.26.0.2/libmaesdk.so",
            error: DeliveryError::Setup(error.clone()),
        }),
    ]
}

#[test]
fn every_sign_in_again_failure_is_not_signed_in_for_the_version_and_for_a_launch_file() {
    for error in [
        PlayError::NotSignedIn,
        PlayError::NoEmail,
        PlayError::NotCheckedIn,
        PlayError::ServiceToken(AuthError::Refused(Refusal::BadAuthentication)),
    ] {
        for shape in both_shapes(&error) {
            let text = format!("{shape:?}");
            assert_eq!(ready_kind(shape), json!("not_signed_in"), "{text}");
        }
    }
    let no_account = ReadyError::LaunchFiles(FetchError::SignInNeeded {
        role: LIBMAESDK,
        file: "substitutes/1.26.0.2/libmaesdk.so",
    });
    assert_eq!(ready_kind(no_account), json!("not_signed_in"));
}

#[test]
fn terms_fail_the_same_way_for_the_version_and_for_a_launch_file() {
    for (error, kind) in [
        (PlayError::TermsNotAccepted, "terms_not_accepted"),
        (PlayError::TermsChanged, "terms_changed"),
    ] {
        for shape in both_shapes(&error) {
            let text = format!("{shape:?}");
            assert_eq!(ready_kind(shape), json!(kind), "{text}");
        }
    }
}

#[test]
fn other_account_failures_keep_their_own_kind_in_both_shapes() {
    for (error, kind) in [
        (
            PlayError::ServiceToken(AuthError::Refused(Refusal::MissingDroidguard)),
            "refused",
        ),
        (
            PlayError::Refused("Google's own words".to_owned()),
            "refused",
        ),
        (PlayError::Unreadable, "unusable"),
    ] {
        for shape in both_shapes(&error) {
            let text = format!("{shape:?}");
            assert_eq!(ready_kind(shape), json!(kind), "{text}");
        }
    }
}

fn launch_file_download(error: DownloadError) -> ReadyError {
    ReadyError::LaunchFiles(FetchError::Download {
        archive: "mod.so".to_owned(),
        error,
    })
}

fn substitute_entry(error: RemoteZipError) -> ReadyError {
    ReadyError::LaunchFiles(FetchError::Entry {
        role: LIBMAESDK,
        file: "substitutes/1.26.0.2/libmaesdk.so",
        error,
    })
}

#[test]
fn a_launch_file_that_fails_its_size_or_hash_check_is_check_failed() {
    for error in [
        launch_file_download(DownloadError::HashMismatch),
        launch_file_download(DownloadError::SizeMismatch {
            expected: 2,
            actual: 1,
        }),
        ReadyError::LaunchFiles(FetchError::WrongBuild {
            role: Role::PlayFab,
            file: "mods/patches/libPlayFabMultiplayer.so",
        }),
        substitute_entry(RemoteZipError::SizeMismatch),
        substitute_entry(RemoteZipError::CrcMismatch),
    ] {
        let text = format!("{error:?}");
        assert_eq!(ready_kind(error), json!("check_failed"), "{text}");
    }
}

#[test]
fn a_download_sent_to_a_host_outside_the_list_is_refused() {
    for error in [
        launch_file_download(DownloadError::HostNotAllowed),
        substitute_entry(RemoteZipError::Read(DownloadError::HostNotAllowed)),
        ReadyError::Version(download_failure(DownloadError::HostNotAllowed)),
    ] {
        let text = format!("{error:?}");
        assert_eq!(ready_kind(error), json!("refused"), "{text}");
    }
}

#[test]
fn other_launch_file_failures_map_onto_the_version_downloads_kinds() {
    let write = |kind| {
        ReadyError::LaunchFiles(FetchError::Write {
            path: PathBuf::from("/data/launch-files/mods/libmcpelauncher-updates.so"),
            source: io::Error::from(kind),
        })
    };
    for (error, kind) in [
        (launch_file_download(DownloadError::Cancelled), "cancelled"),
        (substitute_entry(RemoteZipError::Cancelled), "cancelled"),
        (launch_file_download(DownloadError::NotHttps), "network"),
        (
            launch_file_download(DownloadError::NoSpace {
                needed: 2,
                available: 1,
            }),
            "no_space",
        ),
        (write(io::ErrorKind::StorageFull), "no_space"),
        (write(io::ErrorKind::PermissionDenied), "folder_unwritable"),
        (
            ReadyError::LaunchFiles(FetchError::LinkedFolder {
                path: PathBuf::from("/data/launch-files/substitutes"),
            }),
            "folder_unwritable",
        ),
        (
            ReadyError::LaunchFiles(FetchError::Archive {
                archive: "graphics.zip".to_owned(),
                problem: ArchiveProblem::DuplicateNames,
            }),
            "unusable",
        ),
        (substitute_entry(RemoteZipError::NotAZip), "unusable"),
        (
            ReadyError::LaunchFiles(FetchError::Plan {
                role: LIBMAESDK,
                file: "substitutes/1.26.0.2/libmaesdk.so",
                error: DeliveryError::NotOffered { status: None },
            }),
            "not_offered",
        ),
        (
            ReadyError::LaunchFiles(FetchError::ConflictingRecipes {
                file: "mods/libmcpelauncher-updates.so",
            }),
            "internal",
        ),
        (
            ReadyError::Version(InstallError::AlreadyInstalled {
                version: "1.26.71.1".to_owned(),
            }),
            "already_installed",
        ),
    ] {
        let text = format!("{error:?}");
        assert_eq!(ready_kind(error), json!(kind), "{text}");
    }
}
