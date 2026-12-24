---
id: T-164
title: Import only APK files that carry Minecraft's own signature
milestone: M3b
area: backend
status: done
depends_on: [T-149, T-150]
e2e: false
paths:
  - crates/launcher-core/Cargo.toml
  - crates/launcher-core/src/apk/**
  - crates/launcher-core/src/version_import/**
  - crates/launcher-core/examples/mock_google.rs
  - crates/launcher-core/tests/**
  - crates/launcher-cli/src/main.rs
  - crates/launcher-cli/tests/**
  - src-tauri/src/ipc.rs
  - src-tauri/src/ipc/apk_import.rs
  - src-tauri/src/version_import/tests/**
---

## Goal
An APK import refuses every file that Minecraft's own signing key did not sign, so that a changed APK's code never runs.

## Acceptance
- [ ] A verifier in `apk` checks one APK's v2 or v3 signature: the digest over the whole file, the signature over the
      signed data, and that the public key is the certificate's. Tests with APKs signed by a key made for the tests: one
      byte changed in an entry, in the central directory and in the end record; another key; a certificate swapped for
      the pinned one without its key; no signing block; a v1 signature only; a truncated or oversized block.
- [ ] `import_apks` refuses a set in which any file is not signed with the pinned certificate, before Google Play is
      asked and before anything is written. Nothing turns this off in a release build. Tests.
- [ ] What is extracted is what was verified: a file that changes after the check does not become a version. Tests.
- [ ] The refusal has its own error in launcher-core, its own line in `bmac versions import`, and its own kind for the
      app, `not_genuine`. Tests.
- [ ] `bmac apk info <file>` also prints the SHA-256 of the signing certificate, or that the file has no valid
      signature.
- [ ] With no certificate pinned, every APK import is refused. T-165 pins the genuine one and checks a genuine APK.
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- Downloads from Google Play, which come with Google's own digests, and imported version folders, which have no
  signature. The app's line for `not_genuine` and the E2E spec's APKs (T-151).

## Context
- Decided (Nasir, 2026-12-24): bmac refuses APK files without Minecraft's genuine signature (ADR-002, question 2).
- The formats: https://source.android.com/docs/security/features/apksigning/v2 and its v3 page.
- One signature that verifies with the pinned key over the whole file is enough, in whichever of the two schemes it is.
  A file that has one differs from Mojang's only inside the signing block itself, which no zip reader reads.
- `security-framework`, already a dependency, verifies RSA and ECDSA signatures (`SecKey::verify_signature`) and reads a
  certificate's public key. Prefer it to a new crate; if one is needed, stop and say which and why.
- Hash in one pass with bounded memory; a base APK is several hundred MB. Report how long the check takes.
- The pinned value is the SHA-256 of the certificate. It is public, not a secret and not a game file. It comes from an
  APK Nasir downloads; until then leave it out and say so in the report. Never take it from memory or a website.
- Debug builds need a way to trust the certificate of the tests' APKs, for the E2E specs, like `BMAC_PICK_FILES`. It
  must not exist in a release build, and a test that runs in release shows that.
- Fixtures: apk/fixture.rs builds the made-up APKs. The key for tests is generated or committed as test data, named as
  such. No real APK or part of one goes into the repo.

## Log

Build (Opus 5.6), review (Fable 5.2): FAIL (bmac apk info panicked on a certificate whose key macOS cannot read), then PASS. Nothing got past the import: 26 crafted files and about 340,000 mutated ones in two rounds. Compared with Google's apksigner by the reviewer and the main session: same certificate and same verdict on every made-up file. One pinned signature in v2 or v3 is enough; v3.1 and key rotation proofs are not read. For T-151's E2E: the mock has GET /__mock/apk-signer (for BMAC_TRUSTED_APK_SIGNER, debug builds only) and POST /__mock/sign-apk.
