<p align="center"><img src="assets/doqup-logo.svg" alt="doqup" width="200"></p>

# doqup

A fast, cross-platform Markdown viewer written in Rust, for Linux, Windows, and macOS.

| Light | Dark |
|:-----:|:----:|
| ![Rust code with syntax highlighting, in light mode](docs/screenshots/code-light.png) | ![The same code in dark mode](docs/screenshots/code-dark.png) |
| ![A diagram and a captioned figure, in light mode](docs/screenshots/images-light.png) | ![The same pictures in dark mode](docs/screenshots/images-dark.png) |

These show [`examples/code.md`](examples/code.md) and
[`examples/images.md`](examples/images.md) on Linux.

For a full guide to every feature, see **[Using doqup](using_doqup.md)**, which is also
built into doqup under **Help → Using doqup**.

- **GitHub Flavored Markdown** (toggle, on by default): tables, task lists, strikethrough,
  autolinks, footnotes, alerts (`> [!NOTE]`), emoji shortcodes (`:tada:`), and math in
  `` $`…`$ `` and ```` ```math ```` blocks.
- **Pandoc extensions** (toggle, on by default): title blocks (`% Title`) and YAML
  metadata, footnotes and inline footnotes (`^[…]`), definition lists, sub/superscript
  (`H~2~O`, `x^2^`), grid tables, attributes on headings, code, links and images
  (`{#id .class key=val}`), fenced divs (`::: {.warning}`), bracketed spans
  (`[text]{.smallcaps}`), implicit figures, table captions (`Table: …`) and smart punctuation.
- **Syntax highlighting** for every language GitHub highlights (over 800), under every name
  GitHub knows it by (`csharp`, `c#`, `js`, `golang`, `console`, …) and by file extension
  (`cs`, `rs`, `h`). doqup uses GitHub's own grammars, from
  [Linguist](https://github.com/github-linguist/linguist), in light and dark colours.
- **Extra** languages (toggle, on by default): highlighting for some 190 more that GitHub
  does not colour, such as PL/SQL, Org, RISC-V and MIPS assembly, systemd units, Logo,
  AutoHotkey 2, Hjson and log files. They never change how a language GitHub knows looks.
- **MathJax** for `$inline$` and `$$display$$` TeX math, bundled so it works offline.
- **Printing** through the system print dialog, with a print stylesheet.
- **PDF export** to a file, from the window or the command line, with clickable links.
- **Dark mode** (View → Dark Mode), following the system's appearance until you choose.
- **Find** (Edit → Find, Ctrl+F, or the magnifier in the toolbar) highlights every match
  in the document and steps through them with Enter and Shift+Enter (or F3 / Shift+F3),
  showing where you are, such as `3/9`. Case does not matter, and a space matches any run
  of white space, line breaks included.
- **Find in Repo** (Edit → Find in Repo, Ctrl+Shift+F) searches every Markdown file of
  the git repository holding the document (with none open, the one holding the current
  folder; otherwise the item is greyed out). It lists the matching files and lines, and
  clicking one opens its file in the main window with that match centred and highlighted.
  Markdown files are found by extension (`.md`, `.markdown`, `.Rmd`, `.qmd`, …; not
  `.txt`), and files git ignores are left out.
- **Find in Directories** (Edit → Find in Directories) does the same for the document's
  folder and all its subfolders, hidden ones aside. With no document open it searches the
  folder doqup was started in, or the home folder if that was doqup's own program folder.
  In either window the folder searched can be changed: type it, or choose it with
  Browse…. Find in Repo then searches just that folder and below, still leaving out what
  git ignores (or, in a folder outside any repository, everything but hidden folders). Find, Find in Repo and Find in Directories each remember their last search
  while doqup runs.
- **Back and forward** buttons through the documents and `#sections` visited, returning
  to where each was scrolled; right-click either one for its list of steps.
- **The document's name**, at the right of the toolbar, shows its full path when you hover
  over it. Right-click it to **Copy Full Path**, or to **Browse File Location**, which opens
  the system's file browser at its folder with the file selected.
- **Open Link in New Window**, in a link's right-click menu, opens a Markdown document in a
  second window, at the section the link names.
- **Save Image As** and **Copy Image**, in an image's right-click menu, save a copy of the
  image or put the picture on the clipboard.
- **Bookmarks** (Ctrl+D to add) save the whole browsing state: the document and exactly
  where it is scrolled to, the back and forward history, the three toggles and the zoom.
  Choosing one returns to all of it. Update and Delete each open a list of the bookmarks;
  Update replaces the one you pick with where you are now. **Add and Track** and
  **Update and Track** do the same and also keep the bookmark up to date as you follow
  links and go back and forward, and save the reading position when you leave it: on
  closing doqup, choosing another bookmark, or opening a file any other way (File → Open,
  a drop, Find in Repo), which also ends the tracking. A tracked bookmark, marked `*` in
  the menu, is tracked again whenever you open it, until a plain
  Update makes it an ordinary bookmark. Folders of bookmarks show as submenus. Once
  there are folders, Add and Add and Track open a list of them to add into; clicking
  Add or Add and Track itself, or Top Level in that list, still adds at the top.
- The **Bookmark Manager** (Bookmarks → Bookmark Manager…) arranges bookmarks: drag them
  to reorder them or to move them into and out of folders, make and rename folders, add a
  bookmark by its path, turn tracking on or off with the box beside each one, and delete
  them. It marks bookmarks whose file is missing, and Delete All Missing removes them all.
  It also sets where a bookmark opens, as a heading of the document and how many blocks
  (paragraphs, lists, tables…) below it. A bookmark is named by its
  git repository (`doqup: examples/sample.md`), else by home folder (`~/notes/a.md`,
  `~ann/a.md`), else by its full path, shortened on the left to keep the menu within a
  third of the screen.
- **Edit md** opens the document in your editor; doqup shows your changes each time you
  save. The first time, it offers the editors it finds (GVim, Vim in your terminal, VS
  Code, Sublime Text, Typora, Notepad++, …) or takes a command line of your own, with `%s`
  for the document's path. Change it later in Edit → Preferences.
- Live reload when the file changes on disk, links between Markdown files, relative
  images, drag and drop, and zoom.

The three toggles are in the toolbar and in the **View** menu.

doqup remembers the size of its window, the Bookmark Manager's and the find window's (and
whether each was maximized), where the find window was, where the manager's divider is, the GitHub Flavored, Pandoc and Extra toggles,
Dark Mode once you have set it, and your editor, in `settings.json` in `~/.config/doqup` on
Linux, `~/Library/Application Support/doqup` on macOS, or
`%APPDATA%\doqup` on Windows. Delete the file to go back to the defaults.

Bookmarks are kept beside it, in `bookmarks.json`, which you may read and edit. A field
missing from a bookmark takes its default, so bookmarks from older versions keep working,
and fields from newer versions are kept. Every open doqup window lists changes to the
file within a second. A file doqup cannot read is left alone and reported.

## Usage

```sh
doqup [OPTIONS] [FILE]

    --pdf <OUT>      Export FILE to the PDF file OUT and exit
    --section <ID>   Open FILE at the heading with this id
    --no-gfm         Switch GitHub Flavored Markdown off for this run
    --no-pandoc      Switch Pandoc extensions off for this run
    --no-extra       Switch highlighting of extra languages off for this run
    -h, --help       Show this help
    -V, --version    Show the version
```

Open [`examples/sample.md`](examples/sample.md) for a tour of every feature, or
[`examples/code.md`](examples/code.md) and [`examples/images.md`](examples/images.md),
the documents in the screenshots above.

| Action                      | Shortcut (⌘ on macOS)  |
|-----------------------------|------------------------|
| Back / forward              | Alt+← / Alt+→ (⌘[ / ⌘] on macOS), mouse side buttons |
| Open                        | Ctrl+O                 |
| Reload                      | Ctrl+R                 |
| Edit md                     | Ctrl+E                 |
| Find / next / previous      | Ctrl+F / Enter or F3 / Shift+Enter or Shift+F3 |
| Find in Repo                | Ctrl+Shift+F           |
| Add bookmark                | Ctrl+D                 |
| Preferences                 | Ctrl+,                 |
| Print                       | Ctrl+P                 |
| Export PDF                  | Ctrl+Shift+E           |
| Toggle GitHub Flavored      | Ctrl+Shift+G           |
| Toggle Pandoc               | Ctrl+Shift+D           |
| Toggle Extra                | Ctrl+Shift+X           |
| Zoom in / out / actual size | Ctrl+= / Ctrl+- / Ctrl+0 |

## Building

Requires Rust 1.88 or newer.

**Linux** needs WebKitGTK 4.1 and GTK 3 development files:

```sh
# Debian / Ubuntu
sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev
# Fedora
sudo dnf install webkit2gtk4.1-devel gtk3-devel
# Arch
sudo pacman -S webkit2gtk-4.1 gtk3
```

**Windows** uses the WebView2 runtime, which ships with Windows 10 and 11.
**macOS** uses the system WKWebView (macOS 11 or newer).

```sh
cargo build --release
./target/release/doqup README.md
```

On Windows the build gives the `.exe` doqup's icon when the Windows resource
compiler is available, as it is with the MSVC tools.

To add doqup to the application menu on Linux, with its icon:

```sh
install -Dm755 target/release/doqup ~/.local/bin/doqup
install -Dm644 assets/doqup.desktop ~/.local/share/applications/doqup.desktop
for s in 16 24 32 48 64 128 256 512; do
  install -Dm644 assets/icons/doqup-$s.png ~/.local/share/icons/hicolor/${s}x$s/apps/doqup.png
done
install -Dm644 assets/icons/doqup.svg ~/.local/share/icons/hicolor/scalable/apps/doqup.svg
```

The icons in `assets/icons` are made from `assets/doqup-logo.svg` by
`scripts/make-icons.sh`.

## How it works

| Part | Where |
|------|-------|
| Markdown → HTML (comrak, with the GFM and Pandoc option sets) | `src/render.rs` |
| Pandoc syntax comrak lacks (metadata, divs, spans, figures, captions) | `src/pandoc.rs` |
| Syntax highlighting (giallo, with GitHub's grammars) | `src/highlight.rs`, `vendor/giallo` |
| Window, menu, IPC, live reload, command line | `src/main.rs`, `src/menu.rs` |
| Settings kept between launches | `src/settings.rs` |
| Finding and running editors | `src/editor.rs` |
| Back and forward history | `src/history.rs` |
| Bookmarks, and the Bookmark Manager window | `src/bookmarks.rs`, `src/manager.rs`, `assets/manager.*` |
| Find in Repo and Find in Directories: the search, and its window | `src/search.rs`, `src/finder.rs`, `assets/finder.*` |
| Browse File Location per platform | `src/reveal.rs` |
| `doqup://` protocol: page, assets, document folder | `src/serve.rs` |
| PDF export per platform | `src/pdf.rs` |
| File dialogs | `src/dialogs.rs` |
| Icons, and the About window on Linux | `src/icon.rs`, `src/about.rs` |
| Page script, styles, MathJax | `assets/` |

The document is rendered to HTML in Rust and shown in the platform's web view
([wry](https://github.com/tauri-apps/wry)). The page is served from the URL of the
document's folder, so relative links and images (`../img.png` included) resolve to
real files. Raw HTML in a document is shown, but a Content-Security-Policy stops it
from running scripts.

PDF export uses each platform's own print engine, so the PDF matches the printout:
GTK's print-to-file on Linux, WebView2's `PrintToPdf` on Windows, and an
`NSPrintOperation` save job on macOS. WebKitGTK prints no links, so on Linux
each link is painted in a colour of its own for the export, and doqup then turns
those marks into the PDF's links and takes them out (`src/pdf_links.rs`).

## Testing status

The Linux build is tested end to end: rendering, toggles, live reload, link
navigation, the print dialog, and PDF export from both the window and `--pdf`.
The Windows and macOS code type-checks and passes clippy for
`x86_64-pc-windows-msvc` and `aarch64-apple-darwin`, but has not been run on
those systems yet; CI ([`.github/workflows/ci.yml`](.github/workflows/ci.yml)) builds and tests all three.

## Releasing

Run the release script with the new version. It shows the recent releases and asks before
it sets the version in `Cargo.toml` and `Cargo.lock`, commits them and tags the commit
(`-y` skips the question). Then push the commit and the tag:

```sh
scripts/set_release_version.py 0.1.3
git push
git push --tags
```

The [release workflow](.github/workflows/release.yml) checks that the tag is
`v` and a semantic version matching `Cargo.toml`, then runs CI on Linux, macOS
and Windows. If every check passes, it publishes the release "doqup v0.1.3".
Its notes list the commits since the last release, oldest first. When
developing, this release process should be kept in mind, and the short summary
of commits should, whenever possible, be suitable for a user-facing release
bullet point to minimize manual clean-up of this summary. The release workflow
attaches `doqup-Linux.zip`, `doqup-macOS.zip` and `doqup-Windows.zip` from the
CI artifacts. A version with a suffix, such as `v1.0.0-rc.1`, is marked as a
prerelease.

## License

GPLv3 ([`LICENSE.txt`](LICENSE.txt)); the About window shows the full text on Linux. Bundles MathJax (Apache-2.0); see ([`assets/THIRD-PARTY.md`](assets/THIRD-PARTY.md)).

