use std::os::unix::fs::PermissionsExt;
use std::process::Command;
use std::time::SystemTime;

use super::*;

fn scratch(test: &str) -> PathBuf {
    let dir = std::env::temp_dir()
        .join(format!("bmac-gamebundle-{}", std::process::id()))
        .join(test);
    if dir.exists() {
        fs::remove_dir_all(&dir).unwrap();
    }
    fs::create_dir_all(&dir).unwrap();
    fs::canonicalize(dir).unwrap()
}

/// An engine build laid out as the client expects: `bin/<client>` and the sign-in helper beside
/// `Frameworks/mvk-angle/`. The client is a script that resolves its own path as the real client does
/// (`_NSGetExecutablePath` then `realpath`) and prints the sign-in helper it would run, the folder its
/// `../Frameworks/mvk-angle` names, and one environment variable.
fn engine_build(root: &Path, name: &str) -> PathBuf {
    let client = engine_build_without_helper(root, name);
    let helper = client.with_file_name(SIGN_IN_HELPER);
    fs::write(&helper, "#!/bin/sh\n").unwrap();
    fs::set_permissions(&helper, fs::Permissions::from_mode(0o755)).unwrap();
    client
}

fn engine_build_without_helper(root: &Path, name: &str) -> PathBuf {
    let build = root.join(name);
    fs::create_dir_all(build.join("bin")).unwrap();
    fs::create_dir_all(build.join("Frameworks/mvk-angle")).unwrap();
    let client = build.join("bin/mcpelauncher-client");
    fs::write(
        &client,
        "#!/bin/sh\nself=$(realpath \"$0\")\nhere=$(dirname \"$self\")\n\
         if [ -x \"$here/mcpelauncher-webview\" ]; then echo \"$here/mcpelauncher-webview\"; \
         else echo 'mcpelauncher-webview not found'; fi\n\
         cd \"$here/../Frameworks/mvk-angle\" && pwd -P\n\
         echo \"$XDG_DATA_HOME\"\n",
    )
    .unwrap();
    fs::set_permissions(&client, fs::Permissions::from_mode(0o755)).unwrap();
    client
}

fn plist_json(path: &Path) -> serde_json::Value {
    let output = Command::new("/usr/bin/plutil")
        .args(["-convert", "json", "-o", "-"])
        .arg(path)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

fn mtime(path: &Path) -> SystemTime {
    fs::symlink_metadata(path).unwrap().modified().unwrap()
}

#[test]
fn the_info_plist_names_the_app_bmac_with_bmacs_icon() {
    let dir = scratch("plist");
    let path = dir.join("Info.plist");
    fs::write(&path, info_plist("1.2.3")).unwrap();
    let plist = plist_json(&path);
    assert_eq!(plist["CFBundleName"], "bmac");
    assert_eq!(plist["CFBundleDisplayName"], "bmac");
    assert_eq!(plist["CFBundleExecutable"], "bmac");
    assert_eq!(plist["CFBundleIconFile"], "bmac.icns");
    assert_eq!(plist["CFBundleIdentifier"], "games.riftal.bmac.game");
    assert_eq!(plist["CFBundlePackageType"], "APPL");
    assert_eq!(plist["CFBundleShortVersionString"], "1.2.3");
    assert_eq!(plist["CFBundleVersion"], "1.2.3");
    assert_eq!(plist["NSHighResolutionCapable"], true);
}

#[test]
fn the_info_plist_escapes_its_values() {
    let dir = scratch("escape");
    let path = dir.join("Info.plist");
    fs::write(&path, info_plist("1<2&3>")).unwrap();
    assert_eq!(plist_json(&path)["CFBundleVersion"], "1<2&3>");
}

#[test]
fn the_icon_is_the_launchers_icns() {
    assert_eq!(&ICON[..4], b"icns");
    assert_eq!(
        u32::from_be_bytes(ICON[4..8].try_into().unwrap()) as usize,
        ICON.len()
    );
}

#[test]
fn ensure_builds_the_bundle_in_the_data_folder() {
    let root = scratch("build");
    let client = engine_build(&root, "engine");
    let data = root.join("data");

    let bundle = ensure(&data, &client, ICON).unwrap();

    assert!(bundle.refreshed());
    assert_eq!(bundle.app(), data.join("game-app.noindex/bmac.app"));
    assert_eq!(
        bundle.executable(),
        data.join("game-app.noindex/bmac.app/Contents/MacOS/bmac")
    );
    assert_eq!(fs::read_link(bundle.executable()).unwrap(), client);
    assert_eq!(
        fs::read(bundle.app().join("Contents/Resources/bmac.icns")).unwrap(),
        ICON
    );
    assert_eq!(
        fs::read_to_string(bundle.app().join("Contents/Info.plist")).unwrap(),
        info_plist(crate::app_version())
    );
    let leftovers: Vec<_> = fs::read_dir(bundle.app().join("Contents/MacOS"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .filter(|name| name != EXECUTABLE)
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
}

#[test]
fn the_client_started_through_the_bundle_keeps_its_libraries_and_environment() {
    let root = scratch("exec");
    let client = engine_build(&root, "engine");
    let bundle = ensure(&root.join("data"), &client, ICON).unwrap();

    let output = Command::new(bundle.executable())
        .env("XDG_DATA_HOME", "/xdg-data-for-test")
        .output()
        .unwrap();

    assert!(output.status.success());
    let helper = root.join("engine/bin/mcpelauncher-webview");
    let frameworks = root.join("engine/Frameworks/mvk-angle");
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        format!(
            "{}\n{}\n/xdg-data-for-test\n",
            helper.display(),
            frameworks.display()
        )
    );
    assert_eq!(bundle.sign_in_helper(), helper);
}

#[test]
fn the_sign_in_helper_is_found_beside_the_real_client_not_beside_the_link() {
    let root = scratch("helper-beside-client");
    let client = engine_build(&root, "engine");
    let alias_dir = root.join("links");
    fs::create_dir_all(&alias_dir).unwrap();
    let alias = alias_dir.join("mcpelauncher-client");
    symlink(&client, &alias).unwrap();

    let bundle = ensure(&root.join("data"), &alias, ICON).unwrap();

    assert_eq!(
        bundle.sign_in_helper(),
        client.with_file_name(SIGN_IN_HELPER)
    );
    assert!(!bundle.executable().with_file_name(SIGN_IN_HELPER).exists());
}

#[test]
fn a_client_without_the_sign_in_helper_beside_it_is_an_error_and_writes_nothing() {
    let root = scratch("no-helper");
    let data = root.join("data");
    let client = engine_build_without_helper(&root, "engine");
    let expected = client.with_file_name(SIGN_IN_HELPER);

    let error = ensure(&data, &client, ICON).unwrap_err();

    match &error {
        GameBundleError::SignInHelperMissing(path) => assert_eq!(path, &expected),
        other => panic!("{other:?}"),
    }
    assert!(
        error.to_string().contains("mcpelauncher-webview"),
        "{error}"
    );
    assert!(!data.exists());
}

#[test]
fn a_sign_in_helper_that_is_not_an_executable_file_is_an_error() {
    let root = scratch("bad-helper");
    let data = root.join("data");
    let client = engine_build_without_helper(&root, "engine");
    let helper = client.with_file_name(SIGN_IN_HELPER);

    fs::write(&helper, b"").unwrap();
    assert!(matches!(
        ensure(&data, &client, ICON),
        Err(GameBundleError::SignInHelperNotExecutable(path)) if path == helper
    ));

    fs::remove_file(&helper).unwrap();
    fs::create_dir_all(&helper).unwrap();
    fs::set_permissions(&helper, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(matches!(
        ensure(&data, &client, ICON),
        Err(GameBundleError::SignInHelperNotExecutable(path)) if path == helper
    ));
    assert!(!data.exists());
}

#[test]
fn an_up_to_date_bundle_is_left_untouched() {
    let root = scratch("unchanged");
    let client = engine_build(&root, "engine");
    let data = root.join("data");
    let first = ensure(&data, &client, ICON).unwrap();
    let files = [
        first.app().join("Contents/Info.plist"),
        first.app().join("Contents/Resources/bmac.icns"),
        first.executable(),
    ];
    let before: Vec<_> = files.iter().map(|file| mtime(file)).collect();
    std::thread::sleep(std::time::Duration::from_millis(20));

    let second = ensure(&data, &client, ICON).unwrap();

    assert!(!second.refreshed());
    let after: Vec<_> = files.iter().map(|file| mtime(file)).collect();
    assert_eq!(before, after);
}

#[test]
fn a_different_client_relinks_only_the_executable() {
    let root = scratch("client");
    let data = root.join("data");
    let old = engine_build(&root, "old");
    let new = engine_build(&root, "new");
    let app = ensure(&data, &old, ICON).unwrap().app().to_path_buf();

    assert_eq!(
        stale_parts(
            &app,
            &new,
            info_plist(crate::app_version()).as_bytes(),
            ICON
        ),
        [Part::Executable]
    );
    let bundle = ensure(&data, &new, ICON).unwrap();
    assert!(bundle.refreshed());
    assert_eq!(fs::read_link(bundle.executable()).unwrap(), new);
}

#[test]
fn a_different_icon_rewrites_only_the_icon() {
    let root = scratch("icon");
    let data = root.join("data");
    let client = engine_build(&root, "engine");
    let app = ensure(&data, &client, b"icns-old")
        .unwrap()
        .app()
        .to_path_buf();

    assert_eq!(
        stale_parts(
            &app,
            &client,
            info_plist(crate::app_version()).as_bytes(),
            ICON
        ),
        [Part::Icon]
    );
    assert!(ensure(&data, &client, ICON).unwrap().refreshed());
    assert_eq!(
        fs::read(app.join("Contents/Resources/bmac.icns")).unwrap(),
        ICON
    );
}

#[test]
fn a_changed_info_plist_is_rewritten() {
    let root = scratch("plist-changed");
    let data = root.join("data");
    let client = engine_build(&root, "engine");
    let app = ensure(&data, &client, ICON).unwrap().app().to_path_buf();
    fs::write(app.join("Contents/Info.plist"), info_plist("0.0.0")).unwrap();

    assert_eq!(
        stale_parts(
            &app,
            &client,
            info_plist(crate::app_version()).as_bytes(),
            ICON
        ),
        [Part::InfoPlist]
    );
    assert!(ensure(&data, &client, ICON).unwrap().refreshed());
    assert_eq!(
        fs::read_to_string(app.join("Contents/Info.plist")).unwrap(),
        info_plist(crate::app_version())
    );
}

#[test]
fn an_executable_copied_in_by_hand_is_replaced_by_the_link() {
    let root = scratch("copied");
    let data = root.join("data");
    let client = engine_build(&root, "engine");
    let bundle = ensure(&data, &client, ICON).unwrap();
    fs::remove_file(bundle.executable()).unwrap();
    fs::copy(&client, bundle.executable()).unwrap();

    assert!(ensure(&data, &client, ICON).unwrap().refreshed());
    assert_eq!(fs::read_link(bundle.executable()).unwrap(), client);
}

#[test]
fn a_client_path_through_a_link_or_a_relative_path_is_stored_resolved() {
    let root = scratch("resolved");
    let client = engine_build(&root, "engine");
    let alias = root.join("alias");
    symlink(&client, &alias).unwrap();

    let bundle = ensure(&root.join("data"), &alias, ICON).unwrap();
    assert_eq!(fs::read_link(bundle.executable()).unwrap(), client);

    // Tests share the working directory, so the relative path climbs from it rather than changing it.
    let cwd = fs::canonicalize(std::env::current_dir().unwrap()).unwrap();
    let relative: PathBuf = cwd
        .components()
        .skip(1)
        .map(|_| Path::new(".."))
        .chain(client.strip_prefix("/").ok())
        .collect();
    assert!(relative.is_relative());

    let bundle = ensure(&root.join("data-relative"), &relative, ICON).unwrap();
    assert_eq!(fs::read_link(bundle.executable()).unwrap(), client);
}

#[test]
fn a_client_that_cannot_be_read_is_an_error_with_its_cause() {
    let root = scratch("unreadable");
    let client = engine_build(&root, "engine");
    let bin = client.parent().unwrap();
    fs::set_permissions(bin, fs::Permissions::from_mode(0o000)).unwrap();

    let result = ensure(&root.join("data"), &client, ICON);
    fs::set_permissions(bin, fs::Permissions::from_mode(0o755)).unwrap();

    match result {
        Err(GameBundleError::ClientUnreadable { source, .. }) => {
            assert_eq!(source.kind(), io::ErrorKind::PermissionDenied)
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_missing_or_unusable_client_is_an_error_and_writes_nothing() {
    let root = scratch("bad-client");
    let data = root.join("data");
    let folder = root.join("folder");
    fs::create_dir_all(&folder).unwrap();
    let plain = root.join("plain");
    fs::write(&plain, b"").unwrap();

    assert!(matches!(
        ensure(&data, &root.join("missing"), ICON),
        Err(GameBundleError::ClientNotFound(_))
    ));
    assert!(matches!(
        ensure(&data, &folder, ICON),
        Err(GameBundleError::ClientNotAFile(_))
    ));
    assert!(matches!(
        ensure(&data, &plain, ICON),
        Err(GameBundleError::ClientNotExecutable(_))
    ));
    assert!(!data.exists());
}

#[test]
fn a_folder_where_the_executable_goes_is_an_error() {
    let root = scratch("blocked");
    let data = root.join("data");
    let client = engine_build(&root, "engine");
    fs::create_dir_all(bundle_dir(&data).join("Contents/MacOS/bmac/inside")).unwrap();

    let error = ensure(&data, &client, ICON).unwrap_err();

    assert!(matches!(error, GameBundleError::Write { .. }), "{error}");
    let leftovers: Vec<_> = fs::read_dir(bundle_dir(&data).join("Contents/MacOS"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(leftovers, ["bmac"]);
}
