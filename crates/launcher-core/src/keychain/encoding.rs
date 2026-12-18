//! The data of bmac's one Keychain item: a format tag line, then one `name=value` line per stored key, each line
//! ending in `\n`. Values may hold `=` (a line splits at its first one, and no key name holds one) but never a line
//! break, `\n` or `\r`; a value with one is refused when it is set, and an item with one is corrupt. Parsing is
//! strict: anything else is [`Error::Corrupt`].

use std::collections::BTreeMap;

use super::{Corrupt, Error, Key, Secret};

pub(super) type Values = BTreeMap<Key, Secret>;

/// The first line of the item. A later format gets a new number, and this build reads it as corrupt.
pub(super) const FORMAT_TAG: &str = "bmac-google-items 1";

/// Whether `value` can be stored for `key`.
pub(super) fn check(key: Key, value: &Secret) -> Result<(), Error> {
    if value.expose().contains(['\n', '\r']) {
        Err(Error::LineBreak(key))
    } else {
        Ok(())
    }
}

pub(super) fn encode(values: &Values) -> Result<Vec<u8>, Error> {
    let mut text = format!("{FORMAT_TAG}\n");
    for (&key, value) in values {
        check(key, value)?;
        text.push_str(key.name());
        text.push('=');
        text.push_str(value.expose());
        text.push('\n');
    }
    Ok(text.into_bytes())
}

pub(super) fn decode(data: &[u8]) -> Result<Values, Error> {
    let text = std::str::from_utf8(data).map_err(|_| Error::Corrupt(Corrupt::NotUtf8))?;
    let body = text
        .strip_prefix(FORMAT_TAG)
        .and_then(|rest| rest.strip_prefix('\n'))
        .ok_or(Error::Corrupt(Corrupt::NoFormatTag))?;
    if !body.is_empty() && !body.ends_with('\n') {
        return Err(Error::Corrupt(Corrupt::NoFinalNewline));
    }
    let mut values = Values::new();
    // The tag is line 1.
    for (line, text) in (2..).zip(body.split_terminator('\n')) {
        if text.contains('\r') {
            return Err(Error::Corrupt(Corrupt::CarriageReturn { line }));
        }
        let (name, value) = text
            .split_once('=')
            .ok_or(Error::Corrupt(Corrupt::NoEquals { line }))?;
        let key = Key::ALL
            .into_iter()
            .find(|key| key.name() == name)
            .ok_or(Error::Corrupt(Corrupt::UnknownKey { line }))?;
        if values.insert(key, Secret::new(value)).is_some() {
            return Err(Error::Corrupt(Corrupt::Repeated(key)));
        }
    }
    Ok(values)
}
