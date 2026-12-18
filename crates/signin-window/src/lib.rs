//! The pure parts of `mcpelauncher-webview`, the window mcpelauncher-client opens for the Microsoft sign-in page.
//!
//! The client runs the program with the start URL and an end-URL prefix, waits for it to exit, and reads one chunk
//! of at most 1024 bytes from its stdout (ADR-003, "What a bmac-owned UI must implement (option A)"). The URL that
//! starts with the prefix carries the authorization result, so it is a secret: [`EndUrl`] never prints it, and
//! [`finish`] writes it once, to stdout, and nowhere else.

use std::ffi::OsString;
use std::fmt;
use std::io::Write;

/// The client reads the helper's stdout with a single `read` into a buffer of this size.
pub const CLIENT_READ_LIMIT: usize = 1024;

/// The longest line written to stdout, URL and newline: all the client's one `read` can take. Microsoft's result
/// runs past 512 bytes, so `PIPE_BUF` is too small a limit. The helper is the pipe's only writer and the pipe is
/// empty when the line goes out in one `write`; a macOS pipe buffer holds far more than 1024 bytes, so the kernel
/// takes the whole line at once. The risk left is the client's single `read`, which could return part of the line;
/// bmac-core replaces it with a read to end of file in T-053.
pub const STDOUT_LINE_LIMIT: usize = CLIENT_READ_LIMIT;
const _: () = assert!(STDOUT_LINE_LIMIT <= CLIENT_READ_LIMIT);

/// How the window's process presents itself to macOS. A regular app that becomes active while a full-screen game
/// is in front makes macOS switch to another Space, and the window opens there, out of sight. An accessory app has
/// no Dock icon or menu bar of its own, and its window opens on the Space in front, over the game.
pub const ACTIVATION_POLICY: tao::platform::macos::ActivationPolicy =
    tao::platform::macos::ActivationPolicy::Accessory;

/// An item of the window's menu, built from muda's predefined items. There is no Hide: an accessory app has no Dock
/// icon or Cmd+Tab entry to bring a hidden window back, and the game would wait on it until the timeout. There is
/// no Quit either: quitting is the same as closing the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuItem {
    CloseWindow,
    Undo,
    Redo,
    Separator,
    Cut,
    Copy,
    Paste,
    SelectAll,
}

/// The first menu, titled "Sign in".
pub const APP_MENU: &[MenuItem] = &[MenuItem::CloseWindow];

/// The Edit menu. Cut, copy, paste and select all reach WKWebView only through menu key equivalents.
pub const EDIT_MENU: &[MenuItem] = &[
    MenuItem::Undo,
    MenuItem::Redo,
    MenuItem::Separator,
    MenuItem::Cut,
    MenuItem::Copy,
    MenuItem::Paste,
    MenuItem::SelectAll,
];

/// The end URL was written to stdout.
pub const EXIT_SIGNED_IN: i32 = 0;
/// The player closed the window, quit, or let it time out. The client shows its sign-in error.
pub const EXIT_CANCELLED: i32 = 1;
/// Bad arguments, a webview that could not start, or a result that could not be delivered.
pub const EXIT_ERROR: i32 = 2;

pub const USAGE: &str = "usage: mcpelauncher-webview <start-url> <end-url-prefix>";

#[derive(Debug, PartialEq, Eq)]
pub enum ArgsError {
    WrongCount,
    NotUtf8,
    StartNotHttps,
    BadEndPrefix,
}

impl fmt::Display for ArgsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            ArgsError::WrongCount => USAGE,
            ArgsError::NotUtf8 => "arguments must be UTF-8",
            ArgsError::StartNotHttps => "start URL must be https",
            ArgsError::BadEndPrefix => "end-URL prefix must start with a URL scheme",
        })
    }
}

#[derive(Debug)]
pub struct Args {
    pub start_url: String,
    pub end_prefix: EndPrefix,
}

/// Reads `argv`: the program path, the start URL, the end-URL prefix. Nothing else is accepted.
pub fn parse_args<I: IntoIterator<Item = OsString>>(argv: I) -> Result<Args, ArgsError> {
    let mut rest = argv.into_iter().skip(1);
    let (Some(start), Some(end), None) = (rest.next(), rest.next(), rest.next()) else {
        return Err(ArgsError::WrongCount);
    };
    let start_url = start.into_string().map_err(|_| ArgsError::NotUtf8)?;
    let end_prefix = end.into_string().map_err(|_| ArgsError::NotUtf8)?;
    if !is_https(&start_url) && !is_debug_loopback(&start_url) {
        return Err(ArgsError::StartNotHttps);
    }
    Ok(Args {
        start_url,
        end_prefix: EndPrefix::parse(&end_prefix)?,
    })
}

fn is_https(url: &str) -> bool {
    url.get(..8)
        .is_some_and(|scheme| scheme.eq_ignore_ascii_case("https://"))
}

/// Debug builds also take a plain-http page on 127.0.0.1, so the window can be checked against a local server that
/// redirects to an end URL. Release builds take https only.
fn is_debug_loopback(url: &str) -> bool {
    cfg!(debug_assertions) && url.starts_with("http://127.0.0.1:")
}

/// The prefix of the URL the sign-in page sends the browser to when it is done, such as `ms-xal-<title id>://auth`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EndPrefix {
    prefix: String,
    scheme_len: usize,
}

impl EndPrefix {
    /// Accepts a prefix that begins with an RFC 3986 scheme and a colon, and holds no whitespace or control
    /// characters.
    pub fn parse(prefix: &str) -> Result<Self, ArgsError> {
        let scheme_len = prefix.find(':').ok_or(ArgsError::BadEndPrefix)?;
        let scheme = &prefix[..scheme_len];
        let valid_scheme = scheme.starts_with(|c: char| c.is_ascii_alphabetic())
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
        if !valid_scheme || prefix.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Err(ArgsError::BadEndPrefix);
        }
        Ok(EndPrefix {
            prefix: prefix.to_string(),
            scheme_len,
        })
    }

    /// The end URL, if `url` starts with this prefix. URL schemes are case-insensitive, so the scheme is compared
    /// that way and the result carries the prefix exactly as the client gave it: the client checks it byte for byte.
    pub fn end_url(&self, url: &str) -> Option<EndUrl> {
        // Bytes, not `str`: the URL may have a multi-byte character where the prefix's scheme ends.
        let (scheme, after_scheme) = self.prefix.as_bytes().split_at(self.scheme_len);
        let head = url.as_bytes().get(..self.prefix.len())?;
        let matches = head[..self.scheme_len].eq_ignore_ascii_case(scheme)
            && &head[self.scheme_len..] == after_scheme;
        let tail = url.get(self.prefix.len()..)?;
        matches.then(|| EndUrl(format!("{}{tail}", self.prefix)))
    }
}

/// A URL that starts with the end prefix. It carries the authorization result, so `Debug` hides it and there is
/// no `Display`.
#[derive(PartialEq, Eq)]
pub struct EndUrl(String);

impl fmt::Debug for EndUrl {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("EndUrl(..)")
    }
}

/// How the window ended.
#[derive(Debug)]
pub enum Outcome {
    SignedIn(EndUrl),
    Closed,
    TimedOut,
    WebviewFailed,
}

/// Delivers `outcome` to the client and returns the exit status. Only `SignedIn` writes to `stdout`: the URL and a
/// newline in one `write` call, as the client reads a single chunk. Everything else writes one short line to
/// `stderr` that never contains a URL.
pub fn finish<O: Write, E: Write>(outcome: Outcome, stdout: &mut O, stderr: &mut E) -> i32 {
    let (code, message) = match outcome {
        Outcome::SignedIn(url) => match write_once(stdout, url) {
            Ok(()) => return EXIT_SIGNED_IN,
            Err(message) => (EXIT_ERROR, message),
        },
        Outcome::Closed => (EXIT_CANCELLED, "sign-in window closed"),
        Outcome::TimedOut => (EXIT_CANCELLED, "sign-in window timed out"),
        Outcome::WebviewFailed => (EXIT_ERROR, "sign-in window could not open a webview"),
    };
    // The client reads stderr only after the process exits, and shows it in its error window.
    let _ = writeln!(stderr, "{message}");
    code
}

fn write_once<O: Write>(stdout: &mut O, EndUrl(url): EndUrl) -> Result<(), &'static str> {
    if url.chars().any(char::is_control) {
        return Err("sign-in result was not a single line");
    }
    let mut line = url.into_bytes();
    line.push(b'\n');
    if line.len() > STDOUT_LINE_LIMIT {
        return Err("sign-in result is too long to deliver in one piece");
    }
    match stdout.write(&line) {
        Ok(written) if written == line.len() => Ok(()),
        _ => Err("sign-in result could not be written"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io;

    const PREFIX: &str = "ms-xal-0000000048183522://auth";
    const RESULT: &str =
        "ms-xal-0000000048183522://auth/?code=fake-code-for-tests&state=fake-state";

    fn argv(items: &[&str]) -> Vec<OsString> {
        std::iter::once("mcpelauncher-webview")
            .chain(items.iter().copied())
            .map(OsString::from)
            .collect()
    }

    fn prefix() -> EndPrefix {
        EndPrefix::parse(PREFIX).unwrap()
    }

    #[test]
    fn reads_start_url_and_end_prefix() {
        let args = parse_args(argv(&["https://login.example/authorize?x=1", PREFIX])).unwrap();
        assert_eq!(args.start_url, "https://login.example/authorize?x=1");
        assert_eq!(args.end_prefix, prefix());
    }

    #[test]
    fn rejects_a_missing_or_extra_argument() {
        assert_eq!(parse_args(argv(&[])).unwrap_err(), ArgsError::WrongCount);
        assert_eq!(
            parse_args(argv(&["https://login.example/"])).unwrap_err(),
            ArgsError::WrongCount
        );
        assert_eq!(
            parse_args(argv(&["https://login.example/", PREFIX, "extra"])).unwrap_err(),
            ArgsError::WrongCount
        );
    }

    #[test]
    fn rejects_a_start_url_that_is_not_https() {
        for start in [
            "http://login.example/",
            "file:///etc/hosts",
            "javascript:alert(1)",
            "login.example",
        ] {
            assert_eq!(
                parse_args(argv(&[start, PREFIX])).unwrap_err(),
                ArgsError::StartNotHttps,
                "{start}"
            );
        }
        assert!(parse_args(argv(&["HTTPS://login.example/", PREFIX])).is_ok());
        for start in [
            "http://localhost:8000/",
            "http://127.0.0.1.example/",
            "http://127.0.0.10:80/",
        ] {
            assert_eq!(
                parse_args(argv(&[start, PREFIX])).unwrap_err(),
                ArgsError::StartNotHttps,
                "{start}"
            );
        }
    }

    #[test]
    fn a_loopback_http_page_is_accepted_only_in_debug_builds() {
        let parsed = parse_args(argv(&["http://127.0.0.1:8000/start", PREFIX]));
        if cfg!(debug_assertions) {
            assert!(parsed.is_ok());
        } else {
            assert_eq!(parsed.unwrap_err(), ArgsError::StartNotHttps);
        }
    }

    #[test]
    fn rejects_an_end_prefix_without_a_scheme() {
        for bad in [
            "",
            "auth",
            "://auth",
            "1ms://auth",
            "ms xal://auth",
            "ms-xal://au\nth",
        ] {
            assert_eq!(
                EndPrefix::parse(bad).unwrap_err(),
                ArgsError::BadEndPrefix,
                "{bad:?}"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn rejects_arguments_that_are_not_utf8() {
        use std::os::unix::ffi::OsStringExt;
        let mut args = argv(&["https://login.example/"]);
        args.push(OsString::from_vec(vec![0x6d, 0xff, 0x3a]));
        assert_eq!(parse_args(args).unwrap_err(), ArgsError::NotUtf8);
    }

    #[test]
    fn matches_urls_that_start_with_the_prefix() {
        assert_eq!(prefix().end_url(RESULT), Some(EndUrl(RESULT.to_string())));
        assert_eq!(prefix().end_url(PREFIX), Some(EndUrl(PREFIX.to_string())));
    }

    #[test]
    fn leaves_other_urls_to_the_page() {
        for url in [
            "https://login.live.com/oauth20_authorize.srf?redirect_uri=ms-xal-0000000048183522://auth",
            "ms-xal-0000000048183522://aut",
            "ms-xal-1://auth",
            "",
            "ms-xal-0000000048183522:/",
        ] {
            assert_eq!(prefix().end_url(url), None, "{url}");
        }
    }

    #[test]
    fn matches_the_scheme_in_any_case_and_returns_the_client_prefix() {
        let shouted = RESULT.replacen("ms-xal", "MS-XAL", 1);
        assert_eq!(prefix().end_url(&shouted), Some(EndUrl(RESULT.to_string())));
    }

    #[test]
    fn compares_the_part_after_the_scheme_exactly() {
        let other_host = RESULT.replacen("://auth", "://AUTH", 1);
        assert_eq!(prefix().end_url(&other_host), None);
    }

    #[test]
    fn a_multibyte_character_where_the_scheme_ends_is_no_match() {
        assert_eq!(
            prefix().end_url("ms-xal-000000004818352\u{e9}//auth/?x"),
            None
        );
    }

    #[test]
    fn the_window_runs_as_an_accessory_app_so_it_opens_on_a_full_screen_games_space() {
        assert_eq!(
            ACTIVATION_POLICY,
            tao::platform::macos::ActivationPolicy::Accessory
        );
    }

    #[test]
    fn the_menu_has_no_hide_item_since_an_accessory_app_cannot_be_unhidden() {
        assert_eq!(APP_MENU, [MenuItem::CloseWindow]);
    }

    #[test]
    fn the_stdout_line_limit_is_the_clients_single_read() {
        assert_eq!(STDOUT_LINE_LIMIT, 1024);
        assert_eq!(STDOUT_LINE_LIMIT, CLIENT_READ_LIMIT);
    }

    /// Pads the prefix to a URL whose line, newline included, is `line_len` bytes.
    fn url_of_line_len(line_len: usize) -> String {
        format!("{PREFIX}{}", "a".repeat(line_len - 1 - PREFIX.len()))
    }

    #[test]
    fn a_line_of_up_to_1024_bytes_is_written_whole() {
        for line_len in [513, 1024] {
            let url = url_of_line_len(line_len);
            let (reader, writer) = rustix::pipe::pipe().unwrap();
            let mut writer = std::fs::File::from(writer);
            let mut err = Vec::new();

            let code = finish(
                Outcome::SignedIn(prefix().end_url(&url).unwrap()),
                &mut writer,
                &mut err,
            );
            drop(writer);

            assert_eq!(code, EXIT_SIGNED_IN, "{}", String::from_utf8_lossy(&err));
            let mut buf = [0u8; CLIENT_READ_LIMIT];
            let read = rustix::io::read(&reader, &mut buf).unwrap();
            assert!(
                buf[..read] == *format!("{url}\n").as_bytes(),
                "line of {line_len} bytes"
            );
        }
    }

    #[test]
    fn a_line_longer_than_the_clients_read_is_an_error() {
        let (code, out, err) = run(Outcome::SignedIn(
            prefix().end_url(&url_of_line_len(1025)).unwrap(),
        ));
        assert_eq!(code, EXIT_ERROR);
        assert!(out.0.is_empty());
        assert!(!err.contains(PREFIX), "{err}");
    }

    #[test]
    fn a_line_longer_than_the_limit_is_an_error() {
        let long = format!("{PREFIX}{}", "a".repeat(STDOUT_LINE_LIMIT - PREFIX.len()));
        let (code, out, err) = run(Outcome::SignedIn(prefix().end_url(&long).unwrap()));
        assert_eq!(code, EXIT_ERROR);
        assert!(out.0.is_empty());
        assert!(!err.contains(PREFIX), "{err}");

        let longest = format!(
            "{PREFIX}{}",
            "a".repeat(STDOUT_LINE_LIMIT - PREFIX.len() - 1)
        );
        let (code, out, _) = run(Outcome::SignedIn(prefix().end_url(&longest).unwrap()));
        assert_eq!(code, EXIT_SIGNED_IN);
        assert_eq!(out.0, vec![format!("{longest}\n").into_bytes()]);
    }

    #[test]
    fn does_not_split_a_multibyte_character() {
        assert_eq!(
            prefix().end_url("ms-xal-0000000048183522://aut\u{e9}"),
            None
        );
    }

    #[test]
    fn debug_output_hides_the_end_url() {
        let shown = format!(
            "{:?} {:?}",
            prefix().end_url(RESULT).unwrap(),
            Outcome::SignedIn(prefix().end_url(RESULT).unwrap())
        );
        assert!(!shown.contains("fake-code"), "{shown}");
        assert!(!shown.contains(PREFIX), "{shown}");
    }

    /// Records every `write` call separately, to check the URL goes out in exactly one.
    #[derive(Default)]
    struct Calls(Vec<Vec<u8>>);

    impl Write for Calls {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.0.push(buf.to_vec());
            Ok(buf.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    fn run(outcome: Outcome) -> (i32, Calls, String) {
        let mut out = Calls::default();
        let mut err = Vec::new();
        let code = finish(outcome, &mut out, &mut err);
        (code, out, String::from_utf8(err).unwrap())
    }

    #[test]
    fn signed_in_writes_the_url_once_and_exits_zero() {
        let (code, out, err) = run(Outcome::SignedIn(prefix().end_url(RESULT).unwrap()));
        assert_eq!(code, EXIT_SIGNED_IN);
        assert_eq!(out.0, vec![format!("{RESULT}\n").into_bytes()]);
        assert_eq!(err, "");
    }

    #[test]
    fn closed_and_timed_out_exit_non_zero_with_no_stdout() {
        for outcome in [Outcome::Closed, Outcome::TimedOut] {
            let (code, out, err) = run(outcome);
            assert_eq!(code, EXIT_CANCELLED);
            assert!(out.0.is_empty());
            assert!(err.ends_with('\n') && err.lines().count() == 1, "{err:?}");
        }
    }

    #[test]
    fn a_webview_failure_is_an_error() {
        let (code, out, err) = run(Outcome::WebviewFailed);
        assert_eq!(code, EXIT_ERROR);
        assert!(out.0.is_empty());
        assert!(!err.is_empty());
    }

    #[test]
    fn a_url_with_a_line_break_is_an_error() {
        let url = prefix().end_url(&format!("{PREFIX}?code=a\nb")).unwrap();
        let (code, out, err) = run(Outcome::SignedIn(url));
        assert_eq!(code, EXIT_ERROR);
        assert!(out.0.is_empty());
        assert!(!err.contains("code=a"), "{err}");
    }

    struct Short;

    impl Write for Short {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            Ok(buf.len() / 2)
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    struct Broken;

    impl Write for Broken {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::Error::from(io::ErrorKind::BrokenPipe))
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn a_short_or_failed_stdout_write_is_an_error() {
        let mut err = Vec::new();
        let code = finish(
            Outcome::SignedIn(prefix().end_url(RESULT).unwrap()),
            &mut Short,
            &mut err,
        );
        assert_eq!(code, EXIT_ERROR);
        assert!(!String::from_utf8_lossy(&err).contains("fake-code"));

        let mut err = Vec::new();
        let code = finish(
            Outcome::SignedIn(prefix().end_url(RESULT).unwrap()),
            &mut Broken,
            &mut err,
        );
        assert_eq!(code, EXIT_ERROR);
        assert!(!String::from_utf8_lossy(&err).contains("fake-code"));
    }

    #[test]
    fn stderr_lines_stay_short() {
        for outcome in [Outcome::Closed, Outcome::TimedOut, Outcome::WebviewFailed] {
            let (_, _, err) = run(outcome);
            assert!(err.len() <= 80, "{err:?}");
        }
    }
}
