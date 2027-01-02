# Metadata and artwork

[Guide home](README.md)

Open **Settings → Library → Metadata & artwork**. Changes default to MusicOS-only overrides. Writing to music files is a separate choice for each application.

## Find an album

Use **Find albums** to search by album or artist. **All albums** includes releases without a suggestion. **Has suggestions** shows releases with matches ready to review. **Check library for suggestions** starts a background check. Cancel keeps the suggestions already found.

Open a release and choose **Details**, **Songs**, or **Cover**. Album and song menus take you straight to the relevant editor. On smaller windows, **Back to albums** returns you to the same list position.

## Edit and save

Type a change, then press Return, press Command-S (Control-S on Windows and Linux), or choose the save button. A message confirms what was saved, with **Undo** beside it.

- **Details** edits the values shared by the album. Names already in your library are offered as you type. **Use all suggestions** applies every suggested change at once, or select only the ones you want. Expand **See affected songs** when values differ across the album.
- **Songs** edits titles, disc numbers and track numbers in one list. **Renumber in this order** fills in the numbers for you. Open a song for its other tags or lyrics.
- **Cover** compares the current image with a proposed cover. **Save cover** changes only the artwork. You can also click the album cover, or drop an image anywhere on the editor.

**More metadata tools → Bulk edit** changes selections across albums. Only the fields you type in change.

Two choices still show every change before saving: a cover with a lower resolution than the current one, and **Save to files too…**, which writes to the music files as well. Check the recording and release sources when choosing between editions. If the album changes while you're editing, your typed values stay and the current values refresh.

## History and Undo

History displays the latest 50 change batches across restarts. Undo restores the previous values, override protection, and relevant artwork references transactionally. Earlier records remain stored; this screen displays the latest 50.

Later conflicting edits or changed source identities prevent automatic Undo. Expand Compare changes to inspect before, after, and current values. No partially undone bulk batch is committed.

## Artist profiles

Artist profiles has its own cached/checking/unavailable status and retry action. Cached portraits and biographies remain available offline and during provider failures. Technical details stay behind Details rather than appearing in collection navigation.

## Ignore one match

Choose **Ignore suggestion** beside a suggestion or in its comparison. This hides that candidate across restarts and routine rescans, without changing any song fields or artwork. A genuinely different recording, release, or suggested value may still be offered.

The **Ignored** tab lists hidden matches. **Restore suggestion** allows the current matching candidate to be reviewed again. Changed songs or candidates still require a fresh comparison before applying.

## Also write to music files

This option starts off for every application. Review the affected files, supported fields, permissions and required backup space before enabling it. Pause playback before replacing files. MusicOS stages and validates format-aware tag changes without transcoding the audio. Unsupported or protected files fail with a specific error; a failed stage leaves originals untouched.

Original-file backups remain stored until you explicitly remove them under **History → Original-file backups**. File Undo checks both current metadata and file identities before restoring anything. Later changes stop automatic restoration rather than being overwritten. Removing a backup disables file Undo for that application.

Interrupted file work uses a recovery journal. MusicOS checks it at startup; **Retry interrupted file work** checks again after you resolve the reported access or identity conflict. Do not remove or edit journal files to force an operation through.
