---
id: S-6
title: Choose crates and record the Play protocol for a Rust Google Play client (ADR-006)
milestone: M3a
area: docs
status: done
depends_on: []
e2e: false
paths:
  - docs/decisions/ADR-002-getting-the-game.md
  - docs/decisions/ADR-006-*.md
  - docs/upstream/google-play.md
---

## Goal
Answer, from upstream source and crate docs, what bmac needs to write its own Rust client for the Google Play
download flow: which crates, which requests with which fields, and what Play returns for integrity checks.
Time box: one sitting. Research only: no product code, no request to any Google endpoint, no account.

## Acceptance
- [x] `docs/upstream/google-play.md` lists every request of the flow in ADR-002 steps 2 to 5 (auth, checkin,
      uploadDeviceConfig, toc, acceptTos, delivery, APK GET): method, URL path, headers, body fields, response
      fields bmac reads. Each row cites `[gpa]` or `[ui]` file:line at the ADR-002 commits.
- [x] ADR-006 picks one crate (name, version, licence) for each of: protobuf, binary AndroidManifest (AXML) reading,
      zip reading, macOS Keychain, SHA hashing. For protobuf it says whether messages are hand-written
      `prost::Message` structs or generated (and if generated, whether `protoc` is needed at build time).
      For AXML it compares at least one crate against a bmac-owned reader.
- [x] ADR-006 states what `AndroidAppDeliveryData.signature` and `SplitDeliveryData.signature` encode
      (`play_download.proto:63-90`), with the sources that say so, and whether bmac can verify a hash or only the
      size. If the sources disagree, it says the manual check (T-023) settles it.
- [x] ADR-006 names the Android device profile bmac will present (fields of `DeviceConfigurationProto`, build
      fingerprint, `native_platforms` containing `arm64-v8a`), where its values come from, and that source's licence.
      Values from a GPL-3.0 file are not used.
- [x] ADR-006 lists every Play value bmac must persist (account token, `android_id`, `security_token`,
      `device_config_token`, `toc_cookie`, generated device ids) and marks each as Keychain item or not secret,
      with a reason. Licence points are marked "subject to ADR-005".

## Out of scope
- Any Rust code, Cargo.toml change, or fixture file.
- The sign-in window (S-7). The HTTP client and mock server are already chosen in T-002 (`ureq`, `mockito`);
  only flag a problem with them if the protocol rules them out (for example gzip request bodies for checkin).

## Context
- From T-002's review: the shared HTTP client (`crates/launcher-core/src/http.rs`, ureq 3.6 defaults) uses the
  bundled webpki-roots CA list (CDLA-Permissive-2.0, frozen at build time, ignores the macOS trust store) and honours
  `HTTP(S)_PROXY`/`ALL_PROXY`. Decide in ADR-006, before any request carries a token: CA roots (webpki-roots or
  ureq's `platform-verifier`) and the proxy policy for Google requests. Licence facts subject to ADR-005.
- ADR-002 "How upstream gets the game", steps 2 to 7, and its Sources table. Upstream clones of `[gpa]`,
  `[sign]`, `[ext]`, `[apk]`, `[vdb]` were read for S-2; re-clone at the same commits if not on disk.
- Already found while planning (verify, then cite):
  - `[gpa] proto/play_download.proto:63-90`: `downloadSize`, `signature`, `downloadUrl`, `downloadAuthCookie`, `splitDeliveryData`.
  - `[gpa] proto/play_toc.proto:35-57`: `tosContent`, `tosToken`, `tosCheckboxTextMarketingEmails`, `requiresUploadDeviceConfig`, `cookie`.
  - `[gpa] src/common.cpp:235-271`: Google-Play-API's own CLI shows `tosContent` and asks `[y/N]` before `accept_tos`
    (only the Qt UI accepts silently). bmac follows the CLI model with an explicit user step.
  - `[gpa] lib/playapi/login.cpp:12-59`: auth form fields, including `droidguard_results=null` ("MissingDroidguard").
  - `[gpa] lib/playapi/checkin.cpp:135-147`: checkin body is gzip-compressed protobuf.
  - `[gpa] lib/playapi/api.cpp:38-87`: Finsky user agent and `X-DFE-*` headers.
- Licences: Google-Play-API Apache-2.0, playdl-signin-ui-qt MIT, mcpelauncher-extract MIT, mcpelauncher-apkinfo MIT,
  mcpelauncher-ui-qt GPL-3.0 (read for behaviour only), versiondb no licence (`docs/upstream/licenses.md`).
  bmac writes fresh Rust; nothing is copied. Hand-written protobuf field numbers taken from an Apache-2.0 `.proto`
  are a licence question for ADR-005: flag it, do not decide it.
- PLAN M4 rule: tokens only in the macOS Keychain. CLAUDE.md hard rule 2: no credentials in tests.

## Log


- 2026-12-17 builder (backend-builder): ADR-006 and docs/upstream/google-play.md. Every Play request mapped with
  citations; crates chosen (prost hand-written structs, a bmac-owned AXML reader, zip, security-framework, sha1/sha2);
  `signature` is a base64 SHA-1, SHA-256 in fields 19/9 when present; device profile = upstream's Apache-2.0 defaults
  with arm64-v8a; nine Keychain values. No Google request, no sign-in, no APK.
- 2026-12-17 Nasir: no device ids; bundled webpki-roots for Google requests; dev builds signed (T-024).
- 2026-12-17 reviewer: PASS (about 45 citations, none wrong). Fixes applied, plus a correction to ADR-002 step 3
  (the shipped launcher sends no device ids).
- 2026-12-17 merged as 70c6efa via task-finish (rebase, full gate PASS, squash, push).
