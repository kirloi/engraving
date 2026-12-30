# How Engraving works

Two crates: `engraving-kit` knows fonts, folders and the system, and has no window; `app` is
the Tauri window (Rust commands in `app/src`, plain HTML, CSS and JavaScript in `app/ui`, no
build step).

## Where things are kept

In the app’s data folder (`%APPDATA%\io.github.kirloi.engraving` on Windows,
`~/Library/Application Support/…` on a Mac, `~/.local/share/…` on Linux):

| | |
|---|---|
| `library.json` | What you decided: folders, what is on, stars, collections, corrected kinds, what was taken over, settings |
| `fonts.json` | What was read from the fonts. It can be made again |
| `copies/` | Fonts that are on and whose drive can leave |
| `icons/` | The SVG of each icon, by fingerprint, and in `before/` the earlier files of fonts that were made again |
| `google/` | Google’s list, asked for anew after three days, and the letters its fonts were shown with |
| `drawings/` | The name of each font on such a drive, drawn in it, for when it is away |

A font is known by a fingerprint of its file, so it keeps its star, collections and switch when
the file is moved or renamed.

## Kinds

`measure.rs` draws a few letters of each font and measures them: stroke, contrast, feet, how
square the round letters are, whether widths are equal, whether outlines are hollow or cut.
`sort.rs` turns the numbers into kinds. Names count only for blackletter, and as a hint for
script and sci-fi. A family gets the kinds that at least half of its styles have; Block is decided
by its most regular style, so that a Black weight doesn’t make a text family Block.

To judge a change: `cargo run --release -p engraving-kit --example sheet -- <fonts> <output>`
draws a sheet for each kind.

## Turning on and off

| | On | Off |
|---|---|---|
| Windows | An entry in this user’s list of fonts, ending in “(Engraving)”, and `AddFontResourceExW` | The entry goes, and `RemoveFontResourceExW` |
| Mac | `CTFontManagerRegisterFontsForURL`, for this user | `CTFontManagerUnregisterFontsForURL` |
| Linux | A link in `~/.local/share/fonts/engraving` | The link moves to a folder `off` in the app’s data |

They stay on after Engraving is closed and after signing in again.

## Dropping

The window hears from Rust only what kind of things were dropped, says where they go, and never
sees or sends a path. Single fonts are copied to `Documents/Engraving fonts/Added`.

## Google Fonts

`google.rs` uses the public list and the download list of fonts.google.com, neither of which
needs a key, and the style sheets of the Google Fonts API with `text=`, so that a preview is a
few letters and not a whole font. A row is asked for only after it has rested for a moment.
Files are only taken from `fonts.gstatic.com`. The two lists aren’t a documented service: when
they change, `cargo test -p engraving-kit --test google -- --ignored` says so.

## Fonts of icons

`icon_font.rs` reads an SVG with `usvg`, turns lines into outlines, joins the shapes and cuts
what is white or clipped, and writes one TrueType font per style. Light and Bold draw the lines
at about 60% and 155% of their width; they are only offered when every icon is made of lines.
Icons have the codes from U+E000 on, which stay theirs when others are taken out or renamed, so
a document made with an earlier version of the font still shows the right ones. A ligature turns
the name into the icon.

## Drives

A folder is Here, Away or Empty. Whether it answers is asked with a limit of 6 seconds, because
a dead server can hang for a minute. Away and Empty never take a font out of the library. Folders
on this computer’s disks are watched; those on drives are asked every 15 seconds and read
through every 15 minutes, because they don’t tell reliably.

## Taking over

Fonts of another manager keep their file. Fonts in the system’s folder for this user are moved
to `Documents/Engraving fonts`. On Windows, those installed for everyone need an administrator:
the app starts itself again with `--fonts <list>` for that one job. Each step is written down
before it counts, and is undone if the next one fails.

No code here deletes a file. `tests/promises.rs` looks for it.

## Trying it out safely

With `ENGRAVING_TRIAL=<folder>` the app keeps everything in that folder and uses a list of fonts
of its own, so nothing real is turned on, off or moved. `ENGRAVING_TRIAL_DRIVE=<folder>` makes
a folder count as a drive that can leave: rename it to pull the plug. Only in a trial, the command
`try_drop` stands in for dropping something with the mouse.

## Tests

`cargo test`, and `node --test "app/tests/*.test.js"`. `tests/live.rs` turns a made-up font on in
the real system. It runs on GitHub’s computers, and here only by hand: `cargo test -p engraving-kit --test live -- --ignored`.

## Making a release

The version is in `VERSION` and `Cargo.toml`. A tag `v<version>` builds every installer into a
draft release. The logo is `assets/logo.svg`; after a change, run
`npx @tauri-apps/cli icon` for `app/icons` and `scripts/make-installer-art.ps1`.
