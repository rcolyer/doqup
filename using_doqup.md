# Using doqup

<img align="right" src="data:image/png;base64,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">

doqup is a Markdown viewer which renders Markdown documents as nicely
formatted pages, follows the [links](#links) between them with
[back-history](#back-and-forward), and keeps up with changes as you [edit
them](#editing) in your own editor. It also features a
[Bookmarks](#bookmarks) feature which can optionally [save your
progress](#tracked-bookmarks) automatically as you scroll and navigate. This
guide is built into doqup and available by choosing **Help → Using doqup** to
read it.

On macOS, read ⌘ wherever this guide says Ctrl.


## Contents

- [Opening documents](#opening-documents)
- [Reading and moving around](#reading-and-moving-around)
- [What doqup understands](#what-doqup-understands)
- [Finding text](#finding-text)
- [Bookmarks](#bookmarks)
- [Editing](#editing)
- [Printing and PDF](#printing-and-pdf)
- [Appearance](#appearance)
- [The command line](#the-command-line)
- [Settings and files](#settings-and-files)
- [Keyboard shortcuts](#keyboard-shortcuts)

## Opening documents

You can open a document in any of these ways:

- **File → Open…** (Ctrl+O), or the **Open…** button in the toolbar.
- **Drop** a Markdown file onto the window.
- **Start doqup with a file**: `doqup notes.md`, or open the file with doqup
  from your file manager.
- **Follow a link** from another document (see below).
- **Choose a bookmark** or a search result (see [Bookmarks](#bookmarks) and
  [Finding text](#finding-text)).

The Open dialog shows Markdown files by their extension: `.md`, `.markdown`,
`.mdown`, `.mkd`, `.mkdn`, `.mdwn`, `.mdtxt`, `.mdtext`, `.Rmd`, `.qmd` and
`.txt`. Choose **All files** to open any other text file as Markdown.

doqup watches the file it shows. When the file changes on disk, the page is
updated at once and stays where you were reading. **File → Reload** (Ctrl+R)
renders it again by hand.

## Reading and moving around

### Links

- A link to another Markdown file opens it in the same window, at the
  `#section` the link names, if any.
- A link to a `#section` of the same document scrolls to that heading.
- Links to web pages open in your web browser.
- Relative links and images (`images/plot.png`, `../other.md`) are found next
  to the document, just as they would be on GitHub.

Right-click a link for **Open Link in New Window**, which opens a Markdown
document in a second doqup window, at the section the link names.

Right-click an image for **Save Image As**, which asks where to save a copy of
it, **Copy Image**, which puts the picture on the clipboard for pasting into
other programs, and **Copy Image Address**.

### Back and forward

The **‹** and **›** buttons at the left of the toolbar move back and forward
through the documents and sections you have visited, and each one returns to
where it was scrolled. Right-click either button for the list of steps, and
choose one to go straight there. They are greyed out when there is nowhere to
go.

You can also use Alt+← and Alt+→ (⌘[ and ⌘] on macOS) or the back and forward
buttons on the side of a mouse if these are present.

### The document's name

The name of the document is at the right of the toolbar. Hover over it to see
its full path. Right-click it for:

- **Copy Full Path**, which copies the path to the clipboard.
- **Browse File Location**, which opens your system's file browser at the
  document's folder, with the file selected.

### Zoom

**View → Zoom In** (Ctrl+=), **Zoom Out** (Ctrl+-) and **Actual Size**
(Ctrl+0) change the size of the document. The toolbar and the find bar keep
their size, and you stay at the same place in the text. Printing and PDF
export ignore the zoom.

## What doqup understands

doqup reads [CommonMark](https://commonmark.org), the standard form of
Markdown, plus three sets of additions that you can switch on and off. Each
has a checkbox in the toolbar and an item in the **View** menu, and all three
are on at first. doqup remembers your choice.

### GitHub Flavored Markdown

**View → GitHub Flavored Markdown** (Ctrl+Shift+G) adds what GitHub shows:

- tables, task lists (`- [x] done`) and ~~strikethrough~~;
- links made from plain web addresses;
- footnotes (`text[^1]` and `[^1]: note`);
- alerts, such as `> [!NOTE]`, `> [!TIP]`, `> [!IMPORTANT]`, `> [!WARNING]`
  and `> [!CAUTION]`;
- emoji shortcodes, such as `:tada:`;
- math in `` $`…`$ `` and in ```` ```math ```` blocks.

### Pandoc extensions

**View → Pandoc Extensions** (Ctrl+Shift+D) adds the syntax of
[Pandoc](https://pandoc.org):

- a title block (`% Title`, `% Author`, `% Date`) or YAML metadata at the top,
  shown as a title header;
- footnotes, and inline footnotes (`^[a note]`);
- definition lists;
- subscript and superscript (`H~2~O`, `x^2^`);
- grid tables, and table captions (`Table: …`);
- attributes on headings, code, links and images (`{#id .class key=val}`);
- fenced divs (`::: {.warning}` … `:::`) and bracketed spans
  (`[text]{.smallcaps}`);
- an image alone in a paragraph becomes a figure with its caption;
- smart punctuation: curly quotes, dashes from `--` and `---`, and `...` as an
  ellipsis.

### Code and extra languages

Code blocks are coloured for every language GitHub colours, more than 800 of
them. doqup knows each one by every name GitHub accepts (`csharp`, `c#` and
`cs` are all C#) and by its file extension, using GitHub's own grammars, in
light and dark colours.

**View → Extra Languages** (Ctrl+Shift+X) adds about 190 languages that GitHub
leaves plain, such as PL/SQL, Org, RISC-V and MIPS assembly, systemd units,
Logo, AutoHotkey 2, Hjson and log files. It never changes how a language that
GitHub knows is shown.

A code block too wide for the window scrolls sideways. To select text past
its edge, drag past the edge and the block scrolls with you.

### Math

TeX math between `$…$` (inline) or `$$…$$` (display) is typeset with MathJax,
which comes with doqup, so it works without a network connection.

### HTML

HTML written in a document is shown, as on GitHub, so `<details>` boxes,
`<kbd>` keys and `<img>` tags with sizes all work. Scripts in a document never
run.

## Finding text

### Find in the document

**Edit → Find** (Ctrl+F), or the magnifier button in the toolbar, opens the
find bar. Type, and every match in the document is highlighted, with the
current one in a stronger colour and its number shown, such as `3/9`.

- **Next match:** Enter, F3, Ctrl+G or the ⌄ button.
- **Previous match:** Shift+Enter, Shift+F3, Shift+Ctrl+G or the ⌃ button.
- **Close:** Escape or the × button.

Case does not matter, and a space matches any run of spaces and line breaks,
so a phrase is found even where it wraps onto the next line. A match inside a
closed `<details>` box opens the box. doqup remembers what you searched for
until you quit it.

### Find in Repo

**Edit → Find in Repo** (Ctrl+Shift+F) opens a window that searches every
Markdown file of the git repository holding the document. With no document
open it uses the repository holding the folder doqup was started in. The item
is greyed out when there is no repository.

Type and press Enter or **Search**. The results list each file with its
matching lines and the matches marked. Click a line, or select it and press
Enter, to open that file in the main window with that match centred and
highlighted. The window stays open for the next one.

Files that git ignores are left out, and so are `.txt` files.

### Find in Directories

**Edit → Find in Directories** works the same way, but searches the folder of
the document and all its subfolders. Folders whose names start with a dot,
such as `.git`, are passed over. With no document open it searches the folder
doqup was started in, or your home folder if doqup was started from its own
program folder (as it is from a desktop menu).

### Changing the folder searched

The box under the search box shows the folder searched. To search somewhere
else, type a folder there and press Enter (a path from the top of the disk,
or starting with `~/` for your home folder), or click **Browse…** to choose
one. Escape puts the box back as it was.

In Find in Repo, a folder inside a repository is searched on its own, still
without the files git ignores. A folder outside any repository is searched as
Find in Directories would.

Each window remembers its last search until you quit doqup, and the window
remembers its size and place on the screen.

## Bookmarks

A bookmark saves the whole state of your reading: the document, exactly where
it is scrolled to, the back and forward history, the three toggles and the
zoom. Choosing it from the **Bookmarks** menu brings all of that back.

- **Add** (Ctrl+D) bookmarks where you are now.
- **Update** replaces a bookmark you choose with where you are now.
- **Delete** removes the bookmark you choose.

A bookmark is named after the document. If the document is in a git
repository, the top-level directory name of the repository becomes the prefix
to the name, such as `doqup: examples/sample.md`. Otherwise, if it is in a
home folder (e.g. `~` for your own) it is named like `~/notes/a.md`. If none
of those apply, it is named by its full pathname.

### Tracked bookmarks

**Add and Track** and **Update and Track** make a *tracked* bookmark, marked
`*` in the menu. It keeps up with your reading:

- As you scroll, follow links and go back and forward, the bookmark follows.
- When you leave it, its position is saved: when you quit doqup, choose
  another bookmark, or open a document any other way (File → Open, a drop, a
  search result). Opening something else also ends the tracking, so the new
  document does not take the bookmark over.
- Opening a tracked bookmark tracks it again.

A plain **Update** turns a tracked bookmark back into an ordinary one. The
tracking setting of a bookmark can also be toggled in the [Bookmark
Manager](#the-bookmark-manager).

### Folders

Bookmarks can be kept in folders, which show as submenus of the Bookmarks
menu. Once there are folders, **Add** and **Add and Track** open a list of
them to add into. Clicking Add or Add and Track itself, or choosing **Top
Level**, adds at the top.

### The Bookmark Manager

**Bookmarks → Bookmark Manager…** opens a window to arrange your bookmarks:

- Drag bookmarks to reorder them, or to move them into and out of folders.
- **New Folder** makes a folder; select a folder to rename it.
- **Add Bookmark…** adds one by its file's path.
- The box beside each bookmark turns tracking on or off.
- Select a bookmark to see its details, and to set where it opens: a heading
  of the document, and how many blocks (paragraphs, lists, tables…) below it.
- Double-click a bookmark to open it.
- Right-click a bookmark for **Delete**.
- Bookmarks with missing files are marked, and **Delete All Missing**
  removes them all.

Drag the divider between the list and the details to resize them; double-click
it for the usual widths.

## Editing

doqup is a viewer, but it opens your editor for you. **Edit md** (Ctrl+E, or
the button in the toolbar) opens the document in it, and doqup shows your
changes each time you save.

The first time, doqup offers the editors it finds on your system, such as
GVim, Vim in a terminal, VS Code, Sublime Text, Typora or Notepad++, or takes
a command of your own. Write `%s` where the document's path goes, such as
`code --goto %s`. The command is run directly, not through a shell. Change it
later in **Edit → Preferences** (Ctrl+,).

## Printing and PDF

**File → Print…** (Ctrl+P) opens the system print dialog. **File → Export
PDF…** (Ctrl+Shift+E) saves a PDF.

Both use a layout made for paper: black text on white, and no toolbar. Code
blocks, images, tables and short quotes move whole to the next page rather
than break, unless they are too long for one page. A heading moves with what
follows it rather than end a page.

Links in an exported PDF can be clicked: links to web pages open them, links
within the document go to the page the section is on, and links to other
files open those files.

## Appearance

**View → Dark Mode** switches between light and dark. Until you choose, doqup
follows your system's appearance.

## The command line

```sh
doqup [OPTIONS] [FILE]
```

| Option | Does |
|--------|------|
| `--pdf OUT` | Export FILE to the PDF file OUT and exit, without a window |
| `--section ID` | Open FILE at the heading with this id |
| `--no-gfm` | Switch GitHub Flavored Markdown off for this run |
| `--no-pandoc` | Switch the Pandoc extensions off for this run |
| `--no-extra` | Switch the extra languages off for this run |
| `-h`, `--help` | Show the options |
| `-V`, `--version` | Show the version |

A heading's id is its text in lower case, with spaces as hyphens and most
punctuation dropped: `## Getting started` has the id `getting-started`.

## Settings and files

doqup remembers, between runs:

- the size of its windows, whether each was maximized, and where the find
  window was;
- the divider in the Bookmark Manager;
- the three toggles, and Dark Mode once you have chosen it;
- your editor.

These are kept in `settings.json`, in this folder:

| System | Folder |
|--------|--------|
| Linux | `~/.config/doqup` |
| macOS | `~/Library/Application Support/doqup` |
| Windows | `%APPDATA%\doqup` |

Delete the file to go back to the defaults.

Bookmarks are kept beside it in `bookmarks.json`, which you may read and edit
by hand. Every open doqup window picks up changes to it within a second. If
doqup cannot read the file, it says so and leaves the file alone.

## Keyboard shortcuts

| Action | Shortcut |
|--------|----------|
| Open | Ctrl+O |
| Reload | Ctrl+R |
| Edit md | Ctrl+E |
| Print | Ctrl+P |
| Export PDF | Ctrl+Shift+E |
| Quit | Ctrl+Q |
| Back / forward | Alt+← / Alt+→ (⌘[ / ⌘] on macOS), mouse side buttons |
| Find | Ctrl+F |
| Next / previous match | Enter, F3 or Ctrl+G / Shift+Enter, Shift+F3 or Shift+Ctrl+G |
| Close the find bar | Escape |
| Find in Repo | Ctrl+Shift+F |
| Add bookmark | Ctrl+D |
| Preferences | Ctrl+, |
| GitHub Flavored Markdown on/off | Ctrl+Shift+G |
| Pandoc Extensions on/off | Ctrl+Shift+D |
| Extra Languages on/off | Ctrl+Shift+X |
| Zoom in / out / actual size | Ctrl+= / Ctrl+- / Ctrl+0 |

