# M3a manual check: download a game version from Google Play through bmac

This is the first time bmac talks to the real Google. You do every step that involves your account. The agent never
types, reads or stores your credentials. Paste back the answers and command outputs listed under "What to send back",
with any personal path, e-mail or machine name removed.

`<data dir>` below is `~/Library/Application Support/bmac`.

## Before you start
- Pull main. Optional: set `BMAC_SIGN_IDENTITY` in `.env.local` (T-024) so the Keychain asks for access only once;
  without it, macOS may ask again after each rebuild. Note whether it asked and how often.
- Keep a copy of the app's terminal output for step 5:

  ```bash
  just dev 2>&1 | tee "$TMPDIR/bmac-dev.log"
  ```

## Steps
1. **Sign in.** In the app, open the developer screen "Get the game" and press **Sign in with Google**. A separate
   window opens on Google's own page. Sign in there yourself.
   - Expected: the window closes by itself and the card reads "Signed in as <your e-mail>".
   - If Google shows "This browser or app may not be secure", "Couldn't sign you in" or any similar block page:
     stop, close the window, and send back what the page said. Don't retry.
   - If Google asks for a phone or security-key confirmation, that's normal; note it.
2. **Terms.** If an "Accept Google Play's terms" dialog appears, read it and choose **Accept** or **Not now**
   yourself. bmac never accepts for you and never signs you up for marketing e-mails.
   - Note: did the dialog appear? Did the text look complete and readable, or were words missing or broken?
     Did it look like formatted text (paragraphs, links) or plain text?
   - If you choose Not now, downloads stay off; stop here and send back what you saw.
3. **Download.** Press **Download 1.21.72.01**. Wait for "Downloaded" and the folder path.
   - If it fails, note the panel's title and body, and the kind under "Show details" if there is one. Don't retry
     more than once. "MissingDroidGuard" or a "parent's approval" message means stop and send it back.
   - Note whether the download said any APK files were left behind.
4. **Files.** Run:

   ```bash
   ls "$HOME/Library/Application Support/bmac/versions/1.21.72.01/lib/arm64-v8a/libminecraftpe.so" "$HOME/Library/Application Support/bmac/versions/1.21.72.01/AndroidManifest.xml"
   ```

   ```bash
   ls "$HOME/Library/Application Support/bmac/versions/1.21.72.01/assets" | head -5
   ```
5. **No token in logs, account item present.** Quit the app, then run:

   ```bash
   grep -cE 'oauth_token=|aas_et/|ya29\.' "$TMPDIR/bmac-dev.log"
   ```

   Expected: `0`. Then:

   ```bash
   security find-generic-password -s games.riftal.bmac.google >/dev/null; echo "exit $?"
   ```

   Expected: `exit 0` (the item exists; nothing secret is printed). Then delete the log:

   ```bash
   trash "$TMPDIR/bmac-dev.log"
   ```

## What to send back
- Step 1: signed in yes or no; any block page or extra confirmation; whether the window closed by itself.
- Step 2: dialog yes or no; accepted or not; text complete, broken or missing words; formatted or plain.
- Step 3: finished or failed (title and kind); any APKs left behind.
- Steps 4 and 5: the command outputs.
- Keychain prompts: how many, and whether `BMAC_SIGN_IDENTITY` was set.

## Undo
- Sign out: the **Sign out** button on the card, or `just bmac google sign-out`. This removes bmac's Keychain item.
- Google lists bmac as an "Android" device in your account's device list; remove it there if you want.
- Delete the downloaded version: move `<data dir>/versions/1.21.72.01` to the Trash.
