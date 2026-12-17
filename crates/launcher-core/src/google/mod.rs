//! bmac's own Google client (ADR-006). Every request goes through [`crate::http`], and every token stays in a
//! [`crate::keychain::Secret`].

pub mod auth;
pub mod checkin;
pub mod device;
pub mod play;
pub mod proto;
pub mod signin;

use crate::keychain::{Key, Secret, TokenStore};

/// Runs R1 and stores the account token with its e-mail, which check-in and the service-token request send.
/// Deletes any stored check-in, since its android id belongs to the account it was made for (ADR-006 decision
/// 10). Returns the e-mail.
pub fn sign_in(
    client: &auth::Client,
    store: &dyn TokenStore,
    oauth_token: &Secret,
) -> Result<String, auth::AuthError> {
    let email = auth::sign_in(client, store, oauth_token)?;
    for key in Key::CHECKIN {
        store.delete(key).map_err(auth::AuthError::Store)?;
    }
    store
        .set(Key::Email, &Secret::new(email.as_str()))
        .map_err(auth::AuthError::Store)?;
    Ok(email)
}
