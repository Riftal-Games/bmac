//! Base URLs of every remote service bmac talks to.
//!
//! Logic takes an [`Endpoints`] value instead of reading URLs itself, so tests can point it at a local mock
//! server. Overrides from the environment are honoured only in debug builds: a release build always talks to
//! the real services, whatever its environment says.

/// Debug builds only: replaces the versiondb base URL, for example with a local mock server's URL.
pub const VERSIONDB_URL_ENV: &str = "BMAC_VERSIONDB_URL";

/// Debug builds only: replaces the Google auth, check-in and Play API base URL.
pub const GOOGLE_URL_ENV: &str = "BMAC_GOOGLE_BASE_URL";

/// Release builds never read overrides, so a release build cannot be pointed at another server.
const ALLOW_OVERRIDES: bool = cfg!(debug_assertions);

/// The base URL the upstream macOS build uses for the version list.
const VERSIONDB_BASE: &str =
    "https://raw.githubusercontent.com/minecraft-linux/mcpelauncher-versiondb/HEAD";

/// The Google base URL upstream's auth, check-in and Play API requests go to.
const GOOGLE_BASE: &str = "https://android.clients.google.com";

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
}
