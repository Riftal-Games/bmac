---
id: T-079
title: Refuse download redirects to hosts outside a caller's list
milestone: M3b
area: backend
status: done
depends_on: []
e2e: false
paths:
  - crates/launcher-core/src/download/**
  - crates/launcher-core/src/install/mod.rs
---

## Goal
A caller of `download::download` can name the hosts a file may come from, and no request goes to any other host,
whether it is the first URL or a redirect.

## Acceptance
- [ ] `Download` gains an optional list of allowed hosts. When set, the first URL and every redirect target must have
      a host in it (compared lowercase, exact match), else the download fails with a new `HostNotAllowed` before any
      request to that host. Tests with mockito: first URL outside the list, a redirect outside it (the target mock
      expects 0 requests), a redirect inside it.
- [ ] `HostNotAllowed`'s `Display` and `Debug` hold no URL or host (the existing no-leak assertion style).
- [ ] Without a list, behaviour is unchanged: install's Play downloads pass none, and
      `cargo test -p launcher-core -- download:: install::` passes untouched.
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- Which hosts the launch files use (S-16, T-080). Range reads (T-083).

## Context
- download/mod.rs already follows redirects itself and sends the caller's headers only while the origin stays the
  first URL's. The host check sits in the same loop.
- The debug-only `http_origins` rule stays as it is: an allowed host does not allow plain http.

## Log
- 2026-12-19 S-16: GitHub served both assets via release-assets.githubusercontent.com; also allow objects.githubusercontent.com (GitHub's other release-asset host). Nasir: proceed with PlayFab v1.9.5 (its tag has no licence file; show the repository's current MIT text in the notices).

## Result
Merged (2026-12-19), full gate PASS. `Download.allowed_hosts: Option<&[&str]>`: when set, every request (first URL,
each redirect, each resume) must go to a listed host (exact, case ignored, no subdomains), else
`DownloadError::HostNotAllowed` ("the download address is not on a server bmac downloads from"), sent before any
request. `None` keeps the old behaviour (install passes None). Ports are not checked: the files are hash-checked and
the mock servers use other ports. src-tauri has no arm for HostNotAllowed yet (falls to internal).
