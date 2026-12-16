#!/usr/bin/env python3
"""Makes assets/languages.zip: GitHub's syntax highlighting, for doqup.

GitHub names and highlights languages with Linguist. This downloads a Linguist
release and packs its compiled TextMate grammars, a table of every language
name GitHub accepts after ``` (and which grammar it means), and the grammars'
licences. Where Linguist left out part of a grammar, it is put back from the
grammar's own repository. Needs PyYAML. Run from the repository root; afterwards run
`cargo test`, which loads every grammar.

    scripts/update-languages.py [VERSION]
"""

import io
import json
import plistlib
import re
import sys
import tarfile
import urllib.error
import urllib.request
import zipfile

import yaml

VERSION = sys.argv[1] if len(sys.argv) > 1 else "9.8.2"
OUT = "assets/languages.zip"

# Regexes that doqup's engine cannot parse, or that take it gigabytes to
# compile, as (text, replacement). Each must still occur in its grammar.
THRIFT_TYPE = r"(?:(?:map|set|list)\s*<(?:[^<>]|<(?:[^<>]|<[^<>]*>)*>)*>|[a-zA-Z_][\w.]*)"
# Verse: what may stand between a name and the `:` or `=` that defines it,
# with brackets nested three deep instead of without limit.
VERSE_CALL = (
    r"""((<#((?!#>).)*+#>)|[\s\^?]++|(&|->)\s*[A-Za-z_][A-Za-z0-9_]*+|->|'(\\.|[^'])*+'|"(\\.|[^"\\])*+"|<[A-Za-z0-9_]*+>"""
    r"""|[\[({](?:[^\[\](){}]|[\[({](?:[^\[\](){}]|[\[({][^\[\](){}]*+[\])}])*+[\])}])*+[\])}])*+"""
)
FIXES = {
    "source.koka": [(r"([^]\s+)?", r"([^\]\s]+)?")],
    "source.pcb.sexp": [(r"[\0-\x7F]", r"[\x00-\x7F]")],
    "source.postscript": [(r"[\0-\x08", r"[\x00-\x08")],
    "source.torrc": [(r"[^\s#\0\\]", r"[^\s#\x00\\]"), (r"\n#\0]", r"\n#\x00]"), (r"[^\s\0#]", r"[^\s\x00#]")],
    "text.html.statamic": [(r"([^\4]*?)", r"""([^'"]*?)""")],
    "source.abl": [("{1,256}", "+")],
    "source.css.less": [(r"-[\w-&&[^A-Z]]+", r"-[a-z0-9_\-]+")],
    "source.objectscript_class": [(r"(\XData", "(XData"), (r"(\Include", "(Include")],
    "source.pawn": [("(?'parens'", "(?<parens>")],
    "text.bbcode": [(r"(?=\[/url)?", "(?:)")],
    "source.thrift": [(r"\g<ft>", THRIFT_TYPE)],
    "source.verse": [
        (re.compile(r"""\(\(\?<Call>.*?\*\+\[\\\]\)\}\]\)\)\*\+"""), VERSE_CALL),
        (re.compile(r"^<\(\?!\[=#>\]\)\(\?<Call>.*$", re.S), r"""<(?![=#>])(?:[^<>()\[\]{};"'=]|<[^<>]*>|[\[({][^\[\](){}]*[\])}])*+>"""),
    ],
}

# Extensions whose languages tie, where the alphabet would choose badly.
TIES = {"txt": "Text", "s": "Assembly", "cls": "TeX"}


def fetch(url):
    print("fetching", url)
    with urllib.request.urlopen(url) as r:
        return r.read()


def grammars():
    """Scope name -> grammar, from the gem (the source has only submodules)."""
    out = {}
    gem = tarfile.open(fileobj=io.BytesIO(fetch(f"https://rubygems.org/downloads/github-linguist-{VERSION}.gem")))
    data = tarfile.open(fileobj=gem.extractfile("data.tar.gz"))
    for member in data:
        if re.fullmatch(r"grammars/.+\.json", member.name):
            grammar = json.load(data.extractfile(member))
            # The engine finds a grammar by its name; make that the scope.
            grammar["name"] = grammar["scopeName"]
            out[grammar["scopeName"]] = grammar
    return out


def fix(scope, grammar):
    used = set()

    def walk(node):
        if isinstance(node, list):
            return [walk(n) for n in node]
        if not isinstance(node, dict):
            return node
        for key in node:
            if key in ("match", "begin", "end", "while") and isinstance(node[key], str):
                for i, (old, new) in enumerate(FIXES[scope]):
                    before = node[key]
                    node[key] = old.sub(lambda _: new, before) if isinstance(old, re.Pattern) else before.replace(old, new)
                    if node[key] != before:
                        used.add(i)
            else:
                node[key] = walk(node[key])
        return node

    walk(grammar)
    for i, (old, _) in enumerate(FIXES[scope]):
        if i not in used:
            sys.exit(f"{scope}: {old!r} no longer occurs; check whether the fix is still needed")


def rules(grammar):
    """Every rule of a grammar, as (path, rule)."""
    todo = [((), grammar)]
    while todo:
        path, rule = todo.pop()
        if not isinstance(rule, dict):
            continue
        yield path, rule
        patterns = rule.get("patterns")
        if isinstance(patterns, list):
            todo += [((*path, "patterns", i), r) for i, r in enumerate(patterns)]
        for key in ("repository", "captures", "beginCaptures", "endCaptures", "whileCaptures"):
            if isinstance(rule.get(key), dict):
                todo += [((*path, key, str(k)), r) for k, r in rule[key].items()]


def missing_regexes(rule):
    """Linguist drops regexes its own engine cannot compile, leaving half a rule."""
    closes = "end" in rule or "while" in rule
    if "begin" in rule:
        return () if closes else ("end", "while")
    if closes or rule.keys() & {"beginCaptures", "endCaptures"}:
        return ("begin",) if closes else ("begin", "end", "while")
    return ("match",) if "captures" in rule and "match" not in rule else ()


def read_grammar(name, data):
    if name.endswith((".json", ".tmLanguage", ".plist", ".tmlanguage")):
        return json.loads(data) if data.lstrip()[:1] == b"{" else plistlib.loads(data)
    if name.lower().endswith((".yml", ".yaml", ".yaml-tmlanguage")):
        return yaml.safe_load(data)
    return None


def original(scope, dep):
    """The grammar as its authors wrote it, at the commit Linguist uses."""
    repo = re.sub(r"(\.git)?/?$", "", dep["url"]).replace("http://", "https://")
    try:
        files = tarfile.open(fileobj=io.BytesIO(fetch(f"{repo}/archive/{dep['version']}.tar.gz")))
    except (urllib.error.URLError, tarfile.ReadError) as e:
        print(f"  {scope}: {e}")
        return None
    for member in files:
        if member.isfile() and scope.encode() in (data := files.extractfile(member).read()):
            try:
                grammar = read_grammar(member.name, data)
            except Exception:
                continue
            if isinstance(grammar, dict) and grammar.get("scopeName") == scope and "patterns" in grammar:
                return grammar
    return None


def complete(scope, grammar, dep):
    """Puts back the regexes Linguist dropped, and disables rules still without a start."""
    holes = [(path, rule) for path, rule in rules(grammar) if missing_regexes(rule)]
    if not holes:
        return
    source = original(scope, dep) if dep and "url" in dep else None
    source_rules = dict(rules(source)) if source else {}
    restored = disabled = 0
    for path, rule in holes:
        theirs = source_rules.get(path, {})
        # The same place must hold the same rule.
        if all(theirs.get(k, rule.get(k)) == rule.get(k) for k in ("name", "contentName")):
            for key in missing_regexes(rule):
                if isinstance(theirs.get(key), str):
                    rule[key] = theirs[key]
                    restored += 1
        if ("end" in rule or "while" in rule) and "begin" not in rule:
            rule.clear()
            rule["match"] = "(?!)"
            disabled += 1
    print(f"  {scope}: {len(holes)} incomplete rules, {restored} restored, {disabled} disabled")


def strip_comments(regex):
    """Drops the comments of a (?x) regex: the engine mistakes brackets in them for groups."""
    if not re.match(r"\s*\(\?[im]*x[im]*[:)]", regex) or "#" not in regex:
        return regex
    out, i, depth = [], 0, 0
    while i < len(regex):
        c = regex[i]
        if c == "\\":
            out.append(regex[i : i + 2])
            i += 2
            continue
        if c == "[":
            # A `]` that comes first in a class is literal.
            opening = re.match(r"\[\^?\]?", regex[i:])[0]
            out.append(opening)
            i += len(opening)
            depth += 1
            continue
        if c == "]" and depth:
            depth -= 1
        elif c == "#" and not depth and regex[i - 2 : i] != "(?":
            while i < len(regex) and regex[i] != "\n":
                i += 1
            continue
        out.append(c)
        i += 1
    return "".join(out)


def strip_all_comments(node):
    for value in node if isinstance(node, list) else node.values() if isinstance(node, dict) else []:
        strip_all_comments(value)
    if isinstance(node, dict):
        for key in ("match", "begin", "end", "while"):
            if isinstance(node.get(key), str):
                node[key] = strip_comments(node[key])


def includes(grammar):
    """Scopes of the other grammars this one refers to."""
    found = set()

    def walk(node):
        if isinstance(node, list):
            for n in node:
                walk(n)
        elif isinstance(node, dict):
            ref = node.get("include")
            if isinstance(ref, str) and ref[:1] not in "#$":
                found.add(ref.split("#")[0])
            for n in node.values():
                walk(n)

    walk(grammar)
    return found


def language_table(languages, popular, known):
    """What may follow ``` (lowercase) -> scope."""
    names, others = {}, {}
    for name, lang in languages.items():
        scope = lang["tm_scope"] if lang["tm_scope"] in known else None
        for n in [name, re.sub(r"\s", "-", name), lang.get("fs_name", name), *lang.get("aliases", [])]:
            names[n.lower()] = scope
        if not scope:
            continue
        # GitHub goes by names only. doqup also takes file extensions, file
        # names and interpreters (```cs, ```h). Several languages can share
        # one: prefer GitHub's popular ones, then the one it is the main
        # extension of.
        exts = lang.get("extensions", [])
        for i, n in enumerate([*exts, *lang.get("filenames", []), *lang.get("interpreters", [])]):
            rank = (name not in popular, i > 0 or not exts, name)
            others.setdefault(n.lstrip(".").lower(), []).append((rank, scope))
    for n, options in others.items():
        rank, scope = min(options)
        if n in TIES:
            scope = languages[TIES[n]]["tm_scope"]
        # A name whose language GitHub does not highlight stays plain, unless
        # a popular language uses it too (```m: "M", but also Objective-C).
        if n not in names or (names[n] is None and not rank[0]):
            names[n] = scope
    return {n: s for n, s in sorted(names.items()) if s in known}


def main():
    source = tarfile.open(
        fileobj=io.BytesIO(fetch(f"https://github.com/github-linguist/linguist/archive/refs/tags/v{VERSION}.tar.gz"))
    )
    root = source.getnames()[0].split("/")[0]
    read = lambda path: source.extractfile(f"{root}/{path}").read().decode()
    languages = yaml.safe_load(read("lib/linguist/languages.yml"))
    popular = set(yaml.safe_load(read("lib/linguist/popular.yml")))

    all_grammars = grammars()
    deps = {}
    for member in source.getmembers():
        if re.fullmatch(r".+/vendor/licenses/git_submodule/.+\.yml", member.name):
            dep = yaml.safe_load(source.extractfile(member))
            deps[dep["name"]] = dep
    urls = dict(re.findall(r"path = vendor/grammars/(\S+)\s+url = (\S+)", read(".gitmodules")))
    for name, url in urls.items():
        if name in deps:
            deps[name]["url"] = url
    for path, scopes in yaml.safe_load(read("grammars.yml")).items():
        for scope in scopes:
            if scope in all_grammars:
                complete(scope, all_grammars[scope], deps.get(path.split("/")[-1]))
    for scope in FIXES:
        fix(scope, all_grammars[scope])
    for grammar in all_grammars.values():
        strip_all_comments(grammar)

    # Keep the grammars languages use, and those they include in turn.
    table = language_table(languages, popular, all_grammars)
    needed, todo = {}, sorted(set(table.values()))
    while todo:
        scope = todo.pop()
        if scope not in needed and scope in all_grammars:
            needed[scope] = sorted(includes(all_grammars[scope]) & all_grammars.keys() - {scope})
            todo += needed[scope]

    licences = [f"The grammars here come from GitHub Linguist {VERSION}, itself under this licence:\n\n" + read("LICENSE")]
    for name, dep in sorted(deps.items()):
        texts = [x if isinstance(x, str) else x["text"] for x in dep["licenses"] + dep.get("notices", [])]
        licences.append("\n\n".join([f"{name}\n{dep.get('homepage', '')}\nLicence: {dep['license']}", *texts]))

    with zipfile.ZipFile(OUT, "w") as z:

        def add(name, text):
            # A fixed date keeps the file the same from run to run.
            z.writestr(zipfile.ZipInfo(name, (2000, 1, 1, 0, 0, 0)), text, zipfile.ZIP_DEFLATED, 9)

        compact = lambda value: json.dumps(value, ensure_ascii=False, separators=(",", ":"))
        add("LICENSES.txt", ("\n\n" + "=" * 72 + "\n\n").join(licences))
        add("languages.json", compact({"names": table, "includes": dict(sorted(needed.items()))}))
        for scope in sorted(needed):
            add(f"grammars/{scope}.json", compact(all_grammars[scope]))

    without = sorted(n for n, lang in languages.items() if lang["tm_scope"] not in needed)
    print(f"{OUT}: {len(languages) - len(without)} languages, {len(table)} names, {len(needed)} grammars")
    print("without a grammar on GitHub:", ", ".join(without))


main()
