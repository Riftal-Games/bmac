//! Base URLs of every remote service bmac talks to.
//!
//! Logic takes an [`Endpoints`] value instead of reading URLs itself, so tests can point it at a local mock
//! server. Overrides from the environment are honoured only in debug builds: a release build always talks to
//! the real services, whatever its environment says.

/// Debug builds only: replaces the versiondb base URL, for example with a local mock server's URL.
pub const VERSIONDB_URL_ENV: &str = "BMAC_VERSIONDB_URL";

/// Debug builds only: replaces the Google auth, check-in and Play API base URL.
pub const GOOGLE_URL_ENV: &str = "BMAC_GOOGLE_BASE_URL";

/// Debug builds only: replaces the Google sign-in page the sign-in window opens.
pub const GOOGLE_SIGNIN_URL_ENV: &str = "BMAC_GOOGLE_SIGNIN_URL";

/// Release builds never read overrides, so a release build cannot be pointed at another server.
const ALLOW_OVERRIDES: bool = cfg!(debug_assertions);

/// The base URL the upstream macOS build uses for the version list.
const VERSIONDB_BASE: &str =
    "https://raw.githubusercontent.com/minecraft-linux/mcpelauncher-versiondb/HEAD";

/// The Google base URL upstream's auth, check-in and Play API requests go to.
const GOOGLE_BASE: &str = "https://android.clients.google.com";

/// Google's embedded Android sign-in page, as upstream opens it (`[sign]` `src/googleloginwindow.cpp:24`).
const GOOGLE_SIGNIN: &str = concat!(
    "https://accounts.google.com/embedded/setup/v2/android?source=com.android.settings",
    "&xoauth_display_name=Android%20Phone&canFrp=1&canSk=1&lang=en&langCountry=en_us&hl=en-US&cc=us",
);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoints {
    /// Base URL of the versiondb repository, without a trailing file name.
    pub versiondb: String,
}

impl Endpoints {
    /// The real services. Release builds always use these.
    pub fn production() -> Self {
        Self {
            versiondb: VERSIONDB_BASE.to_owned(),
        }
    }

    /// The real services, with `BMAC_*` overrides from the environment applied in debug builds.
    pub fn from_env() -> Self {
        Self::from_lookup(|key| std::env::var(key).ok(), ALLOW_OVERRIDES)
    }

    /// Takes `allow_overrides` as a value so that debug-build tests, the ones the gate runs, can check
    /// the ignored case as well as the applied one.
    fn from_lookup(lookup: impl Fn(&str) -> Option<String>, allow_overrides: bool) -> Self {
        let mut endpoints = Self::production();
        if !allow_overrides {
            return endpoints;
        }
        if let Some(url) = override_from(&lookup, VERSIONDB_URL_ENV) {
            endpoints.versiondb = url;
        }
        endpoints
    }
}

fn override_from(lookup: &impl Fn(&str) -> Option<String>, key: &str) -> Option<String> {
    lookup(key).filter(|url| !url.is_empty())
}

/// The Google base URL. A separate type from [`Endpoints`] because only the Google client needs it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Google {
    /// Without a trailing slash, for example `https://android.clients.google.com`.
    pub base: String,
}

impl Google {
    pub fn production() -> Self {
        Self {
            base: GOOGLE_BASE.to_owned(),
        }
    }

    /// Production, or in debug builds the URL `BMAC_GOOGLE_BASE_URL` names.
    pub fn from_env() -> Self {
        Self::from_lookup(|key| std::env::var(key).ok(), ALLOW_OVERRIDES)
    }

    fn from_lookup(lookup: impl Fn(&str) -> Option<String>, allow_overrides: bool) -> Self {
        match override_from(&lookup, GOOGLE_URL_ENV) {
            Some(base) if allow_overrides => Self { base },
            _ => Self::production(),
        }
    }

    /// Whether plain http may be used: only for an override, and only in debug builds (ADR-006 decision 6).
    pub fn allows_http(&self) -> bool {
        ALLOW_OVERRIDES && self.base != GOOGLE_BASE
    }
}

/// The sign-in override is on the app's own dev server origin. Tauri treats a page there as local and lets it
/// call bmac's commands (ADR-007 decision 4), so the sign-in window refuses it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AppOrigin;

/// The page the Google sign-in window opens (ADR-007). A separate type because only that window needs it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignInPage {
    pub url: String,
}

impl SignInPage {
    pub fn production() -> Self {
        Self {
            url: GOOGLE_SIGNIN.to_owned(),
        }
    }

    /// Production, or in debug builds the URL `BMAC_GOOGLE_SIGNIN_URL` names, unless that URL shares
    /// `app_url`'s origin (the app's `devUrl`).
    pub fn from_env(app_url: Option<&str>) -> Result<Self, AppOrigin> {
        Self::from_lookup(|key| std::env::var(key).ok(), ALLOW_OVERRIDES, app_url)
    }

    fn from_lookup(
        lookup: impl Fn(&str) -> Option<String>,
        allow_overrides: bool,
        app_url: Option<&str>,
    ) -> Result<Self, AppOrigin> {
        match override_from(&lookup, GOOGLE_SIGNIN_URL_ENV) {
            Some(url) if allow_overrides => {
                if app_url.is_some_and(|app_url| origin(app_url) == origin(&url)) {
                    return Err(AppOrigin);
                }
                Ok(Self { url })
            }
            _ => Ok(Self::production()),
        }
    }

    /// Whether the page's own origin may be loaded over plain http: only for an override, and only in debug
    /// builds.
    pub fn allows_http(&self) -> bool {
        ALLOW_OVERRIDES && self.url != GOOGLE_SIGNIN
    }
}

/// Lower-case scheme and authority (host and port, without user info or a default port) of an absolute
/// `scheme://authority/...` URL.
pub(crate) fn origin(url: &str) -> Option<(String, String)> {
    let (scheme, rest) = url.split_once("://")?;
    let valid_scheme = scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        && scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c));
    if !valid_scheme {
        return None;
    }
    let scheme = scheme.to_ascii_lowercase();
    let authority = rest.split(['/', '?', '#']).next()?;
    let authority = authority
        .rsplit_once('@')
        .map_or(authority, |(_, host)| host)
        .to_ascii_lowercase();
    let default_port = match scheme.as_str() {
        "http" => Some(":80"),
        "https" => Some(":443"),
        _ => None,
    };
    let authority = match default_port.and_then(|port| authority.strip_suffix(port)) {
        Some(host) => host.to_owned(),
        None => authority,
    };
    (!authority.is_empty()).then_some((scheme, authority))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lookup_with(url: &'static str) -> impl Fn(&str) -> Option<String> {
        move |key| (key == VERSIONDB_URL_ENV).then(|| url.to_owned())
    }

    #[test]
    fn production_versiondb_is_upstream_head() {
        assert_eq!(
            Endpoints::production().versiondb,
            "https://raw.githubusercontent.com/minecraft-linux/mcpelauncher-versiondb/HEAD"
        );
    }

    #[test]
    fn no_override_gives_production() {
        for allow_overrides in [true, false] {
            assert_eq!(
                Endpoints::from_lookup(|_| None, allow_overrides),
                Endpoints::production()
            );
        }
    }

    #[test]
    fn empty_override_gives_production() {
        assert_eq!(
            Endpoints::from_lookup(lookup_with(""), true),
            Endpoints::production()
        );
    }

    #[test]
    fn versiondb_override_applies_when_allowed() {
        let endpoints = Endpoints::from_lookup(lookup_with("http://127.0.0.1:1234"), true);
        assert_eq!(endpoints.versiondb, "http://127.0.0.1:1234");
    }

    #[test]
    fn versiondb_override_ignored_when_not_allowed() {
        let endpoints = Endpoints::from_lookup(lookup_with("http://127.0.0.1:1234"), false);
        assert_eq!(endpoints, Endpoints::production());
    }

    #[test]
    fn google_override_applies_only_when_allowed() {
        let lookup = |key: &str| (key == GOOGLE_URL_ENV).then(|| "http://127.0.0.1:1".to_owned());
        let overridden = Google::from_lookup(lookup, true);
        assert_eq!(overridden.base, "http://127.0.0.1:1");
        assert_eq!(overridden.allows_http(), cfg!(debug_assertions));
        let production = Google::from_lookup(lookup, false);
        assert_eq!(production.base, "https://android.clients.google.com");
        assert!(!production.allows_http());
    }

    #[test]
    fn sign_in_page_is_upstreams_embedded_android_page() {
        let page = SignInPage::production();
        assert!(page.url.starts_with(
            "https://accounts.google.com/embedded/setup/v2/android?source=com.android.settings&"
        ));
        assert!(!page.allows_http());
    }

    const DEV_URL: &str = "http://localhost:1420/";

    fn sign_in_lookup(url: &'static str) -> impl Fn(&str) -> Option<String> {
        move |key| (key == GOOGLE_SIGNIN_URL_ENV).then(|| url.to_owned())
    }

    #[test]
    fn sign_in_override_applies_only_when_allowed() {
        let lookup = sign_in_lookup("http://localhost:8123/");
        let overridden = SignInPage::from_lookup(&lookup, true, Some(DEV_URL)).unwrap();
        assert_eq!(overridden.url, "http://localhost:8123/");
        assert_eq!(overridden.allows_http(), cfg!(debug_assertions));
        assert_eq!(
            SignInPage::from_lookup(&lookup, false, Some(DEV_URL)),
            Ok(SignInPage::production())
        );
        assert_eq!(
            SignInPage::from_lookup(sign_in_lookup(""), true, Some(DEV_URL)),
            Ok(SignInPage::production())
        );
    }

    #[test]
    fn sign_in_override_on_the_app_dev_origin_is_refused() {
        for url in [
            "http://localhost:1420",
            "http://localhost:1420/fake-signin",
            "HTTP://LocalHost:1420/?x=1",
            "http://user@localhost:1420/",
        ] {
            assert_eq!(
                SignInPage::from_lookup(sign_in_lookup(url), true, Some(DEV_URL)),
                Err(AppOrigin),
                "{url}"
            );
        }
        let default_port = SignInPage::from_lookup(
            sign_in_lookup("http://localhost/"),
            true,
            Some("http://localhost:80"),
        );
        assert_eq!(default_port, Err(AppOrigin));
    }

    #[test]
    fn sign_in_override_on_another_port_or_scheme_is_allowed() {
        for url in [
            "http://localhost:1421/",
            "http://localhost:8123/fake-signin",
            "https://localhost:1420/",
        ] {
            let page = SignInPage::from_lookup(sign_in_lookup(url), true, Some(DEV_URL));
            assert_eq!(page.map(|page| page.url).as_deref(), Ok(url));
        }
        let no_dev_url = SignInPage::from_lookup(sign_in_lookup(DEV_URL), true, None);
        assert_eq!(no_dev_url.map(|page| page.url).as_deref(), Ok(DEV_URL));
    }

    #[test]
    fn ignored_override_on_the_app_dev_origin_is_not_an_error() {
        assert_eq!(
            SignInPage::from_lookup(sign_in_lookup(DEV_URL), false, Some(DEV_URL)),
            Ok(SignInPage::production())
        );
    }

    #[test]
    fn overrides_are_allowed_exactly_in_debug_builds() {
        assert_eq!(ALLOW_OVERRIDES, cfg!(debug_assertions));
    }

    // The gate runs debug tests only; `cargo test --release` also exercises the real release wiring.
    #[cfg(not(debug_assertions))]
    #[test]
    fn release_build_ignores_versiondb_override() {
        let endpoints =
            Endpoints::from_lookup(lookup_with("http://127.0.0.1:1234"), ALLOW_OVERRIDES);
        assert_eq!(endpoints, Endpoints::production());
    }

    #[cfg(not(debug_assertions))]
    #[test]
    fn release_build_ignores_sign_in_override() {
        let page = SignInPage::from_lookup(
            sign_in_lookup("http://localhost:8123/"),
            ALLOW_OVERRIDES,
            None,
        );
        assert_eq!(page, Ok(SignInPage::production()));
        assert!(!SignInPage::production().allows_http());
    }

    /// `std::env::set_var` is unsafe in edition 2024 and the workspace forbids unsafe code, so this test runs
    /// itself again as a child process with the variable set, and the child checks `SignInPage::from_env`.
    #[cfg(not(debug_assertions))]
    #[test]
    fn release_build_from_env_ignores_sign_in_override() {
        const CHILD: &str = "BMAC_ENDPOINTS_TEST_CHILD";
        const OVERRIDE: &str = "http://localhost:8123/";
        if std::env::var_os(CHILD).is_some() {
            assert_eq!(
                std::env::var(GOOGLE_SIGNIN_URL_ENV).as_deref(),
                Ok(OVERRIDE)
            );
            let page = SignInPage::from_env(Some(DEV_URL));
            assert_eq!(page, Ok(SignInPage::production()));
            assert!(!SignInPage::production().allows_http());
            return;
        }
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "endpoints::tests::release_build_from_env_ignores_sign_in_override",
                "--nocapture",
            ])
            .env(CHILD, "1")
            .env(GOOGLE_SIGNIN_URL_ENV, OVERRIDE)
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(output.status.success(), "{stdout}");
        assert!(
            stdout.contains("1 passed"),
            "the child ran no test: {stdout}"
        );
    }
}
