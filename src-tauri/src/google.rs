//! Google account commands. This file creates the sign-in window and moves work off the main thread; every rule
//! the window follows is launcher-core's `google::signin` (ADR-007). Nothing here logs.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use launcher_core::endpoints::Google;
use launcher_core::google;
use launcher_core::google::auth::{AuthError, Client};
use launcher_core::google::signin::{
    self, AccountState, Cookie, ErrorKind, Outcome, Poll, SignInPage,
};
use launcher_core::http::Http;
use launcher_core::keychain::{self, Backend, TokenStore};
use tauri::webview::{NewWindowResponse, PageLoadEvent};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};

#[cfg(test)]
mod tests;

type Cookies = tauri::Result<Vec<tauri::webview::Cookie<'static>>>;

#[tauri::command]
pub async fn google_status() -> Result<AccountState, ErrorKind> {
    with_store(Backend::from_env(), signin::state).await
}

#[tauri::command]
pub async fn google_sign_out() -> Result<AccountState, ErrorKind> {
    with_store(Backend::from_env(), |store| {
        keychain::sign_out(store).map(|_| AccountState::SignedOut)
    })
    .await
}

/// Opens the sign-in window, waits for the `oauth_token` cookie, closes the window and exchanges the token.
#[tauri::command]
pub async fn google_sign_in(app: AppHandle) -> Result<AccountState, ErrorKind> {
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
    finish(outcome, Google::from_env(), Backend::from_env()).await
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

/// Takes the endpoints and store as values so tests can use a mock server and the memory store. The store is
/// opened only for a token.
async fn finish(
    outcome: Outcome,
    google: Google,
    backend: Result<Backend, keychain::Error>,
) -> Result<AccountState, ErrorKind> {
    tauri::async_runtime::spawn_blocking(move || {
        signin::complete(outcome, |token| {
            let store = backend.map_err(AuthError::Store)?.open();
            google::sign_in(&Client::new(&Http::new(), &google), &*store, token)
        })
    })
    .await
    .map_err(|_| ErrorKind::Store)?
}

/// Keychain calls can block on a system prompt, so they run on the blocking pool.
async fn with_store<T: Send + 'static>(
    backend: Result<Backend, keychain::Error>,
    run: impl FnOnce(&dyn TokenStore) -> Result<T, keychain::Error> + Send + 'static,
) -> Result<T, ErrorKind> {
    let backend = backend.map_err(|_| ErrorKind::Store)?;
    tauri::async_runtime::spawn_blocking(move || run(&*backend.open()))
        .await
        .map_err(|_| ErrorKind::Store)?
        .map_err(|_| ErrorKind::Store)
}
