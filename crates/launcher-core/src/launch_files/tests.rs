// The items marked `cfg(debug_assertions)` serve archives from a plain-http mock server, which only the debug-only
// http override allows. Release test builds leave them out and run the rest.

use std::fs;
#[cfg(debug_assertions)]
use std::io::Read;
use std::io::Write;
#[cfg(debug_assertions)]
use std::net::TcpListener;
#[cfg(debug_assertions)]
use std::path::Path;
use std::path::PathBuf;
#[cfg(debug_assertions)]
use std::sync::atomic::AtomicBool;

#[cfg(debug_assertions)]
use mockito::{Matcher, Server};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use super::*;
#[cfg(debug_assertions)]
use crate::apk::fixture::{Entry as ZipEntry, zip_entries};

const PLAYFAB: &str = "mods/patches/libPlayFabMultiplayer.so";
const ENTRY: &str = "bin/arm64-v8a/libPlayFabMultiplayer.so";
const NAME: &str = "playfab.zip";
const ANGLE: &str = "mvk-angle";
const ANGLE_NAME: &str = "mvk-angle.zip";

/// A folder of its own under the system temp folder, removed when dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn new(test: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("bmac-launch-files-{}-{test}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

/// Paths the fetch tests check; release test builds leave those tests out.
#[cfg(debug_assertions)]
impl Scratch {
    fn placed(&self) -> PathBuf {
        self.0.join(LAUNCH_FILES_DIR).join(PLAYFAB)
    }

    fn archives(&self) -> PathBuf {
        self.0.join(DOWNLOADS_DIR).join(ARCHIVES_DIR)
    }

    fn archive(&self) -> PathBuf {
        self.archives().join(NAME)
    }

    fn part(&self) -> PathBuf {
        self.archives().join(format!("{NAME}.part"))
    }

    fn angle(&self) -> PathBuf {
        self.0.join(LAUNCH_FILES_DIR).join(ANGLE)
    }

    fn angle_temp(&self) -> PathBuf {
        self.0
            .join(LAUNCH_FILES_DIR)
            .join(format!(".{ANGLE}.fetch"))
    }

    /// Writes `set` into `launch-files/mvk-angle`, as an earlier fetch or a copy by hand would have.
    fn put_angle(&self, set: &[(&str, Vec<u8>)]) {
        fs::create_dir_all(self.angle()).unwrap();
        for (file, bytes) in set {
            fs::write(self.0.join(LAUNCH_FILES_DIR).join(file), bytes).unwrap();
        }
    }

    /// Each file in `launch-files/mvk-angle` by name, sorted, with its bytes.
    fn angle_contents(&self) -> Vec<(String, Vec<u8>)> {
        let mut out: Vec<(String, Vec<u8>)> = fs::read_dir(self.angle())
            .unwrap()
            .map(|entry| {
                let path = entry.unwrap().path();
                let name = path.file_name().unwrap().to_string_lossy().into_owned();
                (name, fs::read(&path).unwrap())
            })
            .collect();
        out.sort();
        out
    }

    /// Every path under the data folder, relative and sorted, folders included.
    fn listing(&self) -> Vec<String> {
        fn walk(root: &Path, dir: &Path, out: &mut Vec<String>) {
            for entry in fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                out.push(
                    path.strip_prefix(root)
                        .unwrap()
                        .to_string_lossy()
                        .into_owned(),
                );
                if path.is_dir() {
                    walk(root, &path, out);
                }
            }
        }
        let mut out = Vec::new();
        walk(&self.0, &self.0, &mut out);
        out.sort();
        out
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Larger than one read buffer, so the copy takes several reads. Not a real library.
fn library() -> Vec<u8> {
    (0..200_000u32).map(|i| (i % 241) as u8).collect()
}

fn hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The graphics set's four files, each a distinct byte pattern, one larger than a read buffer. Not real libraries.
fn graphics_set() -> Vec<(&'static str, Vec<u8>)> {
    mvk_angle_files()
        .into_iter()
        .zip([3_000usize, 150_000, 90_000, 179])
        .enumerate()
        .map(|(i, (file, len))| {
            (
                file,
                (0..len).map(|b| ((b * (i + 3)) % 251) as u8).collect(),
            )
        })
        .collect()
}

/// What the recipe expects of the graphics files: `set`'s hashes and sizes.
fn graphics_expected(set: &[(&'static str, Vec<u8>)]) -> Vec<HashedFile> {
    set.iter()
        .map(|(file, bytes)| HashedFile {
            role: Role::Graphics,
            file,
            sha256: hex(bytes),
            size: Some(bytes.len() as u64),
        })
        .collect()
}

/// `set` with the file named `file` holding `bytes` instead.
#[cfg(debug_assertions)]
fn with_file(
    set: &[(&'static str, Vec<u8>)],
    file: &str,
    bytes: &[u8],
) -> Vec<(&'static str, Vec<u8>)> {
    set.iter()
        .map(|(name, old)| {
            let new = if *name == file {
                bytes.to_vec()
            } else {
                old.clone()
            };
            (*name, new)
        })
        .collect()
}

/// mvk-angle.zip's layout (ADR-016): the folder entry, the files of `set`, and the two `__MACOSX/` AppleDouble
/// entries after the files they describe. A streaming writer, like the one that made the real zip, gives every file
/// entry a data descriptor, so sizes and CRCs are only in the central directory.
fn angle_zip(set: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut writer = ZipWriter::new_stream(Vec::new());
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    writer.add_directory("mvk-angle/", options).unwrap();
    let mut add = |name: &str, bytes: &[u8]| {
        writer.start_file(name, options).unwrap();
        writer.write_all(bytes).unwrap();
    };
    for (file, bytes) in set {
        add(file, bytes);
        let name = file.rsplit('/').next().unwrap();
        if matches!(name, "libMoltenVK.dylib" | "MoltenVK_icd.json") {
            add(
                &format!("__MACOSX/mvk-angle/._{name}"),
                b"AppleDouble extended attributes",
            );
        }
    }
    writer.finish().unwrap().into_inner()
}

fn angle_table(url: &str, zip: &[u8]) -> Vec<Archive> {
    vec![Archive {
        name: ANGLE_NAME.to_owned(),
        url: url.to_owned(),
        size: zip.len() as u64,
        sha256: hex(zip),
        folder: Some(ANGLE.to_owned()),
        entries: mvk_angle_files()
            .into_iter()
            .map(|file| Entry {
                entry: file.to_owned(),
                file: file.to_owned(),
            })
            .collect(),
        file: None,
    }]
}

fn expected(bytes: &[u8]) -> Vec<HashedFile> {
    vec![HashedFile {
        role: Role::PlayFab,
        file: PLAYFAB,
        sha256: hex(bytes),
        size: Some(bytes.len() as u64),
    }]
}

/// The PlayFab zip's layout (ADR-016): deflated folders, the arm64 library, and an x86_64 one bmac must not take.
#[cfg(debug_assertions)]
fn playfab_zip(library: &[u8]) -> Vec<u8> {
    zip_entries(&[
        ZipEntry::Dir("bin/"),
        ZipEntry::Dir("bin/arm64-v8a/"),
        ZipEntry::File(ENTRY, library),
        ZipEntry::Dir("bin/x86_64/"),
        ZipEntry::File("bin/x86_64/libPlayFabMultiplayer.so", b"the other abi"),
        ZipEntry::File("include/PFMultiplayer.h", b"// a header"),
    ])
}

fn table(url: &str, zip: &[u8]) -> Vec<Archive> {
    vec![Archive {
        name: NAME.to_owned(),
        url: url.to_owned(),
        size: zip.len() as u64,
        sha256: hex(zip),
        folder: None,
        entries: vec![Entry {
            entry: ENTRY.to_owned(),
            file: PLAYFAB.to_owned(),
        }],
        file: None,
    }]
}

const MOD: &str = "mods/libmcpelauncher-updates.so";
const MOD_NAME: &str = "mod-1.so";

/// What the recipe expects of the compatibility mod: `bytes`.
fn mod_expected(bytes: &[u8]) -> Vec<HashedFile> {
    vec![HashedFile {
        role: Role::CompatibilityMod,
        file: MOD,
        sha256: hex(bytes),
        size: Some(bytes.len() as u64),
    }]
}

/// A plain-file source serving `bytes` as the mod.
fn mod_table(url: &str, bytes: &[u8]) -> Vec<Archive> {
    vec![Archive {
        name: MOD_NAME.to_owned(),
        url: url.to_owned(),
        size: bytes.len() as u64,
        sha256: hex(bytes),
        folder: None,
        entries: Vec::new(),
        file: Some(MOD.to_owned()),
    }]
}

#[cfg(debug_assertions)]
struct Run {
    result: Result<(), FetchError>,
    progress: Vec<(u64, u64)>,
}

#[cfg(debug_assertions)]
fn run(data_dir: &Path, sources: &Sources) -> Run {
    let mut progress = Vec::new();
    let result = fetch(
        &Http::new(),
        data_dir,
        sources,
        &mut |Event::Progress {
                  archive,
                  done,
                  size,
              }| {
            assert!(sources.archives().any(|name| name == archive), "{archive}");
            progress.push((done, size));
        },
        &AtomicBool::new(false),
    );
    Run { result, progress }
}

fn assert_no_url(error: &FetchError) {
    for text in [error.to_string(), format!("{error:?}")] {
        for url_part in ["127.0.0.1", "localhost", "http:", "github"] {
            assert!(!text.contains(url_part), "{url_part:?} leaked: {text}");
        }
    }
}

#[cfg(debug_assertions)]
#[test]
fn fetch_places_the_checked_entry_and_deletes_the_archive() {
    let scratch = Scratch::new("success");
    let library = library();
    let zip = playfab_zip(&library);
    let mut server = Server::new();
    let mock = server
        .mock("GET", "/playfab.zip")
        .match_header("range", Matcher::Missing)
        .with_body(&zip)
        .expect(1)
        .create();
    let url = format!("{}/playfab.zip", server.url());
    let sources = overridden(table(&url, &zip), &expected(&library)).unwrap();

    let outcome = run(&scratch.0, &sources);
    outcome.result.unwrap();
    mock.assert();
    assert_eq!(fs::read(scratch.placed()).unwrap(), library);
    assert_eq!(
        outcome.progress.last(),
        Some(&(zip.len() as u64, zip.len() as u64))
    );
    // Nothing but the one file and the emptied archives folder; never the folder T-055 refuses.
    assert_eq!(
        scratch.listing(),
        [
            "downloads",
            "downloads/.launch-files",
            "launch-files",
            "launch-files/mods",
            "launch-files/mods/patches",
            "launch-files/mods/patches/libPlayFabMultiplayer.so",
        ]
    );
}

#[cfg(debug_assertions)]
#[test]
fn a_wrong_archive_hash_places_nothing_and_removes_the_part() {
    let scratch = Scratch::new("archive-hash");
    let library = library();
    let zip = playfab_zip(&library);
    let mut server = Server::new();
    server.mock("GET", "/playfab.zip").with_body(&zip).create();
    let url = format!("{}/playfab.zip", server.url());
    let mut archives = table(&url, &zip);
    archives[0].sha256 = hex(b"another archive");
    let sources = overridden(archives, &expected(&library)).unwrap();

    let error = run(&scratch.0, &sources).result.unwrap_err();
    assert!(
        matches!(
            &error,
            FetchError::Download {
                error: DownloadError::HashMismatch,
                ..
            }
        ),
        "{error:?}"
    );
    assert_no_url(&error);
    assert!(!scratch.placed().exists());
    assert!(!scratch.part().exists());
    assert!(!scratch.archive().exists());
    assert!(!scratch.0.join(LAUNCH_FILES_DIR).exists());
}

#[cfg(debug_assertions)]
#[test]
fn a_wrong_entry_hash_places_nothing_and_deletes_the_archive() {
    let scratch = Scratch::new("entry-hash");
    let library = library();
    let zip = playfab_zip(&library);
    let mut server = Server::new();
    server.mock("GET", "/playfab.zip").with_body(&zip).create();
    let url = format!("{}/playfab.zip", server.url());
    let mut recipe = expected(&library);
    recipe[0].sha256 = hex(b"the build the recipe expects");
    let sources = overridden(table(&url, &zip), &recipe).unwrap();

    let error = run(&scratch.0, &sources).result.unwrap_err();
    assert!(
        matches!(
            error,
            FetchError::WrongBuild {
                role: Role::PlayFab,
                file: PLAYFAB
            }
        ),
        "{error:?}"
    );
    assert_eq!(
        error.to_string(),
        "a fetched launch file is not the expected build: PlayFab (libPlayFabMultiplayer.so)"
    );
    assert!(!scratch.placed().exists());
    assert!(!scratch.archive().exists());
    assert_eq!(
        fs::read_dir(scratch.placed().parent().unwrap())
            .unwrap()
            .count(),
        0,
        "the temp file was left"
    );
}

#[cfg(debug_assertions)]
#[test]
fn an_entry_larger_than_the_recipe_expects_is_refused() {
    let scratch = Scratch::new("too-large");
    let library = library();
    let zip = playfab_zip(&library);
    let mut server = Server::new();
    server.mock("GET", "/playfab.zip").with_body(&zip).create();
    let url = format!("{}/playfab.zip", server.url());
    let mut recipe = expected(&library);
    recipe[0].size = Some(1000);
    let sources = overridden(table(&url, &zip), &recipe).unwrap();

    let error = run(&scratch.0, &sources).result.unwrap_err();
    assert!(
        matches!(
            error,
            FetchError::Archive {
                problem: ArchiveProblem::TooLarge { limit: 1000, .. },
                ..
            }
        ),
        "{error:?}"
    );
    assert!(!scratch.placed().exists());
}

#[cfg(debug_assertions)]
#[test]
fn an_archive_without_the_entry_is_refused() {
    let scratch = Scratch::new("no-entry");
    let library = library();
    let zip = zip_entries(&[ZipEntry::File(
        "bin/x86_64/libPlayFabMultiplayer.so",
        &library,
    )]);
    let mut server = Server::new();
    server.mock("GET", "/playfab.zip").with_body(&zip).create();
    let url = format!("{}/playfab.zip", server.url());
    let sources = overridden(table(&url, &zip), &expected(&library)).unwrap();

    let error = run(&scratch.0, &sources).result.unwrap_err();
    assert_eq!(error.to_string(), format!("{NAME} has no file {ENTRY}"));
    assert!(!scratch.placed().exists());
    assert!(!scratch.archive().exists());
}

#[cfg(debug_assertions)]
#[test]
fn an_interrupted_download_resumes_with_range() {
    let scratch = Scratch::new("resume");
    let library = library();
    let zip = playfab_zip(&library);
    let have = 1000;
    fs::create_dir_all(scratch.archives()).unwrap();
    fs::write(scratch.part(), &zip[..have]).unwrap();
    let mut server = Server::new();
    let rest = server
        .mock("GET", "/playfab.zip")
        .match_header("range", format!("bytes={have}-").as_str())
        .with_status(206)
        .with_header(
            "content-range",
            &format!("bytes {have}-{}/{}", zip.len() - 1, zip.len()),
        )
        .with_body(&zip[have..])
        .expect(1)
        .create();
    let url = format!("{}/playfab.zip", server.url());
    let sources = overridden(table(&url, &zip), &expected(&library)).unwrap();

    run(&scratch.0, &sources).result.unwrap();
    rest.assert();
    assert_eq!(fs::read(scratch.placed()).unwrap(), library);
    assert!(!scratch.part().exists());
}

/// Answers the first request with the full length but only `cut` bytes of `body`, then closes; answers the second
/// with the rest as a `206`. Returns the URL and the second request's head.
#[cfg(debug_assertions)]
fn dropping_server(body: Vec<u8>, cut: usize) -> (String, std::sync::mpsc::Receiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for attempt in 0..2 {
            let (mut socket, _) = listener.accept().unwrap();
            let mut head = Vec::new();
            let mut byte = [0u8; 1];
            while !head.ends_with(b"\r\n\r\n") && socket.read(&mut byte).unwrap() == 1 {
                head.push(byte[0]);
            }
            let mut response = if attempt == 0 {
                let mut response =
                    format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", body.len())
                        .into_bytes();
                response.extend_from_slice(&body[..cut]);
                response
            } else {
                sender
                    .send(String::from_utf8_lossy(&head).into_owned())
                    .unwrap();
                format!(
                    "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {cut}-{}/{}\r\n\r\n",
                    body.len() - cut,
                    body.len() - 1,
                    body.len()
                )
                .into_bytes()
            };
            if attempt == 1 {
                response.extend_from_slice(&body[cut..]);
            }
            socket.write_all(&response).unwrap();
        }
    });
    (format!("http://{address}/playfab.zip"), receiver)
}

#[cfg(debug_assertions)]
#[test]
fn a_dropped_connection_is_retried_from_where_it_stopped() {
    let scratch = Scratch::new("retry");
    let library = library();
    let zip = playfab_zip(&library);
    let cut = zip.len() / 2;
    let (url, second) = dropping_server(zip.clone(), cut);
    let sources = overridden(table(&url, &zip), &expected(&library)).unwrap();

    run(&scratch.0, &sources).result.unwrap();
    let head = second.recv().unwrap().to_ascii_lowercase();
    assert!(head.contains(&format!("range: bytes={cut}-")), "{head}");
    assert_eq!(fs::read(scratch.placed()).unwrap(), library);
}

#[cfg(debug_assertions)]
#[test]
fn a_file_already_in_place_is_not_fetched() {
    let scratch = Scratch::new("in-place");
    let library = library();
    let zip = playfab_zip(&library);
    fs::create_dir_all(scratch.placed().parent().unwrap()).unwrap();
    fs::write(scratch.placed(), &library).unwrap();
    let mut server = Server::new();
    let mock = server.mock("GET", Matcher::Any).expect(0).create();
    let url = format!("{}/playfab.zip", server.url());
    let sources = overridden(table(&url, &zip), &expected(&library)).unwrap();

    let outcome = run(&scratch.0, &sources);
    outcome.result.unwrap();
    mock.assert();
    assert!(outcome.progress.is_empty());
    assert!(!scratch.archives().exists());
}

#[cfg(debug_assertions)]
#[test]
fn a_server_failing_every_attempt_returns_its_error_and_keeps_the_part() {
    let scratch = Scratch::new("all-fail");
    let library = library();
    let zip = playfab_zip(&library);
    let have = 100;
    fs::create_dir_all(scratch.archives()).unwrap();
    fs::write(scratch.part(), &zip[..have]).unwrap();
    let mut server = Server::new();
    let failing = server
        .mock("GET", "/playfab.zip")
        .match_header("range", format!("bytes={have}-").as_str())
        .with_status(503)
        .expect(ATTEMPTS)
        .create();
    let url = format!("{}/playfab.zip", server.url());
    let sources = overridden(table(&url, &zip), &expected(&library)).unwrap();

    let error = run(&scratch.0, &sources).result.unwrap_err();
    failing.assert();
    assert!(
        matches!(
            &error,
            FetchError::Download {
                error: DownloadError::Http(HttpError::Status(503)),
                ..
            }
        ),
        "{error:?}"
    );
    assert_no_url(&error);
    assert_eq!(fs::read(scratch.part()).unwrap(), &zip[..have]);
    assert!(!scratch.placed().exists());
}

#[cfg(debug_assertions)]
#[test]
fn a_link_at_the_temp_path_is_not_followed() {
    let scratch = Scratch::new("temp-link");
    let library = library();
    let zip = playfab_zip(&library);
    let outside = scratch.0.join("outside");
    fs::write(&outside, b"not bmac's to write").unwrap();
    let patches = scratch.placed().parent().unwrap().to_path_buf();
    fs::create_dir_all(&patches).unwrap();
    std::os::unix::fs::symlink(&outside, patches.join(".libPlayFabMultiplayer.so.fetch")).unwrap();
    let mut server = Server::new();
    server.mock("GET", "/playfab.zip").with_body(&zip).create();
    let url = format!("{}/playfab.zip", server.url());
    let sources = overridden(table(&url, &zip), &expected(&library)).unwrap();

    run(&scratch.0, &sources).result.unwrap();
    assert_eq!(fs::read(&outside).unwrap(), b"not bmac's to write");
    assert_eq!(fs::read(scratch.placed()).unwrap(), library);
    assert!(!fs::symlink_metadata(scratch.placed()).unwrap().is_symlink());
}

#[cfg(debug_assertions)]
#[test]
fn a_leftover_archive_that_cannot_become_a_part_is_an_error() {
    let scratch = Scratch::new("leftover");
    let library = library();
    let zip = playfab_zip(&library);
    fs::create_dir_all(scratch.archives()).unwrap();
    fs::write(scratch.archive(), &zip).unwrap();
    // A folder at the `.part` path: renaming a file onto it fails.
    fs::create_dir_all(scratch.part().join("in-the-way")).unwrap();
    let mut server = Server::new();
    let mock = server.mock("GET", Matcher::Any).expect(0).create();
    let url = format!("{}/playfab.zip", server.url());
    let sources = overridden(table(&url, &zip), &expected(&library)).unwrap();

    let error = run(&scratch.0, &sources).result.unwrap_err();
    mock.assert();
    assert!(matches!(error, FetchError::Write { .. }), "{error:?}");
    assert!(!scratch.placed().exists());
}

#[cfg(debug_assertions)]
#[test]
fn a_leftover_archive_is_checked_again_not_fetched_again() {
    let scratch = Scratch::new("leftover-whole");
    let library = library();
    let zip = playfab_zip(&library);
    fs::create_dir_all(scratch.archives()).unwrap();
    fs::write(scratch.archive(), &zip).unwrap();
    let mut server = Server::new();
    let mock = server.mock("GET", Matcher::Any).expect(0).create();
    let url = format!("{}/playfab.zip", server.url());
    let sources = overridden(table(&url, &zip), &expected(&library)).unwrap();

    run(&scratch.0, &sources).result.unwrap();
    mock.assert();
    assert_eq!(fs::read(scratch.placed()).unwrap(), library);
    assert!(!scratch.archive().exists());
}

#[cfg(debug_assertions)]
#[test]
fn a_file_of_another_build_is_replaced() {
    let scratch = Scratch::new("replace");
    let library = library();
    let zip = playfab_zip(&library);
    fs::create_dir_all(scratch.placed().parent().unwrap()).unwrap();
    fs::write(scratch.placed(), b"PlayFab 1.9.0").unwrap();
    let mut server = Server::new();
    let mock = server.mock("GET", "/playfab.zip").with_body(&zip).create();
    let url = format!("{}/playfab.zip", server.url());
    let sources = overridden(table(&url, &zip), &expected(&library)).unwrap();

    run(&scratch.0, &sources).result.unwrap();
    mock.assert();
    assert_eq!(fs::read(scratch.placed()).unwrap(), library);
}

#[cfg(debug_assertions)]
#[test]
fn a_redirect_to_another_host_fails() {
    let scratch = Scratch::new("redirect");
    let library = library();
    let zip = playfab_zip(&library);
    let mut server = Server::new();
    let elsewhere = server.url().replace("127.0.0.1", "localhost");
    let redirect = server
        .mock("GET", "/playfab.zip")
        .with_status(302)
        .with_header("location", &format!("{elsewhere}/asset"))
        .create();
    let asset = server
        .mock("GET", "/asset")
        .with_body(&zip)
        .expect(0)
        .create();
    let url = format!("{}/playfab.zip", server.url());
    let sources = overridden(table(&url, &zip), &expected(&library)).unwrap();

    let error = run(&scratch.0, &sources).result.unwrap_err();
    redirect.assert();
    asset.assert();
    assert!(
        matches!(
            &error,
            FetchError::Download {
                error: DownloadError::HostNotAllowed,
                ..
            }
        ),
        "{error:?}"
    );
    assert_no_url(&error);
    assert!(!scratch.placed().exists());
}

#[test]
fn the_builtin_table_fetches_playfab_1_9_5_over_https_from_the_allowed_hosts() {
    let sources = Sources::for_this_build().unwrap();
    assert_eq!(
        sources.archives().collect::<Vec<_>>(),
        [
            "PlayFabMultiplayer-1.9.5-android.zip",
            "mvk-angle.zip",
            "libmcpelauncher-updates-bmac-1.so"
        ]
    );
    assert!(sources.http_origins.is_empty());
    assert_eq!(sources.allowed_hosts, BUILTIN_HOSTS);
    let (archive, files) = &sources.archives[0];
    assert_eq!(archive.folder, None);
    assert_eq!(archive.file, None);
    assert_eq!(archive.size, 20_552_544);
    assert_eq!(
        archive.sha256,
        "e70add39aac064af3f0d73844091d4ac60fea114256748ddd09e1e5ea0221541"
    );
    let uri: Uri = archive.url.parse().unwrap();
    assert_eq!(uri.scheme_str(), Some("https"));
    assert!(BUILTIN_HOSTS.contains(&uri.host().unwrap()));
    assert_eq!(archive.entries[0].entry, ENTRY);
    // The expected file hash and size come from the recipe, not from the table.
    assert_eq!(
        files,
        &[HashedFile {
            role: Role::PlayFab,
            file: PLAYFAB,
            sha256: "09265e74a9bff1b1b832a7c7f8338edc8951864ba4aa04e4b3fb5ba70e3c55ab".to_owned(),
            size: Some(37_265_208),
        }]
    );
}

#[test]
fn the_builtin_table_fetches_the_graphics_set_from_mvk_angle_zip() {
    let sources = Sources::for_this_build().unwrap();
    let (archive, files) = &sources.archives[1];
    assert_eq!(archive.name, ANGLE_NAME);
    assert_eq!(
        archive.url,
        "https://github.com/minecraft-linux/angle/releases/download/mvk-angle-exp1/mvk-angle.zip"
    );
    assert_eq!(archive.size, 9_464_213);
    assert_eq!(
        archive.sha256,
        "0749de0e49e9322228e36bcf1b22109f9b18e4de45072929816c862a950a57e0"
    );
    assert_eq!(archive.folder.as_deref(), Some(ANGLE));
    assert_eq!(archive.file, None);
    // The entry names ADR-016 lists, without the `__MACOSX/` ones.
    let entries: Vec<(&str, &str)> = archive
        .entries
        .iter()
        .map(|entry| (entry.entry.as_str(), entry.file.as_str()))
        .collect();
    assert_eq!(
        entries,
        [
            ("mvk-angle/libEGL.dylib", "mvk-angle/libEGL.dylib"),
            ("mvk-angle/libGLESv2.dylib", "mvk-angle/libGLESv2.dylib"),
            ("mvk-angle/libMoltenVK.dylib", "mvk-angle/libMoltenVK.dylib"),
            ("mvk-angle/MoltenVK_icd.json", "mvk-angle/MoltenVK_icd.json"),
        ]
    );
    // The recipe's hashes and sizes, which ADR-016 found equal to the zip's entries.
    let graphics = |file, sha256: &str, size| HashedFile {
        role: Role::Graphics,
        file,
        sha256: sha256.to_owned(),
        size: Some(size),
    };
    assert_eq!(
        files,
        &[
            graphics(
                "mvk-angle/libEGL.dylib",
                "790a45539be9f94f27b9e145e1d73c00c69a8eeab65ccfc8b53a229a7af8010e",
                239_664
            ),
            graphics(
                "mvk-angle/libGLESv2.dylib",
                "0450910c3570d2118a6de0cf24f247c215e1813be978fc0a367c0766149b0b92",
                15_264_800
            ),
            graphics(
                "mvk-angle/libMoltenVK.dylib",
                "6979d03daad0474786d7601c835db2d6830dc50b47df9fdbce61acbabae60487",
                10_646_416
            ),
            graphics(
                "mvk-angle/MoltenVK_icd.json",
                "578ff08cd0d8734619357541771a5abc9c3470ca300030219a971a9e9dbbe466",
                179
            ),
        ]
    );
}

#[test]
fn the_builtin_table_fetches_the_mod_from_its_riftal_games_release() {
    let sources = Sources::for_this_build().unwrap();
    let (archive, files) = &sources.archives[2];
    assert_eq!(archive.name, "libmcpelauncher-updates-bmac-1.so");
    assert_eq!(
        archive.url,
        "https://github.com/Riftal-Games/mcpelauncher-updates/releases/download/bmac-1/libmcpelauncher-updates.so"
    );
    let uri: Uri = archive.url.parse().unwrap();
    assert!(BUILTIN_HOSTS.contains(&uri.host().unwrap()));
    assert_eq!(archive.size, 1_002_672);
    assert_eq!(
        archive.sha256,
        "e86e24c3118686da3c41cb2bfc9994ddfdb3076252d97274dd189ec3c3b3420b"
    );
    assert_eq!(archive.folder, None);
    assert!(archive.entries.is_empty());
    assert_eq!(archive.file.as_deref(), Some(MOD));
    assert_eq!(
        files,
        &[HashedFile {
            role: Role::CompatibilityMod,
            file: MOD,
            sha256: archive.sha256.clone(),
            size: Some(archive.size),
        }]
    );
    // The release's row in compat-mod.md, which the table must match.
    let doc = include_str!("../../../../docs/upstream/compat-mod.md");
    let release = &doc[doc.find("## Release `bmac-1`").unwrap()..];
    for row in [
        format!("| Asset | {} |", archive.url),
        "| Size | 1,002,672 bytes |".to_owned(),
        format!("| sha256 | `{}` |", archive.sha256),
    ] {
        assert!(release.contains(&row), "{row}");
    }
}

#[test]
fn plain_file_sources_that_mix_shapes_or_name_no_recipe_file_are_refused() {
    let bytes = library();
    let recipe = mod_expected(&bytes);
    let url = "http://127.0.0.1/mod.so";
    let refused = |archives: Vec<Archive>| overridden(archives, &recipe).unwrap_err().to_string();
    overridden(mod_table(url, &bytes), &recipe).unwrap();

    let mut with_entries = mod_table(url, &bytes);
    with_entries[0].entries.push(Entry {
        entry: "libmcpelauncher-updates.so".to_owned(),
        file: MOD.to_owned(),
    });
    assert_eq!(
        refused(with_entries),
        format!(
            "could not use the launch files' sources: {MOD_NAME:?} is a plain file and has entries"
        )
    );

    let mut in_folder = mod_table(url, &bytes);
    in_folder[0].folder = Some("mods".to_owned());
    assert_eq!(
        refused(in_folder),
        format!(
            "could not use the launch files' sources: {MOD_NAME:?} is a plain file and fills a folder"
        )
    );

    let mut unchecked = mod_table(url, &bytes);
    unchecked[0].file = Some("mods/other.so".to_owned());
    assert_eq!(
        refused(unchecked),
        "could not use the launch files' sources: no recipe checks mods/other.so by hash"
    );

    let mut neither = mod_table(url, &bytes);
    neither[0].file = None;
    assert_eq!(
        refused(neither),
        format!("could not use the launch files' sources: {MOD_NAME:?} has no entries")
    );

    let mut twice = mod_table(url, &bytes);
    twice.extend(mod_table("http://127.0.0.1/again.so", &bytes));
    twice[1].name = "again.so".to_owned();
    assert_eq!(
        refused(twice),
        format!("could not use the launch files' sources: {MOD} is placed twice")
    );
}

#[test]
fn an_override_file_takes_a_plain_file() {
    let scratch = Scratch::new("override-plain");
    let file = scratch.0.join("sources.json");
    let bytes = library();
    fs::write(
        &file,
        format!(
            r#"[{{"name":"{MOD_NAME}","url":"http://127.0.0.1:4567/mod.so","size":{},"sha256":"{}","file":"{MOD}"}}]"#,
            bytes.len(),
            hex(&bytes)
        ),
    )
    .unwrap();
    let sources = sources_from(Some(file.into()), true, mod_expected(&bytes)).unwrap();
    assert_eq!(
        sources.archives,
        [(
            mod_table("http://127.0.0.1:4567/mod.so", &bytes)[0].clone(),
            mod_expected(&bytes)
        )]
    );
}

#[cfg(debug_assertions)]
impl Scratch {
    fn mod_placed(&self) -> PathBuf {
        self.0.join(LAUNCH_FILES_DIR).join(MOD)
    }
}

#[cfg(debug_assertions)]
fn mod_server(bytes: &[u8], requests: usize) -> (mockito::ServerGuard, mockito::Mock, String) {
    let mut server = Server::new();
    let mock = server
        .mock("GET", "/mod.so")
        .with_body(bytes)
        .expect(requests)
        .create();
    let url = format!("{}/mod.so", server.url());
    (server, mock, url)
}

#[cfg(debug_assertions)]
#[test]
fn fetch_places_a_plain_file_and_deletes_the_download() {
    let scratch = Scratch::new("plain");
    let bytes = library();
    let (_server, mock, url) = mod_server(&bytes, 1);
    let sources = overridden(mod_table(&url, &bytes), &mod_expected(&bytes)).unwrap();

    let outcome = run(&scratch.0, &sources);
    outcome.result.unwrap();
    mock.assert();
    assert_eq!(fs::read(scratch.mod_placed()).unwrap(), bytes);
    assert_eq!(
        outcome.progress.last(),
        Some(&(bytes.len() as u64, bytes.len() as u64))
    );
    assert_eq!(
        scratch.listing(),
        [
            "downloads",
            "downloads/.launch-files",
            "launch-files",
            "launch-files/mods",
            "launch-files/mods/libmcpelauncher-updates.so",
        ]
    );

    // In place now: the next run sends no request.
    let (_again, none, url) = mod_server(&bytes, 0);
    let sources = overridden(mod_table(&url, &bytes), &mod_expected(&bytes)).unwrap();
    run(&scratch.0, &sources).result.unwrap();
    none.assert();
}

#[cfg(debug_assertions)]
#[test]
fn a_plain_file_of_another_build_replaces_the_old_one() {
    let scratch = Scratch::new("plain-replace");
    let bytes = library();
    fs::create_dir_all(scratch.mod_placed().parent().unwrap()).unwrap();
    fs::write(scratch.mod_placed(), b"S-11's build").unwrap();
    let (_server, mock, url) = mod_server(&bytes, 1);
    let sources = overridden(mod_table(&url, &bytes), &mod_expected(&bytes)).unwrap();

    run(&scratch.0, &sources).result.unwrap();
    mock.assert();
    assert_eq!(fs::read(scratch.mod_placed()).unwrap(), bytes);
}

#[cfg(debug_assertions)]
#[test]
fn a_plain_file_the_recipe_does_not_expect_places_nothing_and_keeps_the_old_one() {
    let scratch = Scratch::new("plain-wrong");
    let bytes = library();
    fs::create_dir_all(scratch.mod_placed().parent().unwrap()).unwrap();
    fs::write(scratch.mod_placed(), b"S-11's build").unwrap();
    // The asset matches the table's hash, but the recipe expects another build.
    let (_server, mock, url) = mod_server(&bytes, 1);
    let sources = overridden(mod_table(&url, &bytes), &mod_expected(b"the release build")).unwrap();

    let error = run(&scratch.0, &sources).result.unwrap_err();
    mock.assert();
    assert!(
        matches!(
            error,
            FetchError::WrongBuild {
                role: Role::CompatibilityMod,
                file: MOD
            }
        ),
        "{error:?}"
    );
    assert_eq!(
        error.to_string(),
        "a fetched launch file is not the expected build: compatibility mod (libmcpelauncher-updates.so)"
    );
    assert_no_url(&error);
    assert_eq!(fs::read(scratch.mod_placed()).unwrap(), b"S-11's build");
    assert_eq!(
        scratch.listing(),
        [
            "downloads",
            "downloads/.launch-files",
            "launch-files",
            "launch-files/mods",
            "launch-files/mods/libmcpelauncher-updates.so",
        ]
    );
}

#[cfg(debug_assertions)]
#[test]
fn a_plain_file_with_the_wrong_asset_hash_places_nothing() {
    let scratch = Scratch::new("plain-asset-hash");
    let bytes = library();
    let (_server, mock, url) = mod_server(&bytes, 1);
    let mut table = mod_table(&url, &bytes);
    table[0].sha256 = hex(b"another asset");
    let sources = overridden(table, &mod_expected(&bytes)).unwrap();

    let error = run(&scratch.0, &sources).result.unwrap_err();
    mock.assert();
    assert!(
        matches!(
            &error,
            FetchError::Download {
                error: DownloadError::HashMismatch,
                ..
            }
        ),
        "{error:?}"
    );
    assert!(!scratch.mod_placed().exists());
    assert!(!scratch.0.join(LAUNCH_FILES_DIR).exists());
}

#[cfg(debug_assertions)]
#[test]
fn a_link_at_the_plain_files_path_or_temp_path_is_not_followed() {
    let scratch = Scratch::new("plain-link");
    let bytes = library();
    let outside = scratch.0.join("outside");
    fs::write(&outside, b"not bmac's to write").unwrap();
    let mods = scratch.mod_placed().parent().unwrap().to_path_buf();
    fs::create_dir_all(&mods).unwrap();
    std::os::unix::fs::symlink(&outside, scratch.mod_placed()).unwrap();
    std::os::unix::fs::symlink(&outside, mods.join(".libmcpelauncher-updates.so.fetch")).unwrap();
    let (_server, mock, url) = mod_server(&bytes, 1);
    let sources = overridden(mod_table(&url, &bytes), &mod_expected(&bytes)).unwrap();

    run(&scratch.0, &sources).result.unwrap();
    mock.assert();
    assert_eq!(fs::read(&outside).unwrap(), b"not bmac's to write");
    assert_eq!(fs::read(scratch.mod_placed()).unwrap(), bytes);
    assert!(
        !fs::symlink_metadata(scratch.mod_placed())
            .unwrap()
            .is_symlink()
    );
}

#[test]
fn the_angle_fixture_has_data_descriptors_like_the_real_zip() {
    let zip = angle_zip(&graphics_set());
    let mut flags = Vec::new();
    let mut at = 0;
    while let Some(found) = zip[at..].windows(4).position(|w| w == b"PK\x03\x04") {
        let header = at + found;
        let name_len = usize::from(u16::from_le_bytes([zip[header + 26], zip[header + 27]]));
        let name = String::from_utf8_lossy(&zip[header + 30..header + 30 + name_len]).into_owned();
        let flag = u16::from_le_bytes([zip[header + 6], zip[header + 7]]);
        flags.push((name, flag & 0x08 != 0));
        at = header + 4;
    }
    let files: Vec<&(String, bool)> = flags
        .iter()
        .filter(|(name, _)| !name.ends_with('/'))
        .collect();
    assert_eq!(files.len(), 6, "{flags:?}");
    assert!(files.iter().all(|(_, descriptor)| *descriptor), "{flags:?}");
}

#[test]
fn folder_tables_that_would_drop_or_stray_a_file_are_refused() {
    let set = graphics_set();
    let zip = angle_zip(&set);
    let mut recipe = graphics_expected(&set);
    recipe.extend(expected(&library()));
    let url = "http://127.0.0.1/mvk-angle.zip";
    let refused = |archives: Vec<Archive>| overridden(archives, &recipe).unwrap_err().to_string();
    overridden(angle_table(url, &zip), &recipe).unwrap();

    let mut short = angle_table(url, &zip);
    short[0].entries.pop();
    assert_eq!(
        refused(short),
        "could not use the launch files' sources: \"mvk-angle.zip\" replaces mvk-angle without \
         mvk-angle/MoltenVK_icd.json"
    );

    for folder in [".mvk-angle", "../mvk-angle", "a/mvk-angle", ""] {
        let mut odd = angle_table(url, &zip);
        odd[0].folder = Some(folder.to_owned());
        assert!(refused(odd).contains("not a plain folder name"), "{folder}");
    }

    let mut nested = table(url, &zip);
    nested[0].folder = Some("mods".to_owned());
    assert_eq!(
        refused(nested),
        format!(
            "could not use the launch files' sources: \"{NAME}\" places {PLAYFAB} outside mods"
        )
    );

    let mut twice = angle_table(url, &zip);
    let mut again = table("http://127.0.0.1/again.zip", &zip);
    again[0].entries[0].file = mvk_angle_files()[0].to_owned();
    twice.extend(again);
    assert_eq!(
        refused(twice),
        format!(
            "could not use the launch files' sources: {} is placed twice",
            mvk_angle_files()[0]
        )
    );
}

#[cfg(debug_assertions)]
fn angle_server(zip: &[u8], requests: usize) -> (mockito::ServerGuard, mockito::Mock, String) {
    let mut server = Server::new();
    let mock = server
        .mock("GET", "/mvk-angle.zip")
        .with_body(zip)
        .expect(requests)
        .create();
    let url = format!("{}/mvk-angle.zip", server.url());
    (server, mock, url)
}

#[cfg(debug_assertions)]
#[test]
fn fetch_places_the_graphics_set_as_one_folder_without_the_macosx_entries() {
    let scratch = Scratch::new("angle");
    let set = graphics_set();
    let zip = angle_zip(&set);
    let (_server, mock, url) = angle_server(&zip, 1);
    let sources = overridden(angle_table(&url, &zip), &graphics_expected(&set)).unwrap();

    let outcome = run(&scratch.0, &sources);
    outcome.result.unwrap();
    mock.assert();
    assert_eq!(
        scratch.listing(),
        [
            "downloads",
            "downloads/.launch-files",
            "launch-files",
            "launch-files/mvk-angle",
            "launch-files/mvk-angle/MoltenVK_icd.json",
            "launch-files/mvk-angle/libEGL.dylib",
            "launch-files/mvk-angle/libGLESv2.dylib",
            "launch-files/mvk-angle/libMoltenVK.dylib",
        ]
    );
    for (file, bytes) in &set {
        assert_eq!(
            &fs::read(scratch.0.join(LAUNCH_FILES_DIR).join(file)).unwrap(),
            bytes
        );
    }
}

#[cfg(debug_assertions)]
#[test]
fn a_wrong_graphics_entry_leaves_the_previous_folder_as_it_was() {
    let scratch = Scratch::new("angle-wrong-entry");
    let set = graphics_set();
    // An older set: one file of another build, so a fetch is due, and a file no set has.
    let previous = with_file(&set, "mvk-angle/libGLESv2.dylib", b"an older libGLESv2");
    scratch.put_angle(&previous);
    fs::write(scratch.angle().join("notes.txt"), b"left by hand").unwrap();
    let before = scratch.angle_contents();
    let zip = angle_zip(&with_file(
        &set,
        "mvk-angle/libMoltenVK.dylib",
        b"another MoltenVK",
    ));
    let (_server, mock, url) = angle_server(&zip, 1);
    let sources = overridden(angle_table(&url, &zip), &graphics_expected(&set)).unwrap();

    let error = run(&scratch.0, &sources).result.unwrap_err();
    mock.assert();
    assert!(
        matches!(
            error,
            FetchError::WrongBuild {
                role: Role::Graphics,
                file: "mvk-angle/libMoltenVK.dylib"
            }
        ),
        "{error:?}"
    );
    assert_eq!(
        error.to_string(),
        "a fetched launch file is not the expected build: graphics (libMoltenVK.dylib)"
    );
    assert_eq!(scratch.angle_contents(), before);
    assert!(!scratch.angle_temp().exists());
    assert!(!scratch.archives().join(ANGLE_NAME).exists());
}

#[cfg(debug_assertions)]
#[test]
fn an_angle_zip_without_one_entry_leaves_the_previous_folder_as_it_was() {
    let scratch = Scratch::new("angle-no-entry");
    let set = graphics_set();
    scratch.put_angle(&set[..3]);
    let before = scratch.angle_contents();
    let zip = angle_zip(&set[..3]);
    let (_server, _mock, url) = angle_server(&zip, 1);
    let sources = overridden(angle_table(&url, &zip), &graphics_expected(&set)).unwrap();

    let error = run(&scratch.0, &sources).result.unwrap_err();
    assert_eq!(
        error.to_string(),
        "mvk-angle.zip has no file mvk-angle/MoltenVK_icd.json"
    );
    assert_eq!(scratch.angle_contents(), before);
    assert!(!scratch.angle_temp().exists());
}

#[cfg(debug_assertions)]
#[test]
fn one_missing_or_wrong_graphics_file_fetches_the_archive_again() {
    let set = graphics_set();
    let zip = angle_zip(&set);
    let missing: Vec<_> = set[..3].to_vec();
    let wrong = with_file(&set, "mvk-angle/MoltenVK_icd.json", b"{}");
    let shorter = with_file(&set, "mvk-angle/libEGL.dylib", &set[0].1[..100]);
    for (case, previous) in [("missing", missing), ("wrong", wrong), ("shorter", shorter)] {
        let scratch = Scratch::new(&format!("angle-again-{case}"));
        scratch.put_angle(&previous);
        let (_server, mock, url) = angle_server(&zip, 1);
        let sources = overridden(angle_table(&url, &zip), &graphics_expected(&set)).unwrap();

        run(&scratch.0, &sources).result.unwrap();
        mock.assert();
        let mut placed: Vec<(String, Vec<u8>)> = set
            .iter()
            .map(|(file, bytes)| (file.rsplit('/').next().unwrap().to_owned(), bytes.clone()))
            .collect();
        placed.sort();
        assert_eq!(scratch.angle_contents(), placed, "{case}");
    }
}

#[cfg(debug_assertions)]
#[test]
fn a_valid_graphics_set_sends_no_request() {
    let scratch = Scratch::new("angle-valid");
    let set = graphics_set();
    scratch.put_angle(&set);
    let zip = angle_zip(&set);
    let mut server = Server::new();
    let mock = server.mock("GET", Matcher::Any).expect(0).create();
    let url = format!("{}/mvk-angle.zip", server.url());
    let sources = overridden(angle_table(&url, &zip), &graphics_expected(&set)).unwrap();

    let outcome = run(&scratch.0, &sources);
    outcome.result.unwrap();
    mock.assert();
    assert!(outcome.progress.is_empty());
    assert!(!scratch.archives().exists());
}

#[cfg(debug_assertions)]
#[test]
fn a_linked_graphics_folder_is_replaced_without_touching_its_target() {
    let scratch = Scratch::new("angle-link");
    let set = graphics_set();
    let elsewhere = scratch.0.join("upstream-app").join(ANGLE);
    fs::create_dir_all(&elsewhere).unwrap();
    fs::write(elsewhere.join("libEGL.dylib"), b"upstream's own").unwrap();
    fs::create_dir_all(scratch.0.join(LAUNCH_FILES_DIR)).unwrap();
    std::os::unix::fs::symlink(&elsewhere, scratch.angle()).unwrap();
    let zip = angle_zip(&set);
    let (_server, _mock, url) = angle_server(&zip, 1);
    let sources = overridden(angle_table(&url, &zip), &graphics_expected(&set)).unwrap();

    run(&scratch.0, &sources).result.unwrap();
    assert!(!fs::symlink_metadata(scratch.angle()).unwrap().is_symlink());
    assert_eq!(scratch.angle_contents().len(), 4);
    assert_eq!(
        fs::read(elsewhere.join("libEGL.dylib")).unwrap(),
        b"upstream's own"
    );
    assert_eq!(fs::read_dir(&elsewhere).unwrap().count(), 1);
    assert!(!scratch.angle_temp().exists());
}

#[cfg(debug_assertions)]
#[test]
fn a_temp_folder_left_by_a_killed_run_is_cleared() {
    let scratch = Scratch::new("angle-leftover");
    let set = graphics_set();
    fs::create_dir_all(scratch.angle_temp().join("half")).unwrap();
    fs::write(scratch.angle_temp().join("libEGL.dylib"), b"half written").unwrap();
    let zip = angle_zip(&set);
    let (_server, _mock, url) = angle_server(&zip, 1);
    let sources = overridden(angle_table(&url, &zip), &graphics_expected(&set)).unwrap();

    run(&scratch.0, &sources).result.unwrap();
    assert!(!scratch.angle_temp().exists());
    assert_eq!(scratch.angle_contents().len(), 4);
}

#[cfg(debug_assertions)]
#[test]
fn a_temp_folder_is_cleared_even_when_the_set_is_already_valid() {
    let scratch = Scratch::new("angle-leftover-valid");
    let set = graphics_set();
    scratch.put_angle(&set);
    fs::create_dir_all(scratch.angle_temp()).unwrap();
    fs::write(scratch.angle_temp().join("libEGL.dylib"), b"an old set").unwrap();
    let zip = angle_zip(&set);
    let (_server, mock, url) = angle_server(&zip, 0);
    let sources = overridden(angle_table(&url, &zip), &graphics_expected(&set)).unwrap();

    run(&scratch.0, &sources).result.unwrap();
    mock.assert();
    assert!(!scratch.angle_temp().exists());
    assert_eq!(scratch.angle_contents().len(), 4);
}

#[cfg(debug_assertions)]
#[test]
fn a_link_at_the_temp_folder_path_is_not_followed() {
    let scratch = Scratch::new("angle-temp-link");
    let set = graphics_set();
    let outside = scratch.0.join("outside");
    fs::create_dir_all(&outside).unwrap();
    fs::write(outside.join("keep"), b"not bmac's to write").unwrap();
    fs::create_dir_all(scratch.0.join(LAUNCH_FILES_DIR)).unwrap();
    std::os::unix::fs::symlink(&outside, scratch.angle_temp()).unwrap();
    let zip = angle_zip(&set);
    let (_server, _mock, url) = angle_server(&zip, 1);
    let sources = overridden(angle_table(&url, &zip), &graphics_expected(&set)).unwrap();

    run(&scratch.0, &sources).result.unwrap();
    let names: Vec<String> = fs::read_dir(&outside)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["keep"]);
    assert_eq!(
        fs::read(outside.join("keep")).unwrap(),
        b"not bmac's to write"
    );
    assert!(fs::symlink_metadata(scratch.angle_temp()).is_err());
    assert!(!fs::symlink_metadata(scratch.angle()).unwrap().is_symlink());
    let mut placed: Vec<(String, Vec<u8>)> = set
        .iter()
        .map(|(file, bytes)| (file.rsplit('/').next().unwrap().to_owned(), bytes.clone()))
        .collect();
    placed.sort();
    assert_eq!(scratch.angle_contents(), placed);
}

#[cfg(debug_assertions)]
#[test]
fn an_old_set_that_cannot_be_deleted_does_not_fail_the_fetch() {
    use std::os::unix::fs::PermissionsExt;

    let scratch = Scratch::new("angle-undeletable");
    let set = graphics_set();
    scratch.put_angle(&with_file(
        &set,
        "mvk-angle/libEGL.dylib",
        b"an older libEGL",
    ));
    // A folder whose entries cannot be removed keeps the old set from being deleted once it is swapped out.
    let locked = scratch.angle().join("locked");
    fs::create_dir_all(&locked).unwrap();
    fs::write(locked.join("stuck"), b"stuck").unwrap();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o555)).unwrap();
    let zip = angle_zip(&set);
    let (_server, mock, url) = angle_server(&zip, 1);
    let sources = overridden(angle_table(&url, &zip), &graphics_expected(&set)).unwrap();

    let first = run(&scratch.0, &sources).result;
    let left_locked = scratch.angle_temp().join("locked");
    let left = left_locked.exists();
    if left {
        fs::set_permissions(&left_locked, fs::Permissions::from_mode(0o755)).unwrap();
    }
    first.unwrap();
    assert!(
        left,
        "the old set was deleted, so the failure path was not reached"
    );
    assert_eq!(scratch.angle_contents().len(), 4);
    assert_eq!(
        fs::read(scratch.angle().join("libEGL.dylib")).unwrap(),
        set[0].1
    );

    // The next run finds the set valid, sends no request, and clears what was left.
    run(&scratch.0, &sources).result.unwrap();
    mock.assert();
    assert!(!scratch.angle_temp().exists());
}

#[test]
fn recipes_that_disagree_on_a_files_hash_are_refused() {
    let library = library();
    let mut recipes = expected(&library);
    recipes.extend(expected(&library));
    let agreeing = overridden(table("http://127.0.0.1/a", b"zip"), &recipes).unwrap();
    assert_eq!(agreeing.archives[0].1, expected(&library));

    recipes[1].sha256 = hex(b"another build");
    let error = overridden(table("http://127.0.0.1/a", b"zip"), &recipes).unwrap_err();
    assert_eq!(
        error.to_string(),
        format!("two launch recipes expect different builds of {PLAYFAB}")
    );

    let mut sizes = expected(&library);
    sizes.extend(expected(&library));
    sizes[1].size = None;
    assert!(overridden(table("http://127.0.0.1/a", b"zip"), &sizes).is_err());
}

fn json_table(url: &str) -> String {
    format!(
        r#"[{{"name":"{NAME}","url":"{url}","size":3,"sha256":"{}","entries":[{{"entry":"{ENTRY}","file":"{PLAYFAB}"}}]}}]"#,
        hex(b"zip")
    )
}

#[test]
fn an_override_file_replaces_the_table_and_its_hosts_when_allowed() {
    let scratch = Scratch::new("override");
    let file = scratch.0.join("sources.json");
    fs::write(&file, json_table("http://127.0.0.1:4567/playfab.zip")).unwrap();
    let sources = sources_from(Some(file.into()), true, expected(&library())).unwrap();
    assert_eq!(sources.archives().collect::<Vec<_>>(), [NAME]);
    assert_eq!(sources.allowed_hosts, ["127.0.0.1"]);
    assert_eq!(sources.http_origins, ["http://127.0.0.1:4567/playfab.zip"]);
}

#[test]
fn an_override_file_is_ignored_when_not_allowed() {
    let scratch = Scratch::new("override-ignored");
    let file = scratch.0.join("sources.json");
    fs::write(&file, json_table("http://127.0.0.1:4567/playfab.zip")).unwrap();
    let recipe = launch::hashed_launch_files().unwrap();
    let builtin = sources_from(None, false, recipe.clone()).unwrap();
    for path in [
        file.into_os_string(),
        "relative.json".into(),
        "/nowhere/sources.json".into(),
    ] {
        assert_eq!(
            sources_from(Some(path), false, recipe.clone()).unwrap(),
            builtin
        );
    }
}

#[cfg(not(debug_assertions))]
#[test]
fn release_builds_never_read_the_override() {
    const { assert!(!ALLOW_OVERRIDE) };
}

#[test]
fn unusable_override_files_are_refused_without_quoting_them() {
    let scratch = Scratch::new("override-bad");
    let recipe = expected(&library());
    let relative = sources_from(Some("sources.json".into()), true, recipe.clone()).unwrap_err();
    assert_eq!(
        relative.to_string(),
        "could not use the launch files' sources: the path must be absolute"
    );

    let file = scratch.0.join("sources.json");
    fs::write(
        &file,
        r#"[{"name":"a.zip","url":"http://127.0.0.1/a","size":"http://127.0.0.1/b"}]"#,
    )
    .unwrap();
    let error = sources_from(Some(file.clone().into()), true, recipe.clone()).unwrap_err();
    assert!(matches!(error, FetchError::BadSources { .. }), "{error:?}");
    assert_no_url(&error);

    let unknown = json_table("http://127.0.0.1/a").replace(PLAYFAB, "mods/other.so");
    fs::write(&file, unknown).unwrap();
    let error = sources_from(Some(file.clone().into()), true, recipe.clone()).unwrap_err();
    assert_eq!(
        error.to_string(),
        "could not use the launch files' sources: no recipe checks mods/other.so by hash"
    );

    // The folder T-055 refuses to start with is no recipe file, so no table can write into it.
    let stray =
        json_table("http://127.0.0.1/a").replace(PLAYFAB, "mods/patches/v1.26.0.2/libmaesdk.so");
    fs::write(&file, stray).unwrap();
    assert!(sources_from(Some(file.clone().into()), true, recipe.clone()).is_err());

    for name in [".hidden.zip", "../up.zip", "a/b.zip", ""] {
        fs::write(&file, json_table("http://127.0.0.1/a").replace(NAME, name)).unwrap();
        let error = sources_from(Some(file.clone().into()), true, recipe.clone()).unwrap_err();
        assert!(
            error.to_string().contains("is not a plain file name"),
            "{name}: {error}"
        );
    }

    let upper = json_table("http://127.0.0.1/a").replace(&hex(b"zip"), &hex(b"zip").to_uppercase());
    fs::write(&file, upper).unwrap();
    assert!(sources_from(Some(file.clone().into()), true, recipe.clone()).is_err());

    fs::write(&file, json_table("not a url")).unwrap();
    let error = sources_from(Some(file.into()), true, recipe).unwrap_err();
    assert_eq!(
        error.to_string(),
        format!("could not use the launch files' sources: {NAME:?} has no usable URL")
    );
}
