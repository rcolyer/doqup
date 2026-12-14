//! Opening the document in an editor: the editors suggested when choosing
//! one, and running the chosen command line.
//!
//! A command line is split into words like a shell would at its simplest:
//! on spaces, with '…' or "…" quoting a word that has spaces. Backslashes
//! are ordinary characters, so Windows paths need no escaping. Each `%s`
//! becomes the document's path; with no `%s` the path is added at the end.
//! No shell runs the command, so the path needs no quoting.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Suggestion {
    pub label: String,
    pub command: String,
}

fn suggest(out: &mut Vec<Suggestion>, label: impl Into<String>, command: impl Into<String>) {
    out.push(Suggestion { label: label.into(), command: command.into() });
}

/// Editors found on this system that suit Markdown, best first.
pub fn suggestions() -> Vec<Suggestion> {
    let mut out = Vec::new();
    platform_suggestions(&mut out);
    out
}

#[cfg(target_os = "linux")]
fn platform_suggestions(out: &mut Vec<Suggestion>) {
    if which("gvim").is_some() {
        suggest(out, "GVim", "gvim %s");
    }
    if let Some((name, prefix)) = default_terminal() {
        for (vim, label) in [("vim", "Vim"), ("nvim", "Neovim")] {
            if which(vim).is_some() {
                suggest(out, format!("{label} in {name}"), format!("{prefix} {vim} %s"));
            }
        }
    }
    let gui = [
        ("code", "Visual Studio Code"),
        ("codium", "VSCodium"),
        ("subl", "Sublime Text"),
        ("zed", "Zed"),
        ("zeditor", "Zed"),
        ("typora", "Typora"),
        ("ghostwriter", "ghostwriter"),
        ("marktext", "MarkText"),
        ("apostrophe", "Apostrophe"),
        ("neovide", "Neovide"),
        ("emacs", "Emacs"),
        ("kate", "Kate"),
        ("gnome-text-editor", "GNOME Text Editor"),
        ("gedit", "gedit"),
        ("mousepad", "Mousepad"),
        ("xed", "Xed"),
        ("pluma", "Pluma"),
        ("featherpad", "FeatherPad"),
        ("geany", "Geany"),
        ("kwrite", "KWrite"),
    ];
    for (bin, label) in gui {
        if which(bin).is_some() && !out.iter().any(|s| s.label == label) {
            suggest(out, label, format!("{bin} %s"));
        }
    }
    if which("xdg-open").is_some() {
        suggest(out, "The system's default app for .md", "xdg-open %s");
    }
}

/// The terminal to run Vim in, as (name, the command that runs a program
/// in it): the desktop's own first, then other common ones.
#[cfg(target_os = "linux")]
fn default_terminal() -> Option<(&'static str, &'static str)> {
    // Each takes the program to run as separate words after this prefix.
    const TERMINALS: [(&str, &str, &str); 10] = [
        ("xfce4-terminal", "Xfce Terminal", "xfce4-terminal -x"),
        ("gnome-terminal", "GNOME Terminal", "gnome-terminal --"),
        ("konsole", "Konsole", "konsole -e"),
        ("mate-terminal", "MATE Terminal", "mate-terminal -x"),
        ("terminator", "Terminator", "terminator -x"),
        ("kitty", "kitty", "kitty"),
        ("alacritty", "Alacritty", "alacritty -e"),
        ("wezterm", "WezTerm", "wezterm start --"),
        ("foot", "foot", "foot"),
        ("xterm", "xterm", "xterm -e"),
    ];
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default().to_lowercase();
    let preferred = if desktop.contains("xfce") {
        Some("xfce4-terminal")
    } else if desktop.contains("kde") {
        Some("konsole")
    } else if desktop.contains("mate") {
        Some("mate-terminal")
    } else if desktop.contains("gnome") || desktop.contains("cinnamon") || desktop.contains("unity") {
        Some("gnome-terminal")
    } else {
        None
    };
    let chosen = std::env::var("TERMINAL").ok();
    let found = |bin: &str| which(bin).is_some();
    TERMINALS
        .iter()
        .find(|(bin, ..)| chosen.as_deref() == Some(*bin) && found(bin))
        .or_else(|| TERMINALS.iter().find(|(bin, ..)| preferred == Some(*bin) && found(bin)))
        .or_else(|| TERMINALS.iter().find(|(bin, ..)| found(bin)))
        .map(|(_, name, prefix)| (*name, *prefix))
}

#[cfg(target_os = "macos")]
fn platform_suggestions(out: &mut Vec<Suggestion>) {
    if which("mvim").is_some() {
        suggest(out, "MacVim", "mvim %s");
    } else if app_exists("MacVim") {
        suggest(out, "MacVim", "open -a MacVim %s");
    }
    let apps = [
        ("Visual Studio Code", "Visual Studio Code"),
        ("VSCodium", "VSCodium"),
        ("Sublime Text", "Sublime Text"),
        ("Zed", "Zed"),
        ("Typora", "Typora"),
        ("MarkText", "MarkText"),
        ("BBEdit", "BBEdit"),
        ("CotEditor", "CotEditor"),
        ("Nova", "Nova"),
        ("Emacs", "Emacs"),
    ];
    for (app, label) in apps {
        if app_exists(app) {
            suggest(out, label, format!("open -a \"{app}\" %s"));
        }
    }
    suggest(out, "TextEdit", "open -a TextEdit %s");
    suggest(out, "The default text editor", "open -t %s");
}

#[cfg(target_os = "macos")]
fn app_exists(name: &str) -> bool {
    let file = format!("{name}.app");
    let home = dirs::home_dir().map(|h| h.join("Applications").join(&file));
    Path::new("/Applications").join(&file).exists() || home.is_some_and(|p| p.exists())
}

#[cfg(target_os = "windows")]
fn platform_suggestions(out: &mut Vec<Suggestion>) {
    let quoted = |p: &Path| format!("\"{}\" %s", p.display());
    if let Some(gvim) = which("gvim").or_else(|| find_vim("gvim.exe")) {
        suggest(out, "GVim", quoted(&gvim));
    }
    if let Some(wt) = which("wt")
        && let Some(vim) = which("vim").or_else(|| find_vim("vim.exe"))
    {
        suggest(out, "Vim in Windows Terminal", format!("\"{}\" \"{}\" %s", wt.display(), vim.display()));
    }
    let env = |k: &str| std::env::var_os(k).map(PathBuf::from);
    let program_files =
        [env("ProgramFiles"), env("ProgramFiles(x86)"), env("LOCALAPPDATA").map(|p| p.join("Programs"))];
    let in_programs = |rel: &str| program_files.iter().flatten().map(|d| d.join(rel)).find(|p| p.is_file());
    let apps: [(&str, &str, &str); 7] = [
        ("Visual Studio Code", "code", "Microsoft VS Code\\Code.exe"),
        ("VSCodium", "codium", "VSCodium\\VSCodium.exe"),
        ("Notepad++", "notepad++", "Notepad++\\notepad++.exe"),
        ("Sublime Text", "subl", "Sublime Text\\sublime_text.exe"),
        ("Typora", "typora", "Typora\\Typora.exe"),
        ("MarkText", "marktext", "MarkText\\MarkText.exe"),
        ("Zed", "zed", "Zed\\zed.exe"),
    ];
    for (label, bin, rel) in apps {
        if let Some(path) = in_programs(rel).or_else(|| which(bin)) {
            suggest(out, label, quoted(&path));
        }
    }
    suggest(out, "Notepad", "notepad.exe %s");
    suggest(out, "The system's default app for .md", "explorer.exe %s");
}

/// A Vim from the official installer, which is not always on PATH.
#[cfg(target_os = "windows")]
fn find_vim(exe: &str) -> Option<PathBuf> {
    for root in ["ProgramFiles", "ProgramFiles(x86)"] {
        let dir = PathBuf::from(std::env::var_os(root)?).join("Vim");
        let mut versions: Vec<PathBuf> = std::fs::read_dir(&dir).ok()?.flatten().map(|e| e.path()).collect();
        versions.sort();
        if let Some(p) = versions.iter().rev().map(|v| v.join(exe)).find(|p| p.is_file()) {
            return Some(p);
        }
    }
    None
}

/// Finds a program on PATH (with Windows' PATHEXT extensions).
pub fn which(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    let exts: Vec<OsString> = if cfg!(windows) && Path::new(name).extension().is_none() {
        std::env::var("PATHEXT")
            .unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into())
            .split(';')
            .filter(|e| !e.is_empty())
            .map(OsString::from)
            .collect()
    } else {
        vec![OsString::new()]
    };
    std::env::split_paths(&path).find_map(|dir| {
        exts.iter().find_map(|ext| {
            let mut file = dir.join(name).into_os_string();
            file.push(ext);
            let file = PathBuf::from(file);
            is_executable(&file).then_some(file)
        })
    })
}

#[cfg(unix)]
fn is_executable(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    p.metadata().is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn is_executable(p: &Path) -> bool {
    p.is_file()
}

/// Splits a command line into words.
pub fn split(line: &str) -> Result<Vec<String>, String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut in_word = false;
    let mut quote: Option<char> = None;
    for c in line.chars() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => word.push(c),
            None if c == '"' || c == '\'' => {
                quote = Some(c);
                in_word = true;
            }
            None if c.is_whitespace() => {
                if in_word {
                    words.push(std::mem::take(&mut word));
                    in_word = false;
                }
            }
            None => {
                word.push(c);
                in_word = true;
            }
        }
    }
    if let Some(q) = quote {
        return Err(format!("a {q} quote is not closed"));
    }
    if in_word {
        words.push(word);
    }
    Ok(words)
}

/// The program and arguments that open `path` with the command line `line`.
pub fn command_words(line: &str, path: &Path) -> Result<Vec<String>, String> {
    let mut words = split(line)?;
    if words.is_empty() {
        return Err("the command is empty".into());
    }
    let path = path.to_string_lossy();
    if words.iter().any(|w| w.contains("%s")) {
        for w in &mut words {
            *w = w.replace("%s", &path);
        }
    } else {
        words.push(path.into_owned());
    }
    Ok(words)
}

/// Starts the editor on `path` and leaves it running.
pub fn launch(line: &str, path: &Path) -> Result<(), String> {
    let words = command_words(line, path)?;
    // Resolve the program as Windows would not on its own (code -> code.cmd).
    let program = which(&words[0]).unwrap_or_else(|| PathBuf::from(&words[0]));
    let mut cmd = Command::new(&program);
    cmd.args(&words[1..]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    if let Some(dir) = path.parent() {
        cmd.current_dir(dir);
    }
    let mut child = cmd.spawn().map_err(|e| format!("cannot run {}: {e}", words[0]))?;
    // Reap it when it exits, so it does not linger as a zombie.
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_like_a_simple_shell() {
        assert_eq!(split("gvim  -f %s").unwrap(), ["gvim", "-f", "%s"]);
        assert_eq!(split(r#""C:\Program Files\App\app.exe" %s"#).unwrap(), [r"C:\Program Files\App\app.exe", "%s"]);
        assert_eq!(split("open -a 'Sublime Text' %s").unwrap(), ["open", "-a", "Sublime Text", "%s"]);
        assert_eq!(split(r#"a "" b"#).unwrap(), ["a", "", "b"]);
        assert!(split("vim \"oops").is_err());
    }

    #[test]
    fn substitutes_the_path() {
        let p = Path::new("/my notes/a.md");
        assert_eq!(command_words("xterm -e vim %s", p).unwrap(), ["xterm", "-e", "vim", "/my notes/a.md"]);
        assert_eq!(command_words("ed +%s", p).unwrap(), ["ed", "+/my notes/a.md"]);
        assert_eq!(command_words("gedit", p).unwrap(), ["gedit", "/my notes/a.md"]);
        assert!(command_words("   ", p).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn finds_programs_on_path() {
        assert!(which("sh").is_some());
        assert!(which("no-such-program-doqup").is_none());
    }

    #[cfg(unix)]
    #[test]
    fn launches_the_command() {
        let dir = std::env::temp_dir().join(format!("doqup-editor-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let doc = dir.join("a b.md");
        let out = dir.join("out");
        let line = format!("sh -c 'echo \"$0\" > \"$1\"' %s '{}'", out.display());
        launch(&line, &doc).unwrap();
        for _ in 0..100 {
            if std::fs::read_to_string(&out).is_ok_and(|s| !s.is_empty()) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let got = std::fs::read_to_string(&out).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(got.contains("a b.md"), "{got}");
    }
}
