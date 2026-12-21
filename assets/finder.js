// The page of the Find in Repo and Find in Directories window. Rust
// (finder.rs) runs each search and hands back the matching lines; choosing
// one asks Rust to open it.
(function () {
  'use strict';

  const send = (msg) => { if (window.ipc) window.ipc.postMessage(JSON.stringify(msg)); };
  const $ = (id) => document.getElementById(id);
  const el = (tag, props) => Object.assign(document.createElement(tag), props || {});

  // From Rust: the mode, the folder searched, and the last query.
  const init = /*{{STATE}}*/null || { mode: 'dirs', root: '', name: '', query: '' };
  // The query the listed results are for, which Open looks for again.
  let shownQuery = '';
  // The folder searched, as Rust last said.
  let root = '';

  function message(text, error) {
    $('status').textContent = text;
    $('status').classList.toggle('error', !!error);
  }

  // Where to search: `state` gives the mode, the folder and its name, and
  // maybe the query to put in the box. With `run`, searches there for what
  // is in the box; without, only shows the folder again (one was refused).
  function setRoot(state, run) {
    root = state.root;
    $('base').value = state.root;
    if (!run) return;
    const repo = state.mode === 'repo';
    const b = (text) => el('b', { textContent: text });
    let where;
    if (repo && state.top) {
      where = ['Searches the Markdown files of the git repository ', b(state.name), ', leaving out files git ignores.'];
    } else if (repo && state.repo) {
      where = ['Searches the Markdown files in ', b(state.name), ' and all its subfolders, part of the git repository ',
        b(state.repo), ', leaving out files git ignores.'];
    } else if (repo) {
      where = [b(state.name), ' is not in a git repository: searches all its Markdown files and subfolders, ' +
        'hidden folders aside.'];
    } else {
      where = ['Searches the Markdown files in ', b(state.name), ' and all its subfolders, hidden folders aside.'];
    }
    $('base-label').textContent = repo && state.top ? 'Repository' : 'Folder';
    $('where').replaceChildren(...where);
    $('query').placeholder = repo
      ? "Text to find in the repository's Markdown files"
      : 'Text to find in the Markdown files in this folder and its subfolders';
    document.title = `${repo ? 'Find in Repo' : 'Find in Directories'}: ${state.name}`;
    if (state.query !== undefined) $('query').value = state.query;
    // Results from elsewhere would mislead.
    $('results').replaceChildren();
    message('');
    focusQuery();
    if ($('query').value.trim()) search();
  }

  function chooseRoot() {
    const typed = $('base').value.trim();
    if (typed && typed !== root) send({ cmd: 'set_root', path: typed });
  }

  function focusQuery() {
    $('query').focus();
    $('query').select();
  }

  function search() {
    const query = $('query').value;
    if (!query.trim()) return;
    message('Searching…');
    send({ cmd: 'search', query });
    shownQuery = query;
  }

  // A line's text with its matches marked; `ranges` count UTF-16 units.
  function marked(text, ranges) {
    const out = [];
    let at = 0;
    for (const [a, b] of ranges) {
      if (a > at) out.push(text.slice(at, a));
      out.push(el('mark', { textContent: text.slice(a, b) }));
      at = b;
    }
    out.push(text.slice(at));
    return out;
  }

  function results(answer) {
    const list = $('results');
    list.replaceChildren();
    if (answer.empty) return message('');
    const r = answer.results;
    const s = (n, one, many) => `${n} ${n === 1 ? one : many}`;
    if (!r.files.length) {
      list.append(el('p', { className: 'empty', textContent: `No matches in ${s(r.searched, 'Markdown file', 'Markdown files')}.` }));
      return message('');
    }
    for (const file of r.files) {
      const head = el('div', { className: 'file', title: file.path });
      head.append(el('span', { textContent: file.rel }), el('span', { className: 'count', textContent: s(file.total, 'match', 'matches') }));
      list.append(head);
      for (const hit of file.hits) {
        const row = el('div', { className: 'hit', title: `${file.rel}, line ${hit.line}` });
        row.setAttribute('role', 'option');
        row.dataset.path = file.path;
        row.dataset.occurrence = hit.occurrence;
        const text = el('span', { className: 'text' });
        text.append(...marked(hit.text, hit.ranges));
        row.append(el('span', { className: 'no', textContent: hit.line }), text);
        list.append(row);
      }
    }
    let summary = `${s(r.matches, 'match', 'matches')} in ${s(r.files.length, 'file', 'files')}` +
      ` (${s(r.searched, 'Markdown file', 'Markdown files')} searched)`;
    if (r.truncated) summary += '; only the first 2000 lines are listed';
    message(summary + '. Click a line to open it.');
  }

  function rows() {
    return Array.from(document.querySelectorAll('#results .hit'));
  }

  function select(row) {
    for (const r of document.querySelectorAll('#results .hit.selected')) r.classList.remove('selected');
    if (!row) return;
    row.classList.add('selected');
    row.scrollIntoView({ block: 'nearest' });
  }

  function open(row) {
    select(row);
    send({ cmd: 'open', path: row.dataset.path, query: shownQuery, occurrence: Number(row.dataset.occurrence) });
  }

  function setTheme(dark) {
    document.documentElement.dataset.theme = dark ? 'dark' : 'light';
  }

  document.addEventListener('DOMContentLoaded', () => {
    $('query').value = init.query || '';
    $('bar').addEventListener('submit', (e) => { e.preventDefault(); search(); });
    $('base-bar').addEventListener('submit', (e) => { e.preventDefault(); chooseRoot(); });
    $('base').addEventListener('change', chooseRoot);
    $('base').addEventListener('keydown', (e) => {
      if (e.key === 'Escape') { $('base').value = root; focusQuery(); }
    });
    $('browse').addEventListener('click', () => send({ cmd: 'browse', path: $('base').value }));
    $('results').addEventListener('click', (e) => {
      const row = e.target.closest('.hit');
      if (row) open(row);
    });
    $('query').addEventListener('keydown', (e) => {
      if (e.key === 'ArrowDown' && rows().length) {
        e.preventDefault();
        $('results').focus();
        select(rows()[0]);
      }
    });
    $('results').addEventListener('keydown', (e) => {
      const all = rows();
      const at = all.findIndex((r) => r.classList.contains('selected'));
      if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
        e.preventDefault();
        const next = at + (e.key === 'ArrowDown' ? 1 : -1);
        if (next < 0) return focusQuery();
        select(all[Math.min(next, all.length - 1)]);
      } else if (e.key === 'Enter' && at >= 0) {
        e.preventDefault();
        open(all[at]);
      }
    });
    // The web view's own menu (Back, Reload…) and reloading have no place here.
    document.addEventListener('contextmenu', (e) => {
      if (!e.target.closest('input')) e.preventDefault();
    });
    document.addEventListener('keydown', (e) => {
      if (e.key === 'F5' || ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'r')) e.preventDefault();
    }, true);
    document.addEventListener('selectstart', (e) => {
      if (!(e.target.closest && e.target.closest('input'))) e.preventDefault();
    });
    setRoot(init, true);
  });

  window.finder = { results, message, setRoot, focusQuery, setTheme };
})();
