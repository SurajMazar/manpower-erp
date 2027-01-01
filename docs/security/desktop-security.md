# Desktop app

- It is a window for the office's web address and keeps no data, token or secret of its own. The session cookie stays in the system's web view.
- Only `https` addresses are accepted, except this computer. The window opens nothing but that address; other links go to the browser.
- Pages of the office may call three things: show a notice, set the unread number, print. Files, programs and settings are out of reach. This is a list of permissions, not a filter, and `test/boundary.mjs` tries the forbidden ones.
- `manpower-erp://open/app/…` links can only choose a page, never a server.
- Downloads get a clean name and never replace a file.
- "Change the office" deletes the session of the old one.
- Updates are only installed with a valid signature. Builds without the key do not update.

Open: installers are not signed yet, so macOS and Windows warn about them. Do not hand them out before that is done.
