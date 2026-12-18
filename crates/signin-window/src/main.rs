//! `mcpelauncher-webview`: shows Microsoft's sign-in page for mcpelauncher-client and hands the end URL back to it.
//!
//! Usage: `mcpelauncher-webview <start-url> <end-url-prefix>`. The client finds this program next to its own binary
//! or on `PATH` (docs/upstream/xbox-sign-in.md). Exit status and output follow `signin_window::finish`.

use std::fs::File;
use std::io::{self, Write};
use std::time::{Duration, Instant};

use muda::{Menu, PredefinedMenuItem, Submenu};
use signin_window::{
    ACTIVATION_POLICY, APP_MENU, EDIT_MENU, EXIT_ERROR, EndPrefix, EndUrl, MenuItem, Outcome,
    finish, parse_args,
};
use tao::dpi::LogicalSize;
use tao::event::{Event, StartCause, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::platform::macos::EventLoopExtMacOS;
use tao::window::{Window, WindowBuilder};
use wry::{NewWindowResponse, WebView, WebViewBuilder};

/// The game waits on this process, so a window left open must not hold it forever. Ten minutes matches the
/// Google sign-in window's limit.
const TIMEOUT: Duration = Duration::from_secs(10 * 60);

enum UserEvent {
    EndReached(EndUrl),
}

/// The client's stdout and stderr pipes, kept on private descriptors.
struct ResultPipes {
    stdout: File,
    stderr: File,
}

impl ResultPipes {
    /// Moves the client's pipes to private close-on-exec descriptors and points fds 1 and 2 at /dev/null. The
    /// client reads one 1024-byte chunk of stdout and blocks on it before it reads stderr, so anything WebKit or
    /// AppKit print there would either corrupt the result or fill the pipe and stall both processes.
    fn take() -> io::Result<Self> {
        let stdout = File::from(rustix::io::fcntl_dupfd_cloexec(io::stdout(), 3)?);
        let stderr = File::from(rustix::io::fcntl_dupfd_cloexec(io::stderr(), 3)?);
        let null = File::options().write(true).open("/dev/null")?;
        rustix::stdio::dup2_stdout(&null)?;
        rustix::stdio::dup2_stderr(&null)?;
        Ok(ResultPipes { stdout, stderr })
    }
}

fn main() {
    let mut pipes = match ResultPipes::take() {
        Ok(pipes) => pipes,
        Err(_) => {
            eprintln!("sign-in window could not set up its output");
            std::process::exit(EXIT_ERROR);
        }
    };
    if let Ok(panic_stderr) = pipes.stderr.try_clone() {
        // A panic message from a dependency could quote a URL, so only a fixed line goes out.
        std::panic::set_hook(Box::new(move |_| {
            let _ = (&panic_stderr).write_all(b"sign-in window failed\n");
        }));
    }

    let args = match parse_args(std::env::args_os()) {
        Ok(args) => args,
        Err(error) => {
            let _ = writeln!(pipes.stderr, "{error}");
            std::process::exit(EXIT_ERROR);
        }
    };

    let mut event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    event_loop.set_activation_policy(ACTIVATION_POLICY);
    let window = match WindowBuilder::new()
        .with_title("Sign in")
        .with_inner_size(LogicalSize::new(500.0, 700.0))
        .with_min_inner_size(LogicalSize::new(360.0, 480.0))
        // Floating until the player first focuses it, so it opens above a windowed game even if macOS does not
        // hand this process the focus. A full-screen game minimises itself when it loses focus.
        .with_always_on_top(true)
        .build(&event_loop)
    {
        Ok(window) => window,
        Err(_) => exit_with(Outcome::WebviewFailed, &mut pipes),
    };
    let webview = match build_webview(
        &window,
        &args.start_url,
        args.end_prefix,
        event_loop.create_proxy(),
    ) {
        Ok(webview) => webview,
        Err(_) => exit_with(Outcome::WebviewFailed, &mut pipes),
    };

    let deadline = Instant::now() + TIMEOUT;
    let mut menu: Option<Menu> = None;
    let mut floating = true;
    let mut exit_code = None;
    event_loop.run(move |event, _, control_flow| {
        // Keeps the webview alive for as long as the loop runs.
        let _ = &webview;
        if exit_code.is_none() {
            *control_flow = ControlFlow::WaitUntil(deadline);
        }
        let outcome = match event {
            Event::NewEvents(StartCause::Init) => {
                menu.get_or_insert_with(edit_menu);
                window.set_focus();
                None
            }
            Event::NewEvents(StartCause::ResumeTimeReached { .. }) => Some(Outcome::TimedOut),
            Event::UserEvent(UserEvent::EndReached(url)) => Some(Outcome::SignedIn(url)),
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => Some(Outcome::Closed),
            Event::WindowEvent {
                event: WindowEvent::Focused(true),
                ..
            } if floating => {
                floating = false;
                window.set_always_on_top(false);
                None
            }
            // A quit that is not a window close ends the process without a close event, and AppKit would exit 0
            // with no output, which the client reads as a silent empty result.
            Event::LoopDestroyed => std::process::exit(
                exit_code
                    .unwrap_or_else(|| finish(Outcome::Closed, &mut io::sink(), &mut pipes.stderr)),
            ),
            _ => None,
        };
        if let Some(outcome) = outcome
            && exit_code.is_none()
        {
            let code = finish(outcome, &mut pipes.stdout, &mut pipes.stderr);
            exit_code = Some(code);
            *control_flow = ControlFlow::ExitWithCode(code);
        }
    });
}

fn exit_with(outcome: Outcome, pipes: &mut ResultPipes) -> ! {
    std::process::exit(finish(outcome, &mut pipes.stdout, &mut pipes.stderr))
}

/// The sign-in page, with every navigation to the end prefix stopped before it loads and passed to the event loop.
fn build_webview(
    window: &Window,
    start_url: &str,
    end_prefix: EndPrefix,
    proxy: EventLoopProxy<UserEvent>,
) -> wry::Result<WebView> {
    let popup_prefix = end_prefix.clone();
    let popup_proxy = proxy.clone();
    WebViewBuilder::new()
        .with_url(start_url)
        // A non-persistent data store: Microsoft's cookies and the page's storage stay in memory and go when the
        // window closes, so nothing from the sign-in is written to disk.
        .with_incognito(true)
        .with_navigation_handler(move |url| match end_prefix.end_url(&url) {
            Some(end_url) => {
                let _ = proxy.send_event(UserEvent::EndReached(end_url));
                false
            }
            None => true,
        })
        .with_new_window_req_handler(move |url, _| {
            if let Some(end_url) = popup_prefix.end_url(&url) {
                let _ = popup_proxy.send_event(UserEvent::EndReached(end_url));
            }
            NewWindowResponse::Deny
        })
        .build(window)
}

/// The window's menu bar, from [`APP_MENU`] and [`EDIT_MENU`]. An accessory app does not show it, but its key
/// equivalents still reach the window.
fn edit_menu() -> Menu {
    let menu = Menu::new();
    for (title, items) in [("Sign in", APP_MENU), ("Edit", EDIT_MENU)] {
        let items: Vec<PredefinedMenuItem> = items.iter().map(|&item| predefined(item)).collect();
        let refs: Vec<&dyn muda::IsMenuItem> = items.iter().map(|item| item as _).collect();
        if let Ok(submenu) = Submenu::with_items(title, true, &refs) {
            let _ = menu.append(&submenu);
        }
    }
    menu.init_for_nsapp();
    menu
}

fn predefined(item: MenuItem) -> PredefinedMenuItem {
    match item {
        MenuItem::CloseWindow => PredefinedMenuItem::close_window(None),
        MenuItem::Undo => PredefinedMenuItem::undo(None),
        MenuItem::Redo => PredefinedMenuItem::redo(None),
        MenuItem::Separator => PredefinedMenuItem::separator(),
        MenuItem::Cut => PredefinedMenuItem::cut(None),
        MenuItem::Copy => PredefinedMenuItem::copy(None),
        MenuItem::Paste => PredefinedMenuItem::paste(None),
        MenuItem::SelectAll => PredefinedMenuItem::select_all(None),
    }
}
