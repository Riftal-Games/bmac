// The items marked `cfg(debug_assertions)` serve archives from a plain-http mock server, which only the debug-only
// http override allows. Release test builds leave them out and run the rest.

use std::fs;
#[cfg(debug_assertions)]
use std::io::{Read, Write};
#[cfg(debug_assertions)]
use std::net::TcpListener;
#[cfg(debug_assertions)]
use std::path::Path;
use std::path::PathBuf;
#[cfg(debug_assertions)]
use std::sync::atomic::AtomicBool;

#[cfg(debug_assertions)]
use mockito::{Matcher, Server};

use super::*;
#[cfg(debug_assertions)]
use crate::apk::fixture::{Entry as ZipEntry, zip_entries};

const PLAYFAB: &str = "mods/patches/libPlayFabMultiplayer.so";
const ENTRY: &str = "bin/arm64-v8a/libPlayFabMultiplayer.so";
const NAME: &str = "playfab.zip";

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
        entries: vec![Entry {
            entry: ENTRY.to_owned(),
            file: PLAYFAB.to_owned(),
        }],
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
            assert_eq!(archive, NAME);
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
        ["PlayFabMultiplayer-1.9.5-android.zip"]
    );
    assert!(sources.http_origins.is_empty());
    assert_eq!(sources.allowed_hosts, BUILTIN_HOSTS);
    let (archive, files) = &sources.archives[0];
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
