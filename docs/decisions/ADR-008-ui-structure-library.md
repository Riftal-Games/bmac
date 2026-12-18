# ADR-008: The launcher's UI is a profile library (concept A)

Status: accepted
Date: 2026-12-18
Decided by: Nasir

## Context

The M3a screens put everything on one scrolling page: a Google account card, a long list of game versions with a
Download button each, and a per-file download list. At T-023 Nasir found it cluttered and asked for a redesign that
is clean and minimal, shows only what a player acts on, and leaves room for world backups, add-ons and resource
packs. Three concepts were drawn (A: profiles in a sidebar, B: one Play page with drawers, C: top tabs with a
profile switcher). Nasir chose A.

## Decision

- A profile is a name plus a game version, with its own worlds, add-ons and resource packs. The sidebar lists the
  profiles, with New profile; Settings and the account avatar sit in its bottom corner.
- Selecting a profile fills the window with it: a header with its name, a version picker and the main action, then
  tabs (Worlds, Add-ons, Resource packs) that share one list pattern. A new kind of content is one more tab.
- The version picker groups Installed and Available. A version on this Mac shows Play; only a version not on this
  Mac shows Download. Available lists only releases that run on this Mac: no betas, nothing marked won't run
  (Nasir, 2026-12-18). A profile whose version is not downloaded says so.
- While a version downloads, the header's main action becomes one overall bar with the current file; per-file
  detail sits behind a collapsed Details.
- The Google account is an avatar menu (e-mail, Sign out), never a card. Signed out, the main action reads
  "Sign in to play" with one line: "Use the Google account that owns the game." Launching an installed version
  needs a signed-in Google account that owns the game (Nasir, 2026-12-18; how ownership is checked is open, see
  ADR-002).
- Copy: only what the player acts on. No file paths, folders or "Copy path", no reassurance text, no status rows
  for things that are fine.

Mockups: `docs/design/concept-a/`.

## Consequences

- Needs a backend list of installed versions and a profile store; M2's profiles move into this work.
- Worlds, add-ons and resource packs per profile need a data folder per profile in the core; check what
  mcpelauncher-client supports before building those tabs.
- Play needs the launch from M1/S-8. Until then the action is drawn but off.
- T-029 and T-030 are replaced by tasks planned from this ADR.
