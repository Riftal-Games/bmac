//! Runs the `mcpelauncher-webview` binary with arguments it must refuse before it opens a window, the way
//! mcpelauncher-client runs it: stdin closed, stdout and stderr piped.

use std::process::{Command, Output, Stdio};

const PREFIX: &str = "ms-xal-0000000048183522://auth";

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_mcpelauncher-webview"))
        .args(args)
        .stdin(Stdio::null())
        .output()
        .expect("run mcpelauncher-webview")
}

fn assert_refused(output: &Output, message: &str) {
    assert_eq!(output.status.code(), Some(signin_window::EXIT_ERROR));
    assert!(output.stdout.is_empty(), "stdout: {:?}", output.stdout);
    assert_eq!(
        String::from_utf8_lossy(&output.stderr),
        format!("{message}\n")
    );
}

#[test]
fn no_arguments_prints_usage_and_fails() {
    assert_refused(&run(&[]), signin_window::USAGE);
}

#[test]
fn a_start_url_that_is_not_https_fails_without_echoing_it() {
    let output = run(&["http://login.example/authorize?state=fake-state", PREFIX]);
    assert_refused(&output, "start URL must be https");
}

#[test]
fn an_end_prefix_without_a_scheme_fails_without_echoing_it() {
    let output = run(&["https://login.example/authorize", "no-scheme-here"]);
    assert_refused(&output, "end-URL prefix must start with a URL scheme");
}
