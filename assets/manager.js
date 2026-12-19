// The Bookmark Manager window. Rust owns the bookmarks: every change is sent
// to it, and it answers with the whole list again (manager.setState).

(function () {
  'use strict';

  const send = (msg) => { if (window.ipc) window.ipc.postMessage(JSON.stringify(msg)); };
  const $ = (id) => document.getElementById(id);
  // Appends the children that are there (not null).
  const add = (parent, ...children) => parent.append(...children.filter((c) => c != null));
  const el = (tag, props, ...children) => {
    const e = document.createElement(tag);
    Object.assign(e, props || {});
    e.append(...children.filter((c) => c != null));
    return e;
  };

  let state = { items: [], folders: [], missing: 0, error: null };
  let selected = null;
  const collapsed = new Set();
  // Each bookmark's headings, once read: an array, or null if unreadable;
  // PENDING while being read.
  const outlines = new Map();
  const PENDING = 'pending';
  // The rows on show, in order: { item, depth, parent }.
  let rows = [];

  const FOLDER_ICON = '<svg class="icon" viewBox="0 0 16 16" aria-hidden="true"><path fill="currentColor" ' +
    'd="M1.75 2A1.75 1.75 0 0 0 0 3.75v8.5C0 13.22.78 14 1.75 14h12.5A1.75 1.75 0 0 0 16 12.25v-6.5A1.75 1.75 0 0 0 ' +
    '14.25 4H7.5a.25.25 0 0 1-.2-.1l-.9-1.2A1.75 1.75 0 0 0 5 2H1.75Z"/></svg>';

  // Looks an entry up: { item, parent (folder id or null) }.
  function find(id, items = state.items, parent = null) {
    for (const item of items) {
      if (item.id === id) return { item, parent };
      if (item.kind === 'folder') {
        const found = find(id, item.items, item.id);
        if (found) return found;
      }
    }
    return null;
  }

  function contains(folder, id) {
    return folder.kind === 'folder' && folder.items.some((i) => i.id === id || contains(i, id));
  }

  function countBookmarks(folder) {
    return folder.items.reduce((n, i) => n + (i.kind === 'folder' ? countBookmarks(i) : 1), 0);
  }

  // ---- Status line and confirmation -------------------------------------

  let statusTimer = null;
  function message(text, error) {
    const status = $('status');
    status.textContent = text;
    status.classList.toggle('error', !!error);
    clearTimeout(statusTimer);
    statusTimer = setTimeout(() => { status.textContent = ''; }, error ? 10000 : 5000);
  }

  function confirmThen(text, yes, action) {
    $('confirm-text').textContent = text;
    $('confirm-yes').textContent = yes;
    $('confirm').hidden = false;
    $('confirm-no').focus();
    const done = (ok) => {
      $('confirm').hidden = true;
      $('confirm-yes').onclick = $('confirm-no').onclick = null;
      if (ok) action();
    };
    $('confirm-yes').onclick = () => done(true);
    $('confirm-no').onclick = () => done(false);
  }

  // ---- State ------------------------------------------------------------

  function setState(next) {
    state = next;
    if (next.select != null) selected = next.select;
    if (selected != null && !find(selected)) selected = null;
    // Documents may have changed: read their headings again when needed.
    outlines.clear();
    $('error').hidden = !next.error;
    $('error').textContent = next.error || '';
    for (const b of document.querySelectorAll('#bar button')) b.disabled = !!next.error;
    $('delete-missing').disabled = !!next.error || next.missing === 0;
    $('delete-missing').title = next.missing
      ? (next.missing === 1 ? 'Delete the 1 bookmark to a missing file'
        : `Delete the ${next.missing} bookmarks to missing files`)
      : 'No bookmarks are to missing files';
    renderTree();
    renderDetails(next.select != null);
    if (next.select != null) {
      scrollToSelected();
      if (next.rename) {
        const name = $('folder-name');
        if (name) { name.focus(); name.select(); }
      }
    }
    fillFolders($('add-folder'), $('add-folder').value === '' ? null : Number($('add-folder').value));
  }

  function setOutline(id, headings) {
    outlines.set(id, headings);
    if (selected === id && !$('details').contains(document.activeElement)) renderDetails(true);
  }

  function setAddPath(path) {
    $('add-path').value = path;
    $('add-path').focus();
  }

  function setTheme(dark) {
    document.documentElement.dataset.theme = dark ? 'dark' : 'light';
  }

  // ---- Tree -------------------------------------------------------------

  function renderTree() {
    const tree = $('tree');
    tree.replaceChildren();
    rows = [];
    const addRows = (items, depth, parent) => {
      for (const item of items) {
        rows.push({ item, depth, parent });
        tree.append(rowFor(item, depth));
        if (item.kind !== 'folder' || collapsed.has(item.id)) continue;
        if (item.items.length) {
          addRows(item.items, depth + 1, item.id);
        } else {
          const empty = el('div', { className: 'row placeholder', textContent: 'Empty' });
          empty.style.paddingLeft = 8 + (depth + 1) * 20 + 22 + 'px';
          tree.append(empty);
        }
      }
    };
    addRows(state.items, 0, null);
    if (!rows.length && !state.error) {
      tree.append(el('p', { className: 'empty', textContent:
        'No bookmarks yet. Add one here with Add Bookmark, or in the main window with Bookmarks → Add.' }));
    }
  }

  function rowFor(item, depth) {
    const row = el('div', { className: `row ${item.kind}` });
    row.dataset.id = item.id;
    row.setAttribute('role', 'treeitem');
    row.style.paddingLeft = 8 + depth * 20 + 'px';
    if (item.id === selected) row.classList.add('selected');
    if (item.kind === 'folder') {
      const open = !collapsed.has(item.id);
      row.setAttribute('aria-expanded', String(open));
      const toggle = el('button', { className: 'toggle', type: 'button', textContent: open ? '▼' : '▶',
        title: open ? 'Close the folder' : 'Open the folder', tabIndex: -1 });
      toggle.addEventListener('click', () => { setCollapsed(item.id, open); });
      const icon = el('span');
      icon.innerHTML = FOLDER_ICON;
      const n = countBookmarks(item);
      add(row, toggle, icon.firstChild, el('span', { className: 'name', textContent: item.name }),
        el('span', { className: 'count', textContent: `${n}` , title: `${n} bookmark${n === 1 ? '' : 's'}` }));
    } else {
      const track = el('input', { type: 'checkbox', checked: item.track, tabIndex: -1,
        title: 'Track: keep this bookmark up to date as you read' });
      track.addEventListener('change', () => send({ cmd: 'track', id: item.id, on: track.checked }));
      row.title = item.path;
      row.classList.toggle('missing', item.missing);
      add(row, track, el('span', { className: 'name', textContent: item.label }),
        item.missing ? el('span', { className: 'badge missing', textContent: 'missing',
          title: 'There is no file at this path' }) : null,
        item.inUse ? el('span', { className: 'badge in-use', textContent: 'in use',
          title: 'The main window is keeping this bookmark up to date' }) : null);
    }
    return row;
  }

  function setCollapsed(id, closed) {
    if (closed) collapsed.add(id); else collapsed.delete(id);
    // A selection inside a closed folder moves to the folder.
    if (closed && selected != null) {
      const f = find(id);
      if (f && contains(f.item, selected)) selected = id;
    }
    renderTree();
    renderDetails(false);
  }

  function select(id) {
    if (selected === id) return;
    selected = id;
    for (const r of document.querySelectorAll('#tree .row.selected')) r.classList.remove('selected');
    const row = rowElement(id);
    if (row) row.classList.add('selected');
    renderDetails(true);
    scrollToSelected();
  }

  function rowElement(id) {
    return document.querySelector(`#tree .row[data-id="${id}"]`);
  }

  function scrollToSelected() {
    const row = selected != null && rowElement(selected);
    if (row) row.scrollIntoView({ block: 'nearest' });
  }

  function move(id, target, place) {
    send({ cmd: 'move', id, target, place });
  }

  // ---- Dragging: a row onto another (before, after, or into a folder) ---

  let drag = null;

  function onTreeMouseDown(e) {
    const row = e.target.closest('.row[data-id]');
    if (!row || e.button !== 0 || e.target.closest('input, button')) return;
    $('tree').focus();
    select(Number(row.dataset.id));
    drag = { id: Number(row.dataset.id), x: e.clientX, y: e.clientY, active: false, drop: null };
    e.preventDefault();
  }

  function clearDropMarks() {
    for (const r of document.querySelectorAll('.drop-before, .drop-after, .drop-into')) {
      r.classList.remove('drop-before', 'drop-after', 'drop-into');
    }
    $('tree').classList.remove('drop-end');
  }

  // Where a drop at this point would put the dragged entry.
  function dropAt(x, y) {
    const tree = $('tree');
    const box = tree.getBoundingClientRect();
    if (x < box.left || x > box.right || y < box.top || y > box.bottom) return null;
    const hit = document.elementFromPoint(x, y);
    const row = hit && hit.closest('.row[data-id]');
    const dragged = find(drag.id).item;
    if (!row) {
      // Below the last row: the end of the list.
      const last = tree.querySelector('.row:last-of-type');
      return !last || y > last.getBoundingClientRect().bottom ? { target: null, place: 'into', mark: tree } : null;
    }
    const id = Number(row.dataset.id);
    if (id === drag.id || contains(dragged, id)) return null;
    const target = find(id).item;
    const r = row.getBoundingClientRect();
    const f = (y - r.top) / r.height;
    if (target.kind === 'folder') {
      if (f < 0.25) return { target: id, place: 'before', mark: row, cls: 'drop-before' };
      if (f <= 0.75) return { target: id, place: 'into', mark: row, cls: 'drop-into' };
      // Below an open folder: first inside it.
      const first = !collapsed.has(id) && target.items[0];
      if (first && first.id !== drag.id) return { target: first.id, place: 'before', mark: row, cls: 'drop-after' };
      return { target: id, place: 'after', mark: row, cls: 'drop-after' };
    }
    return f < 0.5
      ? { target: id, place: 'before', mark: row, cls: 'drop-before' }
      : { target: id, place: 'after', mark: row, cls: 'drop-after' };
  }

  function onMouseMove(e) {
    if (!drag) return;
    if (!drag.active) {
      if (Math.hypot(e.clientX - drag.x, e.clientY - drag.y) < 5) return;
      drag.active = true;
      document.body.classList.add('dragging');
      const row = rowElement(drag.id);
      if (row) row.classList.add('drag-source');
    }
    clearDropMarks();
    drag.drop = dropAt(e.clientX, e.clientY);
    if (drag.drop) {
      if (drag.drop.target === null) $('tree').classList.add('drop-end');
      else drag.drop.mark.classList.add(drag.drop.cls);
    }
    // Near the top or bottom edge, scroll the list.
    const box = $('tree').getBoundingClientRect();
    if (e.clientY < box.top + 24) $('tree').scrollTop -= 12;
    else if (e.clientY > box.bottom - 24) $('tree').scrollTop += 12;
  }

  function onMouseUp() {
    if (!drag) return;
    const { active, drop, id } = drag;
    drag = null;
    document.body.classList.remove('dragging');
    const row = rowElement(id);
    if (row) row.classList.remove('drag-source');
    clearDropMarks();
    if (active && drop) move(id, drop.target, drop.place);
  }

  // ---- Keyboard ---------------------------------------------------------

  function onTreeKey(e) {
    const i = rows.findIndex((r) => r.item.id === selected);
    const cur = rows[i];
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      const down = e.key === 'ArrowDown';
      if (!cur) { if (rows.length) select(rows[down ? 0 : rows.length - 1].item.id); return; }
      if (!e.altKey) {
        const next = rows[i + (down ? 1 : -1)];
        if (next) select(next.item.id);
        return;
      }
      // Alt: move the entry past its neighbour.
      if (!down) {
        const prev = rows[i - 1];
        if (prev) move(cur.item.id, prev.item.id, 'before');
        return;
      }
      let j = i + 1;
      while (rows[j] && contains(cur.item, rows[j].item.id)) j++;
      const next = rows[j];
      if (!next) return;
      const first = next.item.kind === 'folder' && !collapsed.has(next.item.id) && next.item.items[0];
      if (first) move(cur.item.id, first.id, 'before');
      else move(cur.item.id, next.item.id, 'after');
    } else if (!cur) {
      return;
    } else if (e.key === 'ArrowLeft' || e.key === 'ArrowRight') {
      e.preventDefault();
      const open = e.key === 'ArrowRight';
      if (cur.item.kind === 'folder' && collapsed.has(cur.item.id) === open) setCollapsed(cur.item.id, !open);
      else if (!open && cur.parent != null) select(cur.parent);
    } else if (e.key === 'Enter' && cur.item.kind === 'bookmark') {
      send({ cmd: 'open', id: cur.item.id });
    } else if (e.key === 'Delete') {
      e.preventDefault();
      deleteEntry(cur.item);
    } else if (e.key === ' ' && cur.item.kind === 'bookmark') {
      e.preventDefault();
      send({ cmd: 'track', id: cur.item.id, on: !cur.item.track });
    }
  }

  function deleteEntry(item) {
    if (item.kind === 'folder') {
      const n = countBookmarks(item);
      if (!n) return send({ cmd: 'delete', id: item.id });
      confirmThen(`Remove the folder “${item.name}”? Its ${n} bookmark${n === 1 ? '' : 's'} will stay, ` +
        'moved out of it.', 'Remove Folder', () => send({ cmd: 'delete', id: item.id }));
    } else {
      send({ cmd: 'delete', id: item.id });
    }
  }

  // ---- Details of the selected entry ------------------------------------

  // Fills a folder chooser: the top level and every folder, but not
  // `exclude` (a folder) or anything inside it.
  function fillFolders(selectEl, current, exclude) {
    selectEl.replaceChildren(el('option', { value: '', textContent: 'Top level' }));
    for (const f of state.folders) {
      if (exclude && (f.id === exclude.id || contains(exclude, f.id))) continue;
      selectEl.append(el('option', { value: String(f.id), textContent: f.path.join(' › ') }));
    }
    selectEl.value = current == null ? '' : String(current);
    if (selectEl.selectedIndex < 0) selectEl.value = '';
  }

  function ordinal(n) {
    const s = ['th', 'st', 'nd', 'rd'];
    const v = n % 100;
    return n + (s[(v - 20) % 10] || s[v] || s[0]);
  }

  // Where a position is, in words.
  function describe(pos, headings) {
    const heading = pos.heading && headings && headings.find((h) => h.id === pos.heading);
    let where;
    if (pos.heading && heading) {
      where = pos.after ? `${pos.after} block${pos.after === 1 ? '' : 's'} below the heading “${heading.text}”`
        : `at the heading “${heading.text}”`;
    } else if (pos.heading) {
      where = `below a heading the document no longer has (#${pos.heading})`;
    } else if (pos.block) {
      where = `${pos.block} block${pos.block === 1 ? '' : 's'} from the top`;
    } else {
      where = 'at the top';
    }
    const into = pos.offset > 0.05 && pos.offset < 1 ? `, ${Math.round(pos.offset * 100)}% of the way into it` : '';
    return (pos.exact ? 'Where you left it: ' : 'Set by hand: ') + where + into + '.';
  }

  function renderDetails(force) {
    const details = $('details');
    // Leave fields being edited alone.
    if (!force && details.contains(document.activeElement)) return;
    details.replaceChildren();
    const found = selected != null && find(selected);
    if (!found) {
      add(details, el('p', { className: 'help', textContent:
        'Select a bookmark or folder to change it. Drag entries to rearrange them; drop one onto a folder to put ' +
        'it inside, or above or below the folder\'s entries to take it out. The box beside a bookmark turns ' +
        'tracking on or off. Double-click a bookmark to open it.' }));
      return;
    }
    const { item, parent } = found;
    if (item.kind === 'folder') {
      const name = el('input', { type: 'text', id: 'folder-name', value: item.name, spellcheck: false });
      const commit = () => { if (name.value.trim() !== item.name) send({ cmd: 'rename', id: item.id, name: name.value }); };
      name.addEventListener('change', commit);
      name.addEventListener('keydown', (e) => { if (e.key === 'Enter') { commit(); $('tree').focus(); } });
      const where = el('select');
      fillFolders(where, parent, item);
      where.addEventListener('change', () => move(item.id, where.value === '' ? null : Number(where.value), 'into'));
      const remove = el('button', { type: 'button', className: 'danger', textContent: 'Remove Folder',
        title: 'Remove the folder; what it holds moves out of it' });
      remove.addEventListener('click', () => deleteEntry(item));
      const n = countBookmarks(item);
      add(details,
        el('h2', { textContent: 'Folder' }),
        el('p', { className: 'path', textContent: `${n} bookmark${n === 1 ? '' : 's'}` }),
        el('label', { className: 'field' }, 'Name', name),
        el('label', { className: 'field' }, 'In', where),
        el('div', { className: 'actions' }, remove));
      return;
    }

    const track = el('input', { type: 'checkbox', checked: item.track });
    track.addEventListener('change', () => send({ cmd: 'track', id: item.id, on: track.checked }));
    const where = el('select');
    fillFolders(where, parent);
    where.addEventListener('change', () => move(item.id, where.value === '' ? null : Number(where.value), 'into'));

    const position = el('fieldset', {}, el('legend', { textContent: 'Position' }));
    const headings = outlines.get(item.id);
    if (item.missing) {
      add(position, el('p', { className: 'hint', textContent: 'The file is missing, so its headings cannot be shown.' }));
    } else if (headings === undefined || headings === PENDING) {
      add(position, el('p', { className: 'hint', textContent: 'Reading the document…' }));
      if (headings === undefined) {
        outlines.set(item.id, PENDING);
        send({ cmd: 'outline', id: item.id });
      }
    } else if (headings === null) {
      add(position, el('p', { className: 'hint', textContent: 'The document could not be read.' }));
    } else {
      const pos = item.pos;
      const heading = el('select');
      heading.append(el('option', { value: '', textContent: 'Top of the document' }));
      for (const h of headings) {
        heading.append(el('option', { value: h.id, textContent: '\u00a0'.repeat(4 * (h.level - 1)) + h.text }));
      }
      heading.value = pos.heading && headings.some((h) => h.id === pos.heading) ? pos.heading : '';
      const startAfter = pos.heading ? pos.after : (pos.block || 0);
      const after = el('input', { type: 'number', min: '0', step: '1', value: String(startAfter) });
      if (pos.heading && heading.value === '') after.value = '0';
      const set = el('button', { type: 'button', textContent: 'Set Position', disabled: true,
        title: 'Open the bookmark here from now on' });
      const changed = () => {
        const n = Math.max(0, Math.floor(Number(after.value) || 0));
        set.disabled = heading.value === (pos.heading || '') && n === startAfter && pos.offset < 0.05;
      };
      heading.addEventListener('change', () => { after.value = '0'; changed(); });
      after.addEventListener('input', changed);
      changed();
      set.addEventListener('click', () => {
        const n = Math.max(0, Math.floor(Number(after.value) || 0));
        send({ cmd: 'position', id: item.id, heading: heading.value || null, after: n });
      });
      add(position,
        el('p', { className: 'where', textContent: describe(pos, headings) }),
        el('label', { className: 'field' }, 'Heading', heading),
        el('label', {}, 'then', after, 'blocks further down'),
        el('p', { className: 'hint', textContent:
          'A block is a paragraph, heading, list, table, quote or code block.' }),
        set);
    }

    const open = el('button', { type: 'button', textContent: 'Open', disabled: item.missing });
    open.addEventListener('click', () => send({ cmd: 'open', id: item.id }));
    const del = el('button', { type: 'button', className: 'danger', textContent: 'Delete Bookmark' });
    del.addEventListener('click', () => deleteEntry(item));
    add(details,
      el('h2', { textContent: item.label }),
      el('p', { className: 'path', textContent: item.path }),
      item.missing ? el('p', { className: 'warn', textContent: 'There is no file at this path.' }) : null,
      el('label', { className: 'field' }, track,
        item.inUse ? 'Track (in use: the main window keeps it up to date)' : 'Track: keep it up to date as you read'),
      el('label', { className: 'field' }, 'Folder', where),
      position,
      el('div', { className: 'actions' }, open, del));
  }

  // ---- Divider between the list and the details ---------------------------
  // The list's share of the width; Rust keeps it in the settings.
  const SPLIT = 0.55, MIN_TREE = 180, MIN_DETAILS = 260;
  let split = SPLIT;

  // The share `r`, kept where both panes have their least width.
  function clampSplit(r) {
    const w = document.querySelector('main').clientWidth;
    const lo = Math.max(0.1, MIN_TREE / w), hi = Math.min(0.9, 1 - MIN_DETAILS / w);
    return lo > hi ? r : Math.min(Math.max(r, lo), hi);
  }

  function setSplit(r, save) {
    split = Math.min(Math.max(r, 0.1), 0.9);
    $('tree').style.flexBasis = `${(split * 100).toFixed(2)}%`;
    $('split').setAttribute('aria-valuenow', String(Math.round(split * 100)));
    if (save) send({ cmd: 'split', ratio: split });
  }

  function initSplit() {
    const main = document.querySelector('main'), bar = $('split');
    const given = Number(main.dataset.split);
    setSplit(given > 0 && given < 1 ? given : SPLIT, false);
    bar.setAttribute('aria-valuemin', '10');
    bar.setAttribute('aria-valuemax', '90');
    let dragging = false;
    const at = (e) => {
      const box = main.getBoundingClientRect();
      return clampSplit((e.clientX - box.left) / box.width);
    };
    bar.addEventListener('pointerdown', (e) => {
      if (e.button !== 0) return;
      e.preventDefault();
      bar.focus();
      dragging = true;
      bar.setPointerCapture(e.pointerId);
      bar.classList.add('dragging');
      main.classList.add('resizing');
    });
    bar.addEventListener('pointermove', (e) => { if (dragging) setSplit(at(e), false); });
    const end = (e) => {
      if (!dragging) return;
      dragging = false;
      bar.classList.remove('dragging');
      main.classList.remove('resizing');
      setSplit(at(e), true);
    };
    bar.addEventListener('pointerup', end);
    bar.addEventListener('pointercancel', end);
    bar.addEventListener('dblclick', () => setSplit(clampSplit(SPLIT), true));
    bar.addEventListener('keydown', (e) => {
      const step = { ArrowLeft: -0.02, ArrowRight: 0.02 }[e.key];
      if (step === undefined) return;
      e.preventDefault();
      setSplit(clampSplit(split + step), true);
    });
  }

  // ---- Right-click menu ---------------------------------------------------
  // The web view's own menu (Back, Reload…) has no place here: a bookmark
  // gets a menu with Delete, and anything else nothing.

  // The row the menu is for, and its tooltip, which would cover the menu.
  let contextRow = null, contextTitle = '';

  function hideContext() {
    $('context').hidden = true;
    $('context-delete').onclick = null;
    if (contextRow) contextRow.title = contextTitle;
    contextRow = null;
  }

  function initContext() {
    const menu = $('context');
    document.addEventListener('contextmenu', (e) => {
      e.preventDefault();
      hideContext();
      // As for clicks below: the element at the pointer.
      const at = document.elementFromPoint(e.clientX, e.clientY) || e.target;
      const row = at.closest && at.closest('#tree .row.bookmark');
      if (!row || !$('confirm').hidden) return;
      const id = Number(row.dataset.id);
      const found = find(id);
      if (!found) return;
      select(id);
      const shown = rowElement(id);
      if (shown) { contextRow = shown; contextTitle = shown.title; shown.title = ''; }
      $('context-delete').onclick = () => { hideContext(); deleteEntry(found.item); };
      menu.hidden = false;
      // At the pointer, kept inside the window.
      const x = Math.min(e.clientX, window.innerWidth - menu.offsetWidth - 4);
      const y = Math.min(e.clientY, window.innerHeight - menu.offsetHeight - 4);
      menu.style.left = `${Math.max(0, x)}px`;
      menu.style.top = `${Math.max(0, y)}px`;
      $('context-delete').focus();
    });
    // By where the pointer is, not the event's target, which can still be
    // the element under the pointer before it last moved.
    const inside = (e, box) => {
      const r = box.getBoundingClientRect();
      return e.clientX >= r.left && e.clientX < r.right && e.clientY >= r.top && e.clientY < r.bottom;
    };
    document.addEventListener('pointerdown', (e) => {
      if (menu.hidden) return;
      if (!inside(e, menu)) return hideContext();
      e.preventDefault();
      e.stopPropagation();
    }, true);
    document.addEventListener('pointerup', (e) => {
      if (menu.hidden || e.button !== 0 || !inside(e, $('context-delete'))) return;
      e.preventDefault();
      e.stopPropagation();
      $('context-delete').click();
    }, true);
    document.addEventListener('keydown', (e) => {
      if (e.key === 'Escape' && !menu.hidden) { e.stopImmediatePropagation(); hideContext(); }
      // Reloading would leave the window blank, as the page is not a file.
      if (e.key === 'F5' || ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'r')) e.preventDefault();
    }, true);
    window.addEventListener('blur', hideContext);
    window.addEventListener('resize', hideContext);
    $('tree').addEventListener('scroll', hideContext);
  }

  // ---- Toolbar and the Add form -----------------------------------------

  // The folder that new entries go into: the selected folder, or the
  // selected bookmark's.
  function currentFolder() {
    const found = selected != null && find(selected);
    if (!found) return null;
    return found.item.kind === 'folder' ? found.item.id : found.parent;
  }

  function showAdd(show) {
    $('add').hidden = !show;
    if (show) {
      fillFolders($('add-folder'), currentFolder());
      $('add-path').focus();
    }
  }

  window.addEventListener('DOMContentLoaded', () => {
    $('tree').addEventListener('mousedown', onTreeMouseDown);
    $('tree').addEventListener('dblclick', (e) => {
      const row = e.target.closest('.row.bookmark');
      if (row && !e.target.closest('input, button')) send({ cmd: 'open', id: Number(row.dataset.id) });
    });
    $('tree').addEventListener('keydown', onTreeKey);
    document.addEventListener('mousemove', onMouseMove);
    document.addEventListener('mouseup', onMouseUp);
    window.addEventListener('blur', onMouseUp);
    $('add-open').addEventListener('click', () => showAdd($('add').hidden));
    $('add-cancel').addEventListener('click', () => showAdd(false));
    $('add-browse').addEventListener('click', () => send({ cmd: 'browse', path: $('add-path').value }));
    $('add').addEventListener('submit', (e) => {
      e.preventDefault();
      const folder = $('add-folder').value;
      send({ cmd: 'add', path: $('add-path').value, track: $('add-track').checked,
        folder: folder === '' ? null : Number(folder) });
    });
    $('new-folder').addEventListener('click', () => send({ cmd: 'new_folder', parent: currentFolder() }));
    $('delete-missing').addEventListener('click', () => {
      const n = state.missing;
      confirmThen(n === 1 ? 'Delete the 1 bookmark to a missing file?'
        : `Delete the ${n} bookmarks to missing files?`, 'Delete',
        () => send({ cmd: 'delete_missing' }));
    });
    document.addEventListener('keydown', (e) => {
      if (e.key !== 'Escape') return;
      if (!$('confirm').hidden) $('confirm-no').click();
      else if (!$('add').hidden) showAdd(false);
    });
    // Text can be selected in fields and paths only.
    document.addEventListener('selectstart', (e) => {
      if (!e.target.closest || !e.target.closest('input, .path, #error')) {
        if (!(e.target.parentElement && e.target.parentElement.closest('.path, #error'))) e.preventDefault();
      }
    });
    initSplit();
    initContext();
    send({ cmd: 'ready' });
  });

  // Called once the add succeeded.
  function added() {
    $('add-path').value = '';
    $('add-track').checked = false;
    showAdd(false);
  }

  window.manager = { setState, setOutline, setAddPath, setTheme, message, added };
})();
