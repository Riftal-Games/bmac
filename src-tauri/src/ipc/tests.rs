use launcher_core::google::play::PlayError;
use launcher_core::google::signin::WINDOW_LABEL;
use launcher_core::keychain::{self, Backend, Key, Secret};
use launcher_core::versiondb::VersionDbError;
use serde_json::json;

use super::{ErrorKind, MAIN_WINDOW, Tokens, main_only};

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
        (ErrorKind::TimedOut, "timed_out"),
    ];
    for (kind, text) in kinds {
        assert_eq!(serde_json::to_value(kind).unwrap(), json!(text));
    }
}

/// The app's command sources, without their test files.
const SOURCES: [(&str, &str); 3] = [
    ("lib.rs", include_str!("../lib.rs")),
    ("google.rs", include_str!("../google.rs")),
    ("download.rs", include_str!("../download.rs")),
];

/// Each `#[tauri::command]` function's name and the first line of its body.
fn commands() -> Vec<(String, String)> {
    let mut found = Vec::new();
    for (file, source) in SOURCES {
        for item in source.split("#[tauri::command]\n").skip(1) {
            let name = item
                .split("fn ")
                .nth(1)
                .and_then(|rest| rest.split('(').next())
                .unwrap_or_else(|| panic!("no fn after a command attribute in {file}"));
            let body = item
                .split_once(" {\n")
                .map(|(_, body)| body)
                .unwrap_or_else(|| panic!("no body for {name} in {file}"));
            let first = body.lines().next().unwrap_or_default().trim();
            found.push((name.to_owned(), first.to_owned()));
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
    assert!(commands.len() >= 10, "{commands:?}");
    for (name, first) in &commands {
        assert!(
            first.starts_with("ipc::main_only(window.label())"),
            "{name} starts with {first:?}"
        );
    }
}

#[test]
fn build_rs_permissions_and_the_handler_list_name_the_same_commands() {
    let mut defined: Vec<String> = commands().into_iter().map(|(name, _)| name).collect();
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
