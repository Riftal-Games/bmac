use super::*;

// Hand-written lists in the upstream format. Not copied from the versiondb repo.
const THREE_ENTRIES: &str =
    r#"[[900000101,"1.0.1.1",0],[900000202,"1.0.2.2",1],[900000303,"1.0.3.3",0]]"#;

fn endpoints_for(server: &mockito::Server) -> Endpoints {
    Endpoints {
        versiondb: server.url(),
    }
}

fn version(name: &str, code: u64, beta: bool) -> RemoteVersion {
    RemoteVersion::new(name, code, beta).unwrap()
}

#[test]
fn new_rejects_unsafe_name() {
    for name in ["1.0\u{1b}[31m", "1.0\nx", "", &"1".repeat(65)] {
        assert_eq!(
            RemoteVersion::new(name, 1, false),
            Err(EntryProblem::Name),
            "for {name:?}"
        );
    }
}

#[test]
fn new_accepts_safe_name_and_getters_return_its_fields() {
    let version = RemoteVersion::new("1.27.0.22", 972700022, true).unwrap();
    assert_eq!(version.name(), "1.27.0.22");
    assert_eq!(version.code(), 972700022);
    assert!(version.beta());
    assert_eq!(version.roll_forward_to(), None);
}

#[test]
fn parses_three_element_entries_in_file_order() {
    let versions = parse_list(THREE_ENTRIES.as_bytes()).unwrap();
    assert_eq!(
        versions,
        vec![
            version("1.0.1.1", 900000101, false),
            version("1.0.2.2", 900000202, true),
            version("1.0.3.3", 900000303, false),
        ]
    );
}

#[test]
fn parses_four_element_entry_as_roll_forward_range() {
    let versions = parse_list(br#"[[900000101,"1.0.1.1",0,900000199]]"#).unwrap();
    assert_eq!(versions[0].roll_forward_to(), Some(900000199));
    assert_eq!(versions[0].name(), "1.0.1.1");
    assert_eq!(versions[0].code(), 900000101);
    assert!(!versions[0].beta());
}

#[test]
fn fourth_element_not_above_code_is_not_a_range() {
    let versions = parse_list(br#"[[900000101,"1.0.1.1",1,900000101]]"#).unwrap();
    assert_eq!(versions, vec![version("1.0.1.1", 900000101, true)]);
}

#[test]
fn parses_empty_list() {
    assert_eq!(parse_list(b"[]").unwrap(), Vec::new());
}

#[test]
fn malformed_entry_error_names_index_not_body() {
    let body = br#"[[900000101,"1.0.1.1",0],[900000202,"leaky-name-xyz",7]]"#;
    let error = parse_list(body).unwrap_err();
    assert_eq!(
        error,
        ParseError::Entry {
            index: 1,
            problem: EntryProblem::Beta
        }
    );
    let display = error.to_string();
    assert!(display.contains("entry 1"), "no index in {display:?}");
    for text in [display, format!("{error:?}")] {
        assert!(!text.contains("leaky-name-xyz"), "body leaked in {text:?}");
    }
}

#[test]
fn each_malformed_entry_shape_is_rejected() {
    let cases: [(&str, EntryProblem); 7] = [
        (r#"[{"code":1}]"#, EntryProblem::NotAList),
        (r#"[[1,"1.0"]]"#, EntryProblem::Length(2)),
        (r#"[[1,"1.0",0,2,3]]"#, EntryProblem::Length(5)),
        (r#"[[-1,"1.0",0]]"#, EntryProblem::Code),
        (r#"[[1,2,0]]"#, EntryProblem::Name),
        (r#"[[1,"",0]]"#, EntryProblem::Name),
        (r#"[[1,"1.0",0,"x"]]"#, EntryProblem::RollForward),
    ];
    for (body, problem) in cases {
        assert_eq!(
            parse_list(body.as_bytes()).unwrap_err(),
            ParseError::Entry { index: 0, problem },
            "for {body}"
        );
    }
}

/// Parses a one-entry list whose name is `name`, and checks the error names the entry without echoing it.
fn assert_name_rejected(name: &str) {
    let body = serde_json::json!([[900000101, "1.0.1.1", 0], [900000202, name, 0]]).to_string();
    let error = parse_list(body.as_bytes()).unwrap_err();
    assert_eq!(
        error,
        ParseError::Entry {
            index: 1,
            problem: EntryProblem::Name
        },
        "for {name:?}"
    );
    for text in [error.to_string(), format!("{error:?}")] {
        assert!(!text.contains('\u{1b}'), "escape in {text:?}");
        assert!(
            !text.contains('\n') && !text.contains('\t'),
            "control char in {text:?}"
        );
        if !name.is_empty() {
            assert!(!text.contains(name), "name echoed in {text:?}");
        }
    }
}

#[test]
fn name_with_ansi_escape_is_rejected() {
    assert_name_rejected("1.0.2.2\u{1b}[31m");
}

#[test]
fn name_with_newline_is_rejected() {
    assert_name_rejected("1.0.2.2\nfake 1 release");
}

#[test]
fn name_with_tab_is_rejected() {
    assert_name_rejected("1.0.2.2\t999");
}

#[test]
fn empty_name_is_rejected() {
    assert_name_rejected("");
}

#[test]
fn name_of_65_chars_is_rejected() {
    assert_name_rejected(&"1".repeat(65));
}

#[test]
fn name_with_other_disallowed_characters_is_rejected() {
    for name in [
        ".1.0",
        "-1.0",
        "+1.0",
        "1.0 beta",
        "1.0/2",
        "1.0_2",
        "1.0\u{e9}",
        "1.0\u{7f}",
    ] {
        assert_name_rejected(name);
    }
}

#[test]
fn name_of_64_allowed_chars_is_accepted() {
    let name = format!("1.2-beta+B{}", "9".repeat(54));
    assert_eq!(name.len(), 64);
    let body = serde_json::json!([[900000101, name, 1]]).to_string();
    let versions = parse_list(body.as_bytes()).unwrap();
    assert_eq!(versions, vec![version(&name, 900000101, true)]);
}

#[test]
fn non_list_and_non_json_are_rejected() {
    assert_eq!(parse_list(br#"{"a":1}"#).unwrap_err(), ParseError::NotAList);
    let error = parse_list(b"<html>leaky</html>").unwrap_err();
    assert!(
        matches!(error, ParseError::NotJson { line: 1, .. }),
        "{error:?}"
    );
    assert!(!error.to_string().contains("leaky"));
}

#[test]
fn json_has_only_name_code_beta_and_runs_on_this_mac() {
    let versions =
        parse_list(br#"[[900000101,"1.0.1.1",1,900000199],[972107201,"1.21.72.01",0]]"#).unwrap();
    assert_eq!(
        serde_json::to_string(&versions).unwrap(),
        concat!(
            r#"[{"name":"1.0.1.1","code":900000101,"beta":true,"runs_on_this_mac":false},"#,
            r#"{"name":"1.21.72.01","code":972107201,"beta":false,"runs_on_this_mac":true}]"#,
        )
    );
}

#[test]
fn new_and_parse_set_runs_on_this_mac_from_the_name() {
    assert!(!version("1.0.1.1", 900000101, false).runs_on_this_mac());
    assert!(version("1.21.72.01", 972107201, false).runs_on_this_mac());
    assert!(version("1.21.70.20", 972107020, true).runs_on_this_mac());
    let parsed =
        parse_list(br#"[[972108003,"1.21.80.3",0],[972107201,"1.21.72.01",0,972107299]]"#).unwrap();
    assert!(!parsed[0].runs_on_this_mac());
    assert!(parsed[1].runs_on_this_mac());
}

#[test]
fn list_url_joins_base_and_arm64_file() {
    let endpoints = Endpoints {
        versiondb: "http://example.invalid/db/".to_owned(),
    };
    assert_eq!(
        list_url(&endpoints),
        "http://example.invalid/db/versions.arm64-v8a.json.min"
    );
}

#[test]
fn fetch_remote_downloads_and_parses_the_arm64_list() {
    let mut server = mockito::Server::new();
    let mock = server
        .mock("GET", "/versions.arm64-v8a.json.min")
        .with_body(THREE_ENTRIES)
        .create();
    let versions = fetch_remote(&Http::new(), &endpoints_for(&server)).unwrap();
    assert_eq!(versions.len(), 3);
    assert_eq!(versions[2], version("1.0.3.3", 900000303, false));
    mock.assert();
}

#[test]
fn fetch_remote_reports_non_200_status() {
    let mut server = mockito::Server::new();
    server
        .mock("GET", "/versions.arm64-v8a.json.min")
        .with_status(404)
        .with_body("Not Found")
        .create();
    let error = fetch_remote(&Http::new(), &endpoints_for(&server)).unwrap_err();
    assert_eq!(error, VersionDbError::Http(HttpError::Status(404)));
    let text = error.to_string();
    assert!(text.contains("404"), "{text}");
    assert!(!text.contains(&server.url()), "URL leaked: {text}");
}

#[test]
fn fetch_remote_reports_malformed_body() {
    let mut server = mockito::Server::new();
    server
        .mock("GET", "/versions.arm64-v8a.json.min")
        .with_body(r#"[[900000101,"1.0.1.1",0],"oops"]"#)
        .create();
    let error = fetch_remote(&Http::new(), &endpoints_for(&server)).unwrap_err();
    assert_eq!(
        error,
        VersionDbError::Parse(ParseError::Entry {
            index: 1,
            problem: EntryProblem::NotAList
        })
    );
}

#[test]
fn code_of_returns_the_code_of_the_exact_name() {
    let mut server = mockito::Server::new();
    let mock = server
        .mock("GET", "/versions.arm64-v8a.json.min")
        .with_body(THREE_ENTRIES)
        .create();
    let code = code_of(&Http::new(), &endpoints_for(&server), "1.0.2.2");
    assert_eq!(code, Ok(900000202));
    mock.assert();
}

#[test]
fn code_of_refuses_a_name_not_in_the_list() {
    let mut server = mockito::Server::new();
    server
        .mock("GET", "/versions.arm64-v8a.json.min")
        .with_body(THREE_ENTRIES)
        .create();
    for name in ["1.0.2", "1.0.2.20", "1.0.2.2 ", "", "1.0.2.2\n"] {
        let error = code_of(&Http::new(), &endpoints_for(&server), name).unwrap_err();
        assert_eq!(error, VersionDbError::NotListed, "{name:?}");
        assert_eq!(error.to_string(), "the version is not in the version list");
    }
}

#[test]
fn code_of_passes_on_a_failed_download() {
    let mut server = mockito::Server::new();
    server
        .mock("GET", "/versions.arm64-v8a.json.min")
        .with_status(404)
        .create();
    let error = code_of(&Http::new(), &endpoints_for(&server), "1.0.2.2").unwrap_err();
    assert_eq!(error, VersionDbError::Http(HttpError::Status(404)));
}
