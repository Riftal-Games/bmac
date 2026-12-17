//! Google account commands. This file creates the sign-in window and moves work off the main thread; every rule
//! the window follows is launcher-core's `google::signin` (ADR-007), and Play's setup and terms are
//! launcher-core's `google::play`. Nothing here logs.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use launcher_core::endpoints::Google;
use launcher_core::google;
use launcher_core::google::auth::{AuthError, Client};
use launcher_core::google::checkin;
use launcher_core::google::play::{self, Acceptance, TermsConsent, TermsState};
use launcher_core::google::signin::{self, AccountState, Cookie, Outcome, Poll, SignInPage};
use launcher_core::http::Http;
use launcher_core::keychain::{self, TokenStore};
use serde::Serialize;
use tauri::webview::{NewWindowResponse, PageLoadEvent};
use tauri::{
    AppHandle, Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent,
};

use crate::ipc::{self, ErrorKind, Store, Tokens};

#[cfg(test)]
mod tests;

type Cookies = tauri::Result<Vec<tauri::webview::Cookie<'static>>>;

/// The terms state as the UI sees it: `{"state": "not_required"}`, or `{"state": "required", "content": ...,
/// "marketing_checkbox_text": ... | null}`. Never the token that accepts them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Terms {
    NotRequired,
    Required {
        content: String,
        marketing_checkbox_text: Option<String>,
    },
}

impl From<TermsState> for Terms {
    fn from(state: TermsState) -> Self {
        match state {
            TermsState::NotRequired => Self::NotRequired,
            TermsState::Required {
                content,
                marketing_checkbox_text,
            } => Self::Required {
                content,
                marketing_checkbox_text,
            },
        }
    }
}

/// `"accepted"`, or `"nothing_to_accept"` when Google asked for no terms and nothing was sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Accepted {
    Accepted,
    NothingToAccept,
}

#[tauri::command]
pub async fn google_status(
    window: WebviewWindow,
    tokens: State<'_, Tokens>,
) -> Result<AccountState, ErrorKind> {
    ipc::main_only(window.label())?;
    with_store(tokens.store(), signin::state).await
}

#[tauri::command]
pub async fn google_sign_out(
    window: WebviewWindow,
    tokens: State<'_, Tokens>,
) -> Result<AccountState, ErrorKind> {
    ipc::main_only(window.label())?;
    with_store(tokens.store(), |store| {
        keychain::sign_out(store).map(|_| AccountState::SignedOut)
    })
    .await
}

/// Checks the device in and runs Google Play's setup. Returns whether Google asks for its terms; never accepts
/// them.
#[tauri::command]
pub async fn google_setup(
    window: WebviewWindow,
    tokens: State<'_, Tokens>,
) -> Result<Terms, ErrorKind> {
    ipc::main_only(window.label())?;
    setup(Google::from_env(), tokens.store()).await
}

/// Accepts the terms the terms screen showed: `shown` is the `content` it displayed. Fails with `terms_changed`,
/// sending nothing, when Google now asks for other terms.
#[tauri::command]
pub async fn google_accept_terms(
    window: WebviewWindow,
    tokens: State<'_, Tokens>,
    shown: String,
) -> Result<Accepted, ErrorKind> {
    ipc::main_only(window.label())?;
    // Only the terms screen's Accept button may call this command: that click is the user's explicit consent
    // (ADR-002), and this is the only place the app makes a `TermsConsent`. It is made only once the terms
    // Google asks for now are the ones shown.
    let consent = TermsConsent::from_user_action;
    accept(Google::from_env(), tokens.store(), shown, consent).await
}

/// Opens the sign-in window, waits for the `oauth_token` cookie, closes the window and exchanges the token.
#[tauri::command]
pub async fn google_sign_in(
    app: AppHandle,
    window: WebviewWindow,
    tokens: State<'_, Tokens>,
) -> Result<AccountState, ErrorKind> {
    ipc::main_only(window.label())?;
    let dev_url = app.config().build.dev_url.as_ref().map(|url| url.as_str());
    let page = SignInPage::from_env(dev_url).map_err(|_| ErrorKind::Window)?;
    let host = signin::host(&page.url).ok_or(ErrorKind::Window)?;
    let (wake, woken) = mpsc::channel();
    let closed = Arc::new(AtomicBool::new(false));
    open_window(&app, page, wake, Arc::clone(&closed))?;
    let poller = app.clone();
    // `cookies()` blocks until the main thread answers, so it is called only from the blocking pool
    // (ADR-007 decision 6).
    let opened = Instant::now();
    let outcome = tauri::async_runtime::spawn_blocking(move || {
        let cookies = || {
            if closed.load(Ordering::SeqCst) {
                return None;
            }
            let window = poller.get_webview_window(signin::WINDOW_LABEL)?;
            Some(window.cookies())
        };
        wait(&host, &woken, cookies, || opened.elapsed())
    })
    .await;
    if let Some(window) = app.get_webview_window(signin::WINDOW_LABEL) {
        let _ = window.destroy();
    }
    let outcome = outcome.map_err(|_| ErrorKind::Window)?;
    finish(outcome, Google::from_env(), tokens.store()).await
}

fn open_window(
    app: &AppHandle,
    page: SignInPage,
    wake: Sender<()>,
    closed: Arc<AtomicBool>,
) -> Result<(), ErrorKind> {
    let url = page.url.parse().map_err(|_| ErrorKind::Window)?;
    let loaded = wake.clone();
    let window = WebviewWindowBuilder::new(app, signin::WINDOW_LABEL, WebviewUrl::External(url))
        .title("Sign in to Google")
        .inner_size(480.0, 680.0)
        // A non-persistent store of its own: no cookie is shared with the main window or outlives this one.
        .incognito(true)
        .devtools(false)
        .initialization_script(signin::MM_STUB)
        .on_new_window(|_, _| NewWindowResponse::Deny)
        .on_navigation(move |url| page.allows_navigation(url.as_str()))
        .on_page_load(move |_, payload| {
            // Only brings the next poll forward; reading cookies here would block the main thread.
            if payload.event() == PageLoadEvent::Finished {
                let _ = loaded.send(());
            }
        })
        .build()
        .map_err(|_| ErrorKind::Window)?;
    window.on_window_event(move |event| {
        if let WindowEvent::Destroyed = event {
            closed.store(true, Ordering::SeqCst);
            let _ = wake.send(());
        }
    });
    Ok(())
}

/// `cookies` is `None` once the window is gone. A cookie-store error is not a cancel: a slow store returns one
/// too, so the next poll retries. `elapsed` is the time since the window opened, injected so tests need no
/// real ten-minute wait.
fn wait(
    host: &str,
    woken: &Receiver<()>,
    mut cookies: impl FnMut() -> Option<Cookies>,
    elapsed: impl FnMut() -> Duration,
) -> Outcome {
    signin::wait_for_token(
        || match cookies() {
            None => Poll::Closed,
            Some(Err(_)) => Poll::Waiting,
            Some(Ok(list)) => signin::pick_token(
                list.iter().map(|cookie| Cookie {
                    name: cookie.name(),
                    domain: cookie.domain(),
                    value: cookie.value(),
                }),
                host,
            )
            .map_or(Poll::Waiting, Poll::Token),
        },
        |pause| {
            // With every sender gone nothing wakes the wait early, so it sleeps out the pause instead of spinning.
            if let Err(RecvTimeoutError::Disconnected) = woken.recv_timeout(pause) {
                std::thread::sleep(pause);
            }
        },
        elapsed,
    )
}

/// Takes the endpoints and store as values so tests can use a mock server and the memory store. A store error
/// matters only for a token.
async fn finish(
    outcome: Outcome,
    google: Google,
    store: Result<Store, keychain::Error>,
) -> Result<AccountState, ErrorKind> {
    ipc::blocking(move || {
        signin::complete(outcome, |token| {
            let store = store.map_err(AuthError::Store)?;
            google::sign_in(&Client::new(&Http::new(), &google), &*store, token)
        })
        .map_err(ErrorKind::from)
    })
    .await
}

async fn with_store<T: Send + 'static>(
    store: Result<Store, keychain::Error>,
    run: impl FnOnce(&dyn TokenStore) -> Result<T, keychain::Error> + Send + 'static,
) -> Result<T, ErrorKind> {
    let store = store?;
    ipc::blocking(move || run(&*store).map_err(ErrorKind::from)).await
}

/// Check-in, then Play's setup, as `bmac google setup` runs them.
async fn setup(google: Google, store: Result<Store, keychain::Error>) -> Result<Terms, ErrorKind> {
    let store = store?;
    ipc::blocking(move || {
        let http = Http::new();
        checkin::check_in(&http, &google, &*store)?;
        Ok(play::setup(&http, &google, &*store)?.into())
    })
    .await
}

/// Reads the terms with a fresh setup and, when they are byte for byte the `shown` ones, calls `consent` and
/// accepts them, with marketing e-mails always declined.
async fn accept(
    google: Google,
    store: Result<Store, keychain::Error>,
    shown: String,
    consent: fn() -> TermsConsent,
) -> Result<Accepted, ErrorKind> {
    let store = store?;
    ipc::blocking(move || {
        let http = Http::new();
        let terms = play::terms(&http, &google, &*store)?;
        match terms.state() {
            TermsState::NotRequired => return Ok(Accepted::NothingToAccept),
            TermsState::Required { content, .. } if *content != shown => {
                return Err(ErrorKind::TermsChanged);
            }
            TermsState::Required { .. } => {}
        }
        match play::accept_terms(terms, consent()) {
            Ok(Acceptance::Accepted) => Ok(Accepted::Accepted),
            Ok(Acceptance::NothingToAccept) => Ok(Accepted::NothingToAccept),
            Err(error) => Err(error.0.into()),
        }
    })
    .await
}
