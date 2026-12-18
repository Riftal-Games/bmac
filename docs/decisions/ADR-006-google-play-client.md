# ADR-006: Crates and protocol rules for bmac's Rust Google Play client

Status: proposed
Date: 2026-12-17
Spike: S-6

Source keys (`[gpa]`, `[ui]`, `[mg]`, `[ggo]`, `[agp]`, `[as]`, ...) and the full request-by-request protocol are in
[docs/upstream/google-play.md](../upstream/google-play.md). No request was made to any Google endpoint, no account was
used and no APK was fetched. Licence facts here are subject to ADR-005; this ADR draws no licence conclusion.

## Context

Nasir decided on 2026-12-17 to build the Google Play download into bmac (milestone M3a, ADR-002 option C), with
Google's terms shown to the user and never accepted silently. bmac writes its own Rust client: Google-Play-API
(`[gpa]`, Apache-2.0) and the Qt launcher (`[ui]`, GPL-3.0) are read for behaviour, nothing is copied. T-006 to T-016
need, before any code: the crates, the exact requests, the device profile, what Play returns for integrity checks,
what must be stored and where, and the TLS and proxy policy for requests that carry Google tokens (raised in T-002's
review).

## Options

### 1. Protobuf

All Play and check-in messages are proto2 ([gpa] `proto/*.proto`, `syntax = "proto2"`). bmac reads or writes about
ten of them and only a few fields of each.

| Option | Crate (version, licence) | Build needs | Notes |
|---|---|---|---|
| A. Hand-written `#[derive(prost::Message)]` structs | `prost` 0.14.6, Apache-2.0 | nothing extra (no `build.rs`, no `protoc`) | proto2 `optional` maps to `Option<T>`; only the fields bmac uses are declared, the rest are skipped on decode |
| B. Generated from `[gpa]`'s `.proto` files with `prost-build` | `prost-build`, Apache-2.0 | `protoc` at build time, or `protox` to compile in Rust | needs the `.proto` files in the repo, which copies Apache-2.0 files wholesale |
| C. `protobuf` (Google's Rust protobuf) | 4.36.2, BSD-3-Clause | `protoc` and a C kernel | heavy for ten messages |
| D. `quick-protobuf` | 0.8.1, MIT | own codegen | last release 0.8.1; low activity |

Checked in a throwaway crate outside the repo (prost 0.14.6, `default-features = false, features = ["derive", "std"]`):
a `DeviceConfigurationProto` subset with `nativePlatform = ["arm64-v8a"]` and `glEsVersion = 0x30002` round-trips; an
`AndroidCheckinResponse` with an unknown field 2 that contains a proto2 group decodes, `fixed64` `androidId` reads back
as the hex string `1122334455667788`, and a truncated body is an error, not a panic.

### 2. Binary AndroidManifest (AXML) reading

T-006 needs `package`, `versionCode`, `versionName` and `split` from the first element, UTF-8 and UTF-16 string pools,
and an error (no panic) on a truncated file. Upstream reads `versionCode` from the typed value and the other three from
the raw string value, matching attribute names regardless of namespace ([apk] `src/apkinfo.cpp:10-21`).

Measured in the throwaway crate with a synthetic manifest (string pool, resource map, namespace, `<manifest>` with the
four attributes, end chunks), parsed whole and then at every truncated length:

| | `axmldecoder` 0.5.0 | `apk-info-axml` 1.1.1 | bmac-owned reader |
|---|---|---|---|
| Licence | MIT OR Apache-2.0 | Apache-2.0 | bmac's |
| Last release | 2023-05 | 2026-11 | n/a |
| Crates pulled in (normal deps, incl. itself) | 36 (`deku`, `bitvec`, two `syn` majors, `toml_edit`...) | 13 (`winnow`, `thiserror`, `log`...) | 0 |
| Full UTF-16 / UTF-8 file | all four values right | all four values right | n/a until T-006 |
| Truncations, UTF-16 file (584 lengths) | 344 panics, 240 errors | 0 panics, 536 errors, 48 accepted | T-006 test |
| Truncations, UTF-8 file (444 lengths) | 204 panics, 240 errors | 0 panics, 396 errors, 48 accepted | T-006 test |
| `unsafe` in the crate | 0 | 1 (ASCII fast path, `structs/res_string_pool.rs:317`) | none (`unsafe_code = "forbid"`) |
| Can write fixtures | no | no | T-006 needs a writer for `apk::fixture` anyway |

The 48 accepted truncations in `apk-info-axml` are the files cut inside the closing chunks: it is lenient by design
("malware-robust"), so a manifest cut after `<manifest>` parses.

### 3. Zip reading

| Option | Version, licence | Notes |
|---|---|---|
| `zip` | 9.9.0, MIT | Default features pull in AES, bzip2, lzma, zstd, ppmd, xz. `deflate` adds the zopfli compressor and zlib-rs. `default-features = false, features = ["deflate-flate2"]` reads stored and deflated entries with `flate2`'s default backend, which ureq already brings in. Checked: a zip with one stored and two deflated entries reads; `size()` and `enclosed_name()` are available before reading; `file_names()` yields `Result<Cow<str>>` in 9.x |
| `rc-zip-sync` | 4.4.2, Apache-2.0 OR MIT | sans-IO design; smaller user base |

### 4. macOS Keychain

| Option | Version, licence | Notes |
|---|---|---|
| `security-framework` | 3.7.0, MIT OR Apache-2.0 | `passwords::set_generic_password(service, account, &[u8])`, `get_generic_password`, `delete_generic_password` (`src/passwords.rs:26,40,63`; compiled in the throwaway crate). Uses the login keychain unless `PasswordOptions::use_protected_keychain` is set (`src/passwords_options.rs:192-198`; on macOS only with the crate's `OSX_10_15` feature), which needs a keychain-access-group entitlement that an unsigned CLI does not have. `core-foundation` is already in bmac's lock file through Tauri |
| `keyring` | 4.2.0, MIT OR Apache-2.0 | cross-platform wrapper over the same API on macOS; bmac is Mac-only |

### 5. Hashing, gzip, base64

| Need | Option | Version, licence | Notes |
|---|---|---|---|
| SHA-1 and SHA-256 of APKs | RustCrypto `sha1` + `sha2` | 0.11.0 / 0.11.3, MIT OR Apache-2.0 | pure Rust; `sha2` 0.11.3 already in the lock file (Tauri) |
| | `aws-lc-rs::digest` | 1.20.0 (in tree through ureq's rustls provider) | ties bmac's hashing to ureq's TLS backend choice |
| gzip request body for check-in | `flate2` | 1.1.11, MIT OR Apache-2.0 | already in launcher-core's tree through ureq's `gzip` feature |
| base64 for `signature` | `base64` | 0.23.1, MIT OR Apache-2.0 | already in launcher-core's tree through ureq |

### 6. CA roots and proxy for Google requests

| | A. Keep `webpki-roots` (T-002 default) | B. ureq `platform-verifier` (macOS trust store) |
|---|---|---|
| Who can read a token in transit | only a holder of a key under a Mozilla-listed root | also any root added to the macOS store (MDM, antivirus, a corporate TLS-inspecting proxy) |
| Behind a TLS-inspecting proxy | Google requests fail with `HttpError::Tls` | works, and the proxy sees tokens |
| Root updates | only when bmac is rebuilt with a newer `webpki-roots` | follow macOS |
| Google's roots present | GTS Root R1, R3, R4 (`webpki-roots-1.0.12/src/lib.rs:856,882,3535`) | yes |
| New crates | none | `rustls-platform-verifier` 0.7.1 (MIT OR Apache-2.0) and its deps |
| Licence | CDLA-Permissive-2.0 | MIT OR Apache-2.0 |

Proxy: ureq reads `ALL_PROXY`/`HTTPS_PROXY`/`HTTP_PROXY`/`NO_PROXY` from the environment by default and tunnels HTTPS
through `CONNECT` (`ureq-3.6.0/src/proxy.rs:232-249`, `src/config.rs:1073`). With option A the proxy sees host names,
not content. ureq does not read the macOS system proxy settings, so an app started from Finder uses no proxy.

### 7. Device profile

| | A. What the shipped macOS UI sends | B. What the `[gpa]` CLI sends |
|---|---|---|
| Profile values | `[gpa]` defaults, `nativePlatform = ["arm64-v8a"]` ([ui] `googleloginhelper.cpp:137-161`) | `[gpa]` defaults or a user `device.conf` ([gpa] `src/common.cpp:184-187`) |
| Generated ids | none: no MAC, MEID or serial, `loggingId = 0` ([ui] never calls `generate_fields()`) | random MAC and logging id, stored ([gpa] `src/common.cpp:190-195`, `lib/playapi/device_info.cpp:262-312`) |
| Track record | what every macOS user of the upstream launcher sends | used by fewer people |

A profile that is bmac's own invention would be a third option with no track record at all.

### 8. Integrity of downloaded APKs

`signature` ([gpa] `proto/play_download.proto:67,74`) is a base64 SHA-1 of the file according to every source that
gives it a meaning, and Play may also send SHA-256 in base field 19 and split field 9. The sources (google-play.md,
"What `signature` is"):

- [mg] (Apache-2.0) names split field 4 `sha1` and field 9 `sha256`.
- [ggo] (MIT) and [agp] (GPL-3.0) name base field 2 `sha1`, 19 `sha256`; split 4 `sha1`, 9 `sha256`.
- [agp] decodes them as base64 of the raw digest, accepting either alphabet with or without padding.
- [as] (GPL-3.0) verifies every downloaded file: SHA-256 when present, else SHA-1.
- `[gpa]`, [dl], [egp] only call the field `signature`. No source says it is a certificate signature.

The sources do not disagree on meaning. They leave open which base64 alphabet Play uses and whether Play sends the
SHA-256 fields for this package.

## Decision

1. **Protobuf: `prost` 0.14.6 (Apache-2.0), `default-features = false, features = ["derive", "std"]`, with
   hand-written `#[derive(prost::Message)]` structs** under `google/proto/`. No `build.rs`, no `protoc`, no `.proto`
   file in the repo. Each struct declares only the fields bmac reads or writes, with the field number and a comment
   naming the source file and line. Field numbers come from `[gpa]` (Apache-2.0), except base `sha256` [19] from
   [ggo] (MIT) and split `sha256` [9] from [mg] (Apache-2.0) and [ggo]; subject to ADR-005.

2. **AXML: a bmac-owned reader, no crate.** It parses only the chunk headers, the string pool (UTF-8 and UTF-16), and
   the first start element's attributes; it checks every length against the remaining input and returns an error,
   never panics; it rejects a manifest over T-006's size limit before reading. The writer for `apk::fixture` lives
   next to it. `axmldecoder` is ruled out (panics on 46% to 59% of truncated inputs in the measurement above).
   `apk-info-axml` 1.1.1 is acceptable as a **dev-dependency only**, to check in T-006 that bmac's fixture writer
   produces files a third-party parser reads the same way, so the reader and writer cannot agree on a wrong format.

3. **Zip: `zip` 9.9.0 (MIT), `default-features = false, features = ["deflate-flate2"]`.**

4. **Keychain: `security-framework` 3.7.0 (MIT OR Apache-2.0)**, `passwords::{set,get,delete}_generic_password` on the
   login keychain. No `keyring` crate, no data-protection keychain (needs a signed app with an entitlement).

5. **SHA: `sha1` 0.11.0 and `sha2` 0.11.3 (MIT OR Apache-2.0).** gzip: `flate2` 1.1.11; base64: `base64` 0.23.1;
   both already in launcher-core's tree, to be declared as direct dependencies at the versions ureq resolves.

6. **TLS and proxy: keep `webpki-roots` (option 6A) for every request, Google included, and keep ureq's environment
   proxies.** Confirmed by Nasir 2026-12-17 (bundled `webpki-roots` for Google requests). A Google token never travels over a connection that a root added to the macOS store could intercept. The
   cost (no access behind a TLS-inspecting proxy, roots updated only by rebuilding) is accepted; the error shown for
   `HttpError::Tls` on a Google request should name that cause. In addition, for the Google client:
   - auth, check-in and Play API agents follow no redirects (`max_redirects(0)`), as upstream ([gpa]
     `include/playapi/util/http.h:72`); a 3xx is an error;
   - every Google agent is `https_only(true)` unless an endpoint override is active (debug builds only, T-002 pattern);
   - the APK download handles redirects itself: ureq would drop the `Cookie` header on any redirect
     (`ureq-proto-0.7.2/src/client/redirect.rs:76-90`). bmac follows at most 5 `Location`s, only to `https`, and
     sends the download cookie again only when the host is unchanged (libcurl's rule).

7. **Device profile: option 7A, the profile the shipped macOS UI presents.** No device ids confirmed by Nasir
   2026-12-17. Every value is `[gpa]`'s default
   (`include/playapi/device_info.h:48-114`, `lib/playapi/device_info.cpp:139-143,314-348`, Apache-2.0, subject to
   ADR-005), with one change: `nativePlatform = ["arm64-v8a"]` (an ABI name, also what `[ui]` sends on Apple silicon).
   Key values: device type tablet (3); fingerprint `diy/desktop/desktop:6.0/DSKTOP/desktop:user/release-keys`; SDK 36;
   version string `6.0.1`; model `DIY_D001`; `glEsVersion` `0x30002`; screen 1080 x 2424 at 420 dpi; 46 shared
   libraries, 150 features, 139 locales as listed; locale `en_US`, country `us`, time zone `America/New_York`. The full
   table is in google-play.md, "Device profile". **No generated ids**: no MAC, MEID or serial, `loggingId = 0`, as
   `[ui]` sends. No value comes from a GPL-3.0 file; the `[ui]` files are cited only as evidence of what upstream sends.
   User agents:
   - Play API: `Android-Finsky/45.8.21-31 [0] [PR] 747433787 (api=3,versionCode=84582130,sdk=36,device=D001,hardware=desktop,product=desktop,platformVersionRelease=6.0.1,buildId=DSKTOP,isWideScreen=0,supportedAbis=arm64-v8a)`
   - check-in: `Dalvik/2.1.0 (Linux; U; Android 6.0.1; DIY_D001 Build/DSKTOP)`
   - auth: `GoogleAuth/1.4 (desktop DSKTOP); gzip`
   - APK download: `AndroidDownloadManager/6.0.1 (Linux; U; Android 6.0.1; DIY_D001 Build/DSKTOP)`

8. **Integrity: bmac verifies a hash, and always the size.** For each file from `downloadUrl` (never the gzipped URL):
   size must equal `downloadSize`; then, if the SHA-256 field ([19] base, [9] split) is present and decodes to 32
   bytes, SHA-256 must match; else if `signature` ([2], [4]) decodes to 20 bytes, SHA-1 must match. Decoding accepts
   the URL-safe and standard alphabets, padded or not. If neither field decodes to a digest of the right length, the
   check is size only and bmac records (in its log, without the value) the field's length and why decoding failed.
   T-023 settles what Play actually sends for `com.mojang.minecraftpe`: which fields, alphabet, digest length, and
   whether the hash matched.

9. **Protocol rules that differ from upstream**, all on the side of fewer automatic actions:
   - Setup is `userSettings`, `toc`, then `uploadDeviceConfig` and one more `toc` only if asked. The terms state comes
     from the last `toc` on every branch (upstream looks only after an upload, and calls `toc` twice before deciding).
   - `acceptTos` is sent only from T-014's explicit user step, always with `toscme=false`. `tosToken` is never stored:
     the accept step fetches `toc` again and uses that token.
   - `X-DFE-Encoded-Targets: CAE=` (no experiment targets) on every Play API request; bmac does not track `targets`.
   - Play API 401: one service-token refresh and one retry, not upstream's unbounded loop.
   - `X-DFE-Content-Filters` is not sent (libcurl never sent it either; see google-play.md).
   - No `androidId`/`device` on auth requests (`[ui]` sends none).
   - APKs come from `downloadUrl` only, never `gzippedDownloadUrl`, so size, hash and `Range` resume apply to the bytes
     as fetched. The shipped macOS launcher uses the libcurl path (`GOOGLEPLAYDOWNLOADER_USEQT` is not defined in
     [ui] `CMakeLists.txt`), which downloads `gzippedDownloadUrl` when Play sends one and inflates it while writing
     ([ui] `googleapkdownloadtask.cpp:135-149,162-175`).
   - Error texts never contain a URL, header, body or token (upstream puts URL and body into exceptions).

10. **What bmac stores.** Every value below lives in one generic password in the login keychain: service
    `games.riftal.bmac.google`, account `account` (T-028). Its data is the line `bmac-google-items 1`, then one
    `key=value` line per stored value; a value never holds a line break, and an item that does not parse is an
    error, never an empty store. One item means an untrusted build is asked for access once, not once per value.
    Nothing Google-related goes into a file. `bmac google sign-out` deletes the item and any per-key items (account =
    the key below) that builds before T-028 left; those are never read, so their owner signs in again.

| Key | Value | Secret? | Why it is in the Keychain |
|---|---|---|---|
| `account_token` | `Token` from R1 (long-lived) | Yes | grants access to the Google account's services; the M4 rule puts tokens only in the Keychain |
| `email` | `Email` from R1 | No, personal data | shown by `bmac google status`; kept with the account so sign-out removes it and no personal data sits in a plain file |
| `android_id` | `androidId` from R3, hex | No, but an identifier tied to the account | sent as `X-DFE-Device-Id`; account-linked, removed with the account |
| `security_token` | `securityToken` from R3 | Yes | proves the device on later check-ins |
| `checkin_consistency_token` | `deviceDataVersionInfo` from R3 | Yes (opaque Google token) | sent as a header; treated like every server-issued token |
| `checkin_time_ms` | `timeMsec` from R3 | No | needed for a later check-in; kept with its check-in |
| `device_config_token` | from R6 | Yes (opaque Google token) | as above |
| `toc_cookie` | `cookie` from R5 | Yes (opaque Google token) | as above |
| `profile` | bmac's profile version, for example `1` | No | a changed profile forces a fresh check-in (upstream keys its check-in by ABI list, [ui] `googleplayapi.cpp:42-52`) |
| `accepted_terms` | SHA-256, lowercase hex, of the Play terms the user accepted (T-027) | No | so Google's repeated terms do not block downloads; kept with the check-in so sign-out and a fresh check-in drop it |

Not stored: service tokens (`ac2dm`, `androidmarket` `Auth`, memory only with expiry, T-010), `tosToken`, the
download cookie and URLs (per download, memory only), experiment targets, the `user_id` cookie, and generated device
ids (there are none, Decision 7).

## Consequences

For the tasks that follow (main session: the task-file changes below are not made by this spike):

- **T-006**: own reader and fixture writer per Decision 2; `zip` per Decision 3; `apk-info-axml` 1.1.1 may be a
  dev-dependency for the cross-check. Read `versionCode` from the typed value, the other three from the raw string.
- **T-007**: `zip` 9.x `enclosed_name()` for zip-slip, `size()` before reading.
- **`http.rs` (T-008, T-010, T-012 to T-015)**: every Google request goes through
  `crates/launcher-core/src/http.rs`, which today only GETs with bmac's user agent and drops error bodies. T-010 adds
  what the Google client needs: POST bodies (form and binary), per-request headers and user agent, a call that returns
  the status and a size-limited body for 4xx answers without putting either in an error (the auth endpoint reports
  `Error=...` in the body), `max_redirects(0)`, and `https_only` per Decision 6. T-012 to T-015 use those calls;
  T-008 adds what streaming needs (`Range`, 206 and 3xx statuses, manual redirects).
- **T-008**: hash per Decision 8 (`sha1`, `sha2`, `base64`); manual redirects per Decision 6; send
  `Accept-Encoding: identity` so `Range` resume is byte-exact; size is `downloadSize` of the plain URL.
- **T-009**: `security-framework` per Decision 4; item names per Decision 10. Expected but unverified: items made by an
  unsigned, rebuilt `bmac` binary may make macOS ask "allow access" after each rebuild, because the login keychain
  ties access to the creating binary's code signature. T-024 signs dev builds with Nasir's development identity, which
  gives rebuilt binaries a stable signature; the ignored test and T-023 still record what macOS does.
- **T-010**: R1 and R2 fields from google-play.md; `client_sig` `38918a45...5788`; `droidguard_results=null`; the
  `http.rs` additions listed above.
- **T-011**: the profile in Decision 7, prost structs per Decision 1. No generated ids: no MAC, MEID or serial is
  sent and `loggingId` is 0.
- **T-012**: gzip body with `flate2`, `Content-type: application/x-protobuffer`, account cookies `[email]` then the
  `ac2dm` token. A second check-in sends `id`, `securityToken`, `deviceDataVersionInfo` and `lastCheckinMsec`.
  `event_log_start` time: any value 30 s to 5 min before now (upstream randomises; a fixed 2 min is fine).
- **T-013**: the setup sequence in Decision 9; read `commands.displayErrorMessage` from error answers.
- **T-014**: `acceptTos` body `toscme=false&tost=<fresh tosToken>`; success means `payload.acceptTosResponse` present.
- **T-015**: query `doc`, `ot=1`, `vc`, `fdcf=1`, `fdcf=2`; read fields per google-play.md R8, including `sha256`
  [19]/[9] and `status`; a missing `downloadUrl` is "not offered for this account". Record the fixture's `signature`
  shape assumption in the task log as T-015 asks.
- **T-016**: download base and splits with `downloadAuthCookie[0]`, then extract (T-007).

Easy: no build-time tools; four new direct crates (`prost`, `zip`, `security-framework`, `sha1`) plus `sha2`, all
permissive; every Google-related secret in one Keychain service.

Hard: a bmac-owned AXML reader to maintain; manual redirect handling in T-008; no Google access behind
TLS-inspecting proxies.

Still to check (T-023, the only task that contacts Google): whether Google accepts this profile from rustls (upstream
uses libcurl; no source says Google checks the TLS client); `signature` and `sha256` contents; whether the APK URL
redirects and whether the redirect needs the cookie; whether Play asks for terms.

ADR-002 step 3 says the UI generates and stores a MAC, MEID and serial; at `[ui]` `62fba0d` it does not (google-play.md,
"What upstream stores"). The main session may want to correct ADR-002.

## Licence notes (subject to ADR-005, not decided here)

- Values bmac would take from `[gpa]` (Apache-2.0, no `NOTICE` file): protobuf field numbers and names for the
  messages used; the device profile values, including the 46-library, 150-feature and 139-locale lists; header names
  and constant values; user-agent formats; `client_sig`. `[gpa]`'s `proto/gsf.proto:3-5` says those messages were
  generated with [egp] (README: BSD licence, no licence file) and checked against microG.
- From [ggo] (MIT): base field 19 and split field 9 numbers. From [mg] (Apache-2.0): split field 9 and the delivery
  status values.
- Read for behaviour only, nothing taken: `[ui]`, [agp], [as] (GPL-3.0); [dl] (no licence).
- New crates: `prost` Apache-2.0; `zip` MIT; `security-framework`, `sha1`, `sha2`, `flate2`, `base64` MIT OR
  Apache-2.0; `apk-info-axml` Apache-2.0 (dev-only, not shipped). `webpki-roots` CDLA-Permissive-2.0 is already in the
  tree.

## Questions for Nasir

1. **Copying profile values.** Is it acceptable for bmac's source to contain `[gpa]`'s Apache-2.0 device profile values
   (including the long feature, library and locale lists) and protobuf field numbers, with an Apache-2.0 notice?
   This is a licence question for ADR-005.
2. **Device ids.** Answered 2026-12-17: send none (Decision 7).
3. **TLS.** Answered 2026-12-17: keep the bundled `webpki-roots` for Google requests (Decision 6).
4. **Keychain prompts in development.** Answered 2026-12-17: dev builds are signed with Nasir's development identity
   (T-024).
