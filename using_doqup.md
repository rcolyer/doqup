# Using doqup

doqup is a Markdown viewer: it shows Markdown documents as formatted pages,
follows the links between them, and keeps up with changes as you edit them in
your own editor. This guide covers everything it does. It is also built into
doqup: choose **Help → Using doqup** to read it there.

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
- Links to web pages open in your browser.
- Relative links and images (`images/plot.png`, `../other.md`) are found next
  to the document, just as they would be on GitHub.

Right-click a link for **Open Link in New Window**, which opens a Markdown
document in a second doqup window, at the section the link names.

### Back and forward

The **‹** and **›** buttons at the left of the toolbar move back and forward
through the documents and sections you have visited, and each one returns to
where it was scrolled. Right-click either button for the list of steps, and
choose one to go straight there. They are greyed out when there is nowhere to
go.

You can also use Alt+← and Alt+→ (⌘[ and ⌘] on macOS) or the back and forward
buttons on the side of a mouse.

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

A bookmark is named after its document: by its git repository, such as
`doqup: examples/sample.md`; else from your home folder, such as
`~/notes/a.md`; else by its full path.

### Tracked bookmarks

**Add and Track** and **Update and Track** make a *tracked* bookmark, marked
`*` in the menu. It keeps up with your reading:

- As you scroll, follow links and go back and forward, the bookmark follows.
- When you leave it, its position is saved: when you quit doqup, choose
  another bookmark, or open a document any other way (File → Open, a drop, a
  search result). Opening something else also ends the tracking, so the new
  document does not take the bookmark over.
- Opening a tracked bookmark tracks it again.

A plain **Update** turns a tracked bookmark back into an ordinary one.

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
- Bookmarks whose file is missing are marked, and **Delete All Missing**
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
