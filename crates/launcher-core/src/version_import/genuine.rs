//! Whose signature an APK has to carry to be imported: Minecraft's own (ADR-002, question 2).

use crate::apk::signature::Fingerprint;

/// Every certificate Minecraft's own APKs are signed with. An APK that none of them signed is refused.
///
/// Mojang AB's, as `bmac apk info` and Google's `apksigner` print it for the base APK of 1.26.71.1 from Google Play.
/// One more belongs here only if it was read from such a file too, and from nowhere else.
pub(super) const MINECRAFT_CERTIFICATES: &[Fingerprint] =
    &[
        Fingerprint::from_hex("31be40096f931cd7f11d5e262d2b2c437c44385fb4ecbc1013d95a7435816f9c")
            .unwrap(),
    ];

/// Debug builds only: the fingerprint of one more certificate to take for Minecraft's, so that a test can import made-up
/// APKs. A release build does not read it.
pub const TRUSTED_SIGNER_ENV: &str = "BMAC_TRUSTED_APK_SIGNER";

/// Whether an APK signed with `certificate` is Minecraft's own.
pub(super) fn is_minecrafts(certificate: &Fingerprint) -> bool {
    #[cfg(debug_assertions)]
    if stand_in::is_trusted(certificate) {
        return true;
    }
    MINECRAFT_CERTIFICATES.contains(certificate)
}

/// The signers of tests. A release build has none of this.
#[cfg(debug_assertions)]
mod stand_in {
    use super::{Fingerprint, TRUSTED_SIGNER_ENV};

    /// A variable that is set to anything but a fingerprint adds no signer.
    pub(super) fn is_trusted(certificate: &Fingerprint) -> bool {
        let named = std::env::var(TRUSTED_SIGNER_ENV).ok();
        let named = named.and_then(|text| Fingerprint::from_hex(&text));
        named == Some(*certificate) || is_fixtures(certificate)
    }

    #[cfg(any(test, feature = "fixtures"))]
    fn is_fixtures(certificate: &Fingerprint) -> bool {
        crate::apk::fixture::trusted_signers_certificate() == Some(*certificate)
    }

    #[cfg(not(any(test, feature = "fixtures")))]
    fn is_fixtures(_: &Fingerprint) -> bool {
        false
    }
}
