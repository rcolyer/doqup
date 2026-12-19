// doqup page script. Rust pushes rendered HTML in with doqup.setContent();
// the page typesets math and reports back over window.ipc.

window.MathJax = {
  tex: {
    packages: { '[+]': ['ams', 'boldsymbol', 'mathtools', 'physics', 'cancel', 'color', 'mhchem'] },
    tags: 'ams',
  },
  svg: { fontCache: 'local' },
  startup: { typeset: false },
  options: { enableMenu: false },
};

(function () {
  'use strict';

  function send(msg) {
    if (window.ipc) window.ipc.postMessage(JSON.stringify(msg));
  }

  let generation = 0;
  let toastTimer = null;

  // History. Each step has an id from Rust ("nav"); the page reports where
  // it is scrolled under that id, so back and forward can return there.
  // currentNav is null between leaving one step and Rust naming the next.
  let currentNav = null;
  let scrollTimer = null;
  let historyState = { back: [], forward: [] };

  // How far the view is scrolled. Not scrollY, which is rounded: when
  // zoomed, a CSS pixel is not a whole number of screen pixels.
  function scrolledTo() {
    return Math.max(0, -document.documentElement.getBoundingClientRect().top);
  }

  // Scrolls to `y` as closely as the screen's pixels allow. The web view
  // rounds a zoomed offset down to a screen pixel, so a view put back where
  // it was would creep up a pixel each time.
  function scrollExactly(y) {
    window.scrollTo(0, y);
    const short = y - scrolledTo();
    if (Math.abs(short) < 0.01) return;
    window.scrollTo(0, y + short);
    if (Math.abs(y - scrolledTo()) > Math.abs(short)) window.scrollTo(0, y);
  }

  // Where the view is: the exact scroll offset, and the text's width then.
  // While the width is the same the offset is exact; once the text flows
  // differently (another window size or zoom) the place is found again from
  // the top level block at the top of the view and how far down it was.
  function position() {
    const content = document.getElementById('content');
    const y = scrolledTo();
    const pos = { y, width: content.clientWidth, block: null, offset: 0 };
    const blocks = content.children;
    // The first block whose bottom is below the top of the view.
    let lo = 0, hi = blocks.length;
    while (lo < hi) {
      const mid = (lo + hi) >> 1;
      if (blocks[mid].getBoundingClientRect().bottom <= 0) lo = mid + 1;
      else hi = mid;
    }
    if (lo < blocks.length) {
      const r = blocks[lo].getBoundingClientRect();
      pos.block = lo;
      pos.offset = r.height > 0 ? -r.top / r.height : 0;
      // The nearest heading at or above that block.
      const index = new Map(Array.from(blocks, (el, i) => [el, i]));
      for (const h of content.querySelectorAll(HEADINGS)) {
        const i = index.get(topBlock(h));
        if (i === undefined) continue;
        if (i > lo) break;
        pos.heading = h.id;
        pos.after = lo - i;
      }
    }
    return pos;
  }

  const HEADINGS = 'h1[id], h2[id], h3[id], h4[id], h5[id], h6[id]';

  // The top level block of the document that holds `el`.
  function topBlock(el) {
    const content = document.getElementById('content');
    while (el && el.parentElement !== content) el = el.parentElement;
    return el;
  }

  // The scroll offset for a position from position(), or a plain number.
  function offsetFor(pos) {
    if (typeof pos === 'number') return pos;
    if (!pos) return 0;
    const content = document.getElementById('content');
    const y = Number(pos.y) || 0;
    const measured = pos.width != null;
    if (measured && Math.abs(content.clientWidth - pos.width) < 1) return y;
    // The top stays the top, however the text flows.
    if (measured && y <= 0) return 0;
    const blocks = content.children;
    let el = null;
    if (pos.heading) {
      const top = topBlock(document.getElementById(pos.heading));
      const i = top ? Array.prototype.indexOf.call(blocks, top) : -1;
      // Past the end: the last block.
      if (i >= 0) el = blocks[Math.min(i + (Number(pos.after) || 0), blocks.length - 1)];
    }
    if (!el && pos.block != null) el = blocks[Math.min(pos.block, blocks.length - 1)];
    if (!el) return y;
    const r = el.getBoundingClientRect();
    const at = r.top + window.scrollY + (Number(pos.offset) || 0) * r.height;
    // Set by hand: show the block below the toolbar, as a jump to a
    // #target does. (Measured positions were taken at the window's top.)
    if (measured) return at;
    const pad = parseFloat(getComputedStyle(document.documentElement).scrollPaddingTop) || 0;
    return Math.max(0, at - pad);
  }

  function reportScroll() {
    clearTimeout(scrollTimer);
    scrollTimer = null;
    if (currentNav !== null) send({ cmd: 'scroll', nav: currentNav, pos: position() });
  }

  // For a bookmark: where the view is right now. `req` says what for, and
  // goes back to Rust unchanged.
  function capture(req) {
    clearTimeout(scrollTimer);
    scrollTimer = null;
    send({ cmd: 'bookmark', req, nav: currentNav, pos: position() });
  }

  function onScroll() {
    clearTimeout(scrollTimer);
    scrollTimer = setTimeout(reportScroll, 150);
  }

  // Before any navigation: make sure the step being left has its final
  // position.
  function flushScroll() {
    if (scrollTimer !== null) reportScroll();
  }

  function setNav(nav) {
    currentNav = nav;
    reportScroll();
  }

  // Back or forward within the same document: just move the view.
  function restore(nav, pos) {
    flushScroll();
    held = null;
    currentNav = nav;
    scrollExactly(offsetFor(pos));
    reportScroll();
  }

  function setHistory(state) {
    historyState = state;
    document.getElementById('nav-back').setAttribute('aria-disabled', state.back.length ? 'false' : 'true');
    document.getElementById('nav-forward').setAttribute('aria-disabled', state.forward.length ? 'false' : 'true');
  }

  function goBack() {
    if (!historyState.back.length) return;
    flushScroll();
    send({ cmd: 'back' });
  }

  function goForward() {
    if (!historyState.forward.length) return;
    flushScroll();
    send({ cmd: 'forward' });
  }

  function mathJaxReady() {
    return new Promise((resolve) => {
      const wait = () => {
        if (window.MathJax && MathJax.startup && MathJax.startup.promise) {
          MathJax.startup.promise.then(resolve, resolve);
        } else {
          setTimeout(wait, 20);
        }
      };
      wait();
    });
  }

  async function typesetMath(root, gen) {
    const nodes = root.querySelectorAll('[data-math-style]');
    if (nodes.length === 0) return;
    await mathJaxReady();
    if (!MathJax.tex2svgPromise) return;
    // tex2svg() outside a typeset pass does not add MathJax's stylesheet,
    // which among other things hides the assistive MathML copy.
    if (!document.getElementById('MJX-SVG-styles')) {
      document.head.appendChild(MathJax.svgStylesheet());
    }
    MathJax.texReset();
    for (const el of nodes) {
      if (gen !== generation) return; // superseded by newer content
      const display = el.dataset.mathStyle === 'display';
      const tex = el.textContent.trim();
      try {
        const out = await MathJax.tex2svgPromise(tex, { display });
        el.replaceChildren(out);
        el.classList.add('math', display ? 'math-display' : 'math-inline');
      } catch (err) {
        el.classList.add('math-error');
        el.title = String(err && err.message || err);
      }
    }
  }

  function setFlavor(flavor) {
    document.getElementById('opt-gfm').checked = !!flavor.gfm;
    document.getElementById('opt-pandoc').checked = !!flavor.pandoc;
    document.getElementById('opt-extra').checked = !!flavor.extra;
  }

  // The heading a document was opened at. The layout can still change below
  // it (a new window gets its size after the page has loaded; images come in
  // late), so the view stays on it until the reader does something.
  let held = null;

  function holdHeading() {
    new ResizeObserver(() => held?.scrollIntoView()).observe(document.getElementById('content'));
    for (const type of ['wheel', 'keydown', 'mousedown', 'touchstart']) {
      window.addEventListener(type, () => { held = null; }, { capture: true, passive: true });
    }
  }

  async function setContent(payload) {
    const gen = ++generation;
    const content = document.getElementById('content');
    flushScroll();
    held = null;
    currentNav = payload.nav ?? null;
    const kept = scrolledTo();
    const scroll = () => (payload.keepScroll ? kept : offsetFor(payload.scrollTo));
    // No html: the page was served with the document already in it.
    if (payload.html != null) content.innerHTML = payload.html;
    document.getElementById('doc-name').textContent = payload.name || '';
    document.getElementById('doc-name').dataset.path = payload.path || '';
    setFlavor(payload.flavor);
    const heading = content.querySelector('#title-block-header .title, h1');
    document.title = (heading && heading.textContent.trim()) || payload.name || 'doqup';
    markBlockSizes(content);
    scrollExactly(scroll());
    await typesetMath(content, gen);
    if (gen !== generation) return;
    scrollExactly(scroll());
    if (payload.anchor) {
      const target = document.getElementById(payload.anchor);
      if (target) {
        target.scrollIntoView();
        held = target;
        send({ cmd: 'label', nav: payload.nav, heading: target.textContent });
      }
    }
    reportScroll();
    // Wait for images so a PDF export taken now is complete.
    await Promise.all(Array.from(content.querySelectorAll('img')).map((img) =>
      img.complete ? null : new Promise((r) => { img.onload = img.onerror = r; })));
    if (gen !== generation) return;
    // Math and images have their sizes now.
    markTables(content);
    send({ cmd: 'rendered' });
  }

  // For printing: code blocks longer than this many lines may split
  // between pages; shorter ones, and short quotes and alerts, move whole
  // to the next page instead (see the print rules in style.css).
  const LONG_BLOCK_LINES = 15;
  // Tables taller than this (half a Letter page inside the margins) may
  // split between rows, unless a cell spans rows: those only split when taller
  // than a page.
  const LONG_TABLE_PX = 460;
  const PAGE_PX = 900;

  // Sorts tables into those that move whole and those that split, by their
  // size on paper. For the latter it notes each cell's width, as their
  // rows are then laid out one by one (see the print rules in style.css).
  function markTables(root) {
    const tables = Array.from(root.querySelectorAll('table')).filter((t) => !t.parentElement.closest('table'));
    if (!tables.length) return;
    const paper = document.createElement('div');
    paper.className = 'markdown-body paper-measure';
    const copies = tables.map((t) => t.cloneNode(true));
    paper.append(...copies);
    document.body.append(paper);
    const sizes = copies.map((copy) => ({
      height: copy.offsetHeight,
      width: copy.offsetWidth,
      cells: Array.from(copy.rows, (r) => Array.from(r.cells, (c) => c.getBoundingClientRect().width)),
    }));
    paper.remove();
    tables.forEach((table, i) => {
      const { height, width, cells } = sizes[i];
      // Rows joined by a cell cannot be laid out one by one.
      const separable = Array.from(table.rows).every((r) => Array.from(r.cells).every((c) => c.rowSpan === 1));
      const long = height > (separable ? LONG_TABLE_PX : PAGE_PX);
      table.classList.toggle('whole-table', !long);
      table.classList.toggle('split-table', long && separable);
      if (!long && !table.parentElement.classList.contains('table-box')) {
        const box = document.createElement('div');
        box.className = 'table-box';
        table.before(box);
        box.append(table);
      }
      if (!long || !separable) return;
      table.style.setProperty('--width', `${width}px`);
      Array.from(table.rows).forEach((row, r) => Array.from(row.cells).forEach((cell, c) => {
        cell.style.setProperty('--column', `${100 * cells[r][c] / width}%`);
      }));
    });
  }

  function markBlockSizes(root) {
    markTables(root);
    root.querySelectorAll('pre').forEach((pre) => {
      const lines = pre.textContent.replace(/\n$/, '').split('\n').length;
      pre.classList.toggle('long-block', lines > LONG_BLOCK_LINES);
    });
    root.querySelectorAll('blockquote, .markdown-alert').forEach((el) => {
      el.classList.toggle('short-block', el.textContent.length < 1200);
    });
    // A heading followed by something that cannot split (an image, a short
    // code block...) goes to the next page with it, not alone at the foot
    // of this one: the two are wrapped in a block that does not split.
    root.querySelectorAll('h1, h2, h3, h4, h5, h6').forEach((h) => {
      const next = h.nextElementSibling;
      if (!next || h.parentElement.classList.contains('keep-together') || !isWhole(next)) return;
      const keep = document.createElement('div');
      keep.className = 'keep-together';
      h.before(keep);
      keep.append(h, next);
    });
  }

  function isWhole(el) {
    if (el.matches('figure, pre:not(.long-block), .table-box, .short-block, .math-display')) return true;
    // A paragraph holding only an image (or a linked one) or display math.
    if (el.matches('p') && !el.textContent.trim()) {
      return !!el.querySelector('img, svg, [data-math-style="display"]');
    }
    return el.matches('p') && el.children.length === 1 && el.textContent.trim() === el.children[0].textContent.trim()
      && el.children[0].matches('[data-math-style="display"]');
  }

  // Copying to the clipboard. The async clipboard API needs a secure
  // context, which a custom scheme may not count as; the textarea route
  // works in every web view while handling a click.
  async function copyText(text) {
    try {
      await navigator.clipboard.writeText(text);
      return true;
    } catch (_) {
      const area = document.createElement('textarea');
      area.value = text;
      area.setAttribute('readonly', '');
      area.style.cssText = 'position:fixed;top:0;left:0;opacity:0;';
      document.body.appendChild(area);
      area.select();
      let ok = false;
      try { ok = document.execCommand('copy'); } catch (_) { ok = false; }
      area.remove();
      return ok;
    }
  }

  // Full path of the document on hovering its name. Drawn in the page rather
  // than with a title attribute: a native tooltip, once shown, stays over
  // the right-click menu.
  let pathTipTimer = null;

  function hidePathTip() {
    clearTimeout(pathTipTimer);
    document.getElementById('path-tip').hidden = true;
  }

  function schedulePathTip() {
    const name = document.getElementById('doc-name');
    if (!name.dataset.path || !document.getElementById('name-menu').hidden) return;
    clearTimeout(pathTipTimer);
    pathTipTimer = setTimeout(() => {
      const tip = document.getElementById('path-tip');
      tip.textContent = name.dataset.path;
      tip.hidden = false;
      const box = name.getBoundingClientRect();
      tip.style.top = box.bottom + 6 + 'px';
      tip.style.left = Math.max(4, Math.min(box.left, window.innerWidth - tip.offsetWidth - 4)) + 'px';
    }, 600);
  }

  function hideMenus() {
    hideNameMenu();
    hideHistoryMenu();
  }

  // Right-click menus of the back and forward buttons: the steps they lead
  // through, nearest first.
  function hideHistoryMenu() {
    document.getElementById('history-menu').hidden = true;
  }

  function showHistoryMenu(event, steps) {
    event.preventDefault();
    if (!steps.length) return;
    hideNameMenu();
    const menu = document.getElementById('history-menu');
    menu.replaceChildren(...steps.map((step) => {
      const item = document.createElement('button');
      item.type = 'button';
      item.setAttribute('role', 'menuitem');
      item.dataset.index = step.index;
      item.textContent = step.label;
      return item;
    }));
    menu.hidden = false;
    const x = Math.min(event.clientX, window.innerWidth - menu.offsetWidth - 4);
    const y = Math.min(event.clientY, window.innerHeight - menu.offsetHeight - 4);
    menu.style.left = Math.max(4, x) + 'px';
    menu.style.top = Math.max(4, y) + 'px';
    menu.querySelector('button').focus();
  }

  function onHistoryMenuClick(event) {
    const item = event.target.closest('button[data-index]');
    if (!item) return;
    hideHistoryMenu();
    flushScroll();
    send({ cmd: 'go_to', index: Number(item.dataset.index) });
  }

  // Right-click menu of the file name in the toolbar.
  function hideNameMenu() {
    const menu = document.getElementById('name-menu');
    menu.hidden = true;
  }

  function showNameMenu(event) {
    if (!document.getElementById('doc-name').dataset.path) return;
    event.preventDefault();
    hidePathTip();
    hideHistoryMenu();
    const menu = document.getElementById('name-menu');
    menu.hidden = false;
    // Keep the menu inside the window.
    const x = Math.min(event.clientX, window.innerWidth - menu.offsetWidth - 4);
    const y = Math.min(event.clientY, window.innerHeight - menu.offsetHeight - 4);
    menu.style.left = Math.max(4, x) + 'px';
    menu.style.top = Math.max(4, y) + 'px';
    menu.querySelector('button').focus();
  }

  async function onNameMenuClick(event) {
    if (event.target.closest('button[data-browse]')) {
      hideNameMenu();
      send({ cmd: 'browse_location' });
      return;
    }
    if (!event.target.closest('button[data-copy]')) return;
    hideNameMenu();
    const path = document.getElementById('doc-name').dataset.path;
    if (await copyText(path)) toast('Copied ' + path);
    else toast('Could not copy to the clipboard', true);
  }

  function toast(text, isError) {
    const el = document.getElementById('toast');
    el.textContent = text;
    el.className = isError ? 'show error' : 'show';
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => { el.className = ''; }, isError ? 7000 : 3500);
  }

  function onLinkClick(event) {
    const a = event.target.closest('a[href]');
    if (!a || event.defaultPrevented) return;
    const href = a.getAttribute('href');
    if (href.startsWith('#')) {
      event.preventDefault();
      const anchor = decodeURIComponent(href.slice(1));
      const target = document.getElementById(anchor);
      if (!target) return;
      // A new history step: record where this one was left, then jump.
      flushScroll();
      currentNav = null;
      send({ cmd: 'anchor', anchor, heading: target.textContent });
      target.scrollIntoView();
      return;
    }
    event.preventDefault();
    flushScroll();
    send({ cmd: 'link', href: a.href });
  }


  // Wheel scrolling on Linux. WebKitGTK eases each wheel scroll in and out
  // and restarts the animation on every event, so scrolling lags, surges and
  // coasts. Here each wheel event moves the view by its own amount, at once.
  const LINE_PX = 40;

  function canScroll(el, dx, dy) {
    const style = getComputedStyle(el);
    if (dy) {
      if (!/(auto|scroll|overlay)/.test(style.overflowY) || el.scrollHeight <= el.clientHeight) return false;
      return dy < 0 ? el.scrollTop > 0 : el.scrollTop + el.clientHeight < el.scrollHeight - 1;
    }
    if (!/(auto|scroll|overlay)/.test(style.overflowX) || el.scrollWidth <= el.clientWidth) return false;
    return dx < 0 ? el.scrollLeft > 0 : el.scrollLeft + el.clientWidth < el.scrollWidth - 1;
  }

  function onWheel(event) {
    if (event.ctrlKey || event.defaultPrevented) return; // Ctrl+wheel zooms
    let dx = event.deltaX;
    let dy = event.deltaY;
    if (event.deltaMode === WheelEvent.DOM_DELTA_LINE) {
      dx *= LINE_PX;
      dy *= LINE_PX;
    } else if (event.deltaMode === WheelEvent.DOM_DELTA_PAGE) {
      dx *= window.innerWidth * 0.9;
      dy *= window.innerHeight * 0.9;
    }
    // One axis per event: the dominant one.
    if (Math.abs(dx) > Math.abs(dy)) dy = 0; else dx = 0;
    if (!dx && !dy) return;
    let target = document.scrollingElement;
    for (let el = event.target instanceof Element ? event.target : null; el && el !== document.body && el !== document.documentElement; el = el.parentElement) {
      if (canScroll(el, dx, dy)) {
        target = el;
        break;
      }
    }
    event.preventDefault();
    target.scrollBy({ left: dx, top: dy, behavior: 'instant' });
  }

  // The editor chooser: on first use of Edit md, and as Preferences.
  let editorFirst = false;

  function editorExample() {
    const platform = document.body.dataset.platform;
    if (platform === 'windows') return '"C:\\Program Files\\Notepad++\\notepad++.exe" %s';
    if (platform === 'macos') return 'open -a "Sublime Text" %s';
    return 'xterm -e vim "+set spell" %s';
  }

  function showEditorDialog(state) {
    hideMenus();
    editorFirst = !!state.first;
    const dialog = document.getElementById('editor-dialog');
    const choice = document.getElementById('editor-choice');
    const command = document.getElementById('editor-command');
    document.getElementById('editor-title').textContent = editorFirst ? 'Choose an editor' : 'Preferences';
    document.getElementById('editor-section').hidden = editorFirst;
    document.getElementById('editor-intro').textContent = editorFirst
      ? 'Edit md opens the document in the editor chosen here; doqup remembers it, and you can change it later in Edit → Preferences. doqup shows your changes each time you save.'
      : 'Edit md opens the document with this command. doqup shows your changes each time you save.';
    document.getElementById('editor-example').textContent = editorExample();

    const found = state.suggestions || [];
    choice.replaceChildren(...found.map((s) => {
      const opt = document.createElement('option');
      opt.value = s.command;
      opt.textContent = s.label;
      return opt;
    }));
    const custom = document.createElement('option');
    custom.value = '';
    custom.textContent = 'Custom command';
    choice.append(custom);
    document.getElementById('editor-found').hidden = found.length === 0;
    document.getElementById('editor-none').hidden = found.length > 0;

    const current = state.current || '';
    if (current) {
      const match = found.find((s) => s.command === current);
      choice.value = match ? match.command : '';
      command.value = current;
    } else if (found.length) {
      choice.value = found[0].command;
      command.value = found[0].command;
    } else {
      choice.value = '';
      command.value = '';
    }
    updateEditorOk();
    dialog.hidden = false;
    (found.length ? choice : command).focus();
  }

  function updateEditorOk() {
    document.getElementById('editor-ok').disabled = !document.getElementById('editor-command').value.trim();
  }

  function closeEditorDialog() {
    document.getElementById('editor-dialog').hidden = true;
  }

  function editorDialogOpen() {
    return !document.getElementById('editor-dialog').hidden;
  }

  function initEditorDialog() {
    const dialog = document.getElementById('editor-dialog');
    const choice = document.getElementById('editor-choice');
    const command = document.getElementById('editor-command');
    choice.addEventListener('change', () => {
      if (choice.value) command.value = choice.value;
      else command.focus();
      updateEditorOk();
    });
    command.addEventListener('input', () => {
      // Typing your own command makes it a custom one.
      const match = Array.from(choice.options).find((o) => o.value && o.value === command.value.trim());
      choice.value = match ? match.value : '';
      updateEditorOk();
    });
    dialog.querySelector('form').addEventListener('submit', (e) => {
      e.preventDefault();
      const value = command.value.trim();
      if (!value) return;
      closeEditorDialog();
      send({ cmd: 'set_editor', command: value, launch: editorFirst });
    });
    dialog.querySelectorAll('[data-close]').forEach((b) => b.addEventListener('click', closeEditorDialog));
    dialog.addEventListener('keydown', (e) => {
      if (e.key === 'Escape') {
        e.preventDefault();
        e.stopPropagation();
        closeEditorDialog();
      }
    });
    // A click on the dimmed backdrop does nothing: only OK, Cancel and ×.
  }

  // Alt+Left / Alt+Right (and ⌘[ / ⌘] on macOS) go back and forward.
  function onHistoryKey(event) {
    if (editorDialogOpen()) return;
    const mac = document.body.dataset.platform === 'macos';
    let dir = 0;
    if (event.altKey && !event.ctrlKey && !event.metaKey && !event.shiftKey) {
      if (event.key === 'ArrowLeft') dir = -1;
      if (event.key === 'ArrowRight') dir = 1;
    } else if (mac && event.metaKey && !event.altKey && !event.ctrlKey) {
      if (event.key === '[') dir = -1;
      if (event.key === ']') dir = 1;
    }
    if (!dir) return;
    event.preventDefault();
    if (dir < 0) goBack(); else goForward();
  }

  // The mouse's back and forward side buttons. Handled here so the web
  // view does not run its own page history instead.
  function onMouseButton(event) {
    if (event.button !== 3 && event.button !== 4) return;
    event.preventDefault();
    if (event.type === 'mouseup') {
      if (event.button === 3) goBack(); else goForward();
    }
  }

  // Selecting text toward the left or right edge of a wide code block (or
  // table, or formula) scrolls it. Web views do this only once the pointer is
  // past the edge and still moving; this starts a little before the edge, goes
  // faster the nearer it is, and leaves it to the web view when that scrolls.
  const EDGE_PX = 32;
  let drag = null;

  // Comes before any selecting with the mouse, but not before dragging a
  // scroll bar or text that is already selected.
  function onSelectStart(event) {
    const from = event.target.nodeType === Node.ELEMENT_NODE ? event.target : event.target.parentElement;
    const box = from?.closest('#content pre, #content table, #content .math-display');
    if (!pressedAt || !box || box.scrollWidth <= box.clientWidth) return;
    const { x, y } = pressedAt;
    endDragScroll();
    drag = { box, x, y, min: x, max: x, left: box.scrollLeft, time: performance.now(), theirs: -Infinity, frame: 0 };
    drag.frame = requestAnimationFrame(dragScroll);
  }

  let pressedAt = null;

  function onDragStart(event) {
    pressedAt = event.button === 0 ? { x: event.clientX, y: event.clientY } : null;
    endDragScroll();
  }

  function onDragMove(event) {
    if (!drag) return;
    if (!(event.buttons & 1)) return endDragScroll();
    drag.x = event.clientX;
    drag.y = event.clientY;
    drag.min = Math.min(drag.min, drag.x);
    drag.max = Math.max(drag.max, drag.x);
  }

  function endDragScroll() {
    if (drag) cancelAnimationFrame(drag.frame);
    drag = null;
  }

  function dragScroll(now) {
    const { box, x, y } = drag;
    drag.frame = requestAnimationFrame(dragScroll);
    const elapsed = Math.min(now - drag.time, 50);
    drag.time = now;
    if (Math.abs(box.scrollLeft - drag.left) >= 1) drag.theirs = now;
    drag.left = box.scrollLeft;
    const selection = getSelection();
    const edges = box.getBoundingClientRect();
    if (now - drag.theirs < 200 || selection.isCollapsed || y < edges.top || y > edges.bottom) return;

    // How far into the strip along an edge: 0 to 1, and up to 3 beyond it.
    // Only toward an edge the pointer has moved to, so that a selection can
    // start near one.
    const right = x > drag.min + 4 ? (x - (edges.right - EDGE_PX)) / EDGE_PX : 0;
    const left = x < drag.max - 4 ? (edges.left + EDGE_PX - x) / EDGE_PX : 0;
    const depth = Math.min(Math.max(right, left), 3);
    if (depth <= 0) return;
    const step = (80 + 520 * depth) * elapsed / 1000;
    box.scrollLeft += right > left ? Math.max(step, 1) : -Math.max(step, 1);
    if (box.scrollLeft === drag.left) return;
    drag.left = box.scrollLeft;

    // The pointer may be still, so take the selection along.
    const at = caretAt(Math.min(Math.max(x, edges.left + 2), edges.right - 2), y);
    if (at && box.contains(at.node)) selection.extend(at.node, at.offset);
  }

  function caretAt(x, y) {
    if (document.caretPositionFromPoint) {
      const p = document.caretPositionFromPoint(x, y);
      return p && { node: p.offsetNode, offset: p.offset };
    }
    const r = document.caretRangeFromPoint(x, y);
    return r && { node: r.startContainer, offset: r.startOffset };
  }

  function onKey(event) {
    // On Windows the web view has the keyboard, so the menu's shortcuts are
    // handled here. Elsewhere the native menu handles them.
    if (document.body.dataset.platform !== 'windows') return;
    if (!event.ctrlKey || event.altKey) return;
    const key = event.key.toLowerCase();
    const map = {
      'o': 'open', 'r': 'reload', 'e': 'edit', ',': 'preferences', 'p': 'print', 'q': 'quit', 'd': 'bookmark_add',
      '=': 'zoom_in', '+': 'zoom_in', '-': 'zoom_out', '0': 'zoom_reset',
    };
    const toggles = { 'g': 'opt-gfm', 'd': 'opt-pandoc', 'x': 'opt-extra' };
    if (event.shiftKey && toggles[key]) {
      event.preventDefault();
      const box = document.getElementById(toggles[key]);
      box.checked = !box.checked;
      box.dispatchEvent(new Event('change'));
      return;
    }
    let cmd = null;
    if (event.shiftKey && key === 'e') cmd = 'export_pdf';
    else if (!event.shiftKey || key === '+') cmd = map[key] || null;
    if (event.key === 'F5') cmd = 'reload';
    if (cmd) {
      event.preventDefault();
      send({ cmd });
    }
  }

  // Keep #target jumps clear of the sticky toolbar, whatever its height.
  function trackToolbarHeight() {
    const bar = document.getElementById('toolbar');
    const update = () => {
      document.documentElement.style.scrollPaddingTop = bar.offsetHeight + 12 + 'px';
    };
    update();
    new ResizeObserver(update).observe(bar);
  }

  document.addEventListener('DOMContentLoaded', () => {
    trackToolbarHeight();
    holdHeading();
    initEditorDialog();
    document.querySelectorAll('#toolbar button[data-cmd]').forEach((b) => {
      b.addEventListener('click', () => send({ cmd: b.dataset.cmd }));
    });
    const flavorChanged = () => send({
      cmd: 'flavor',
      gfm: document.getElementById('opt-gfm').checked,
      pandoc: document.getElementById('opt-pandoc').checked,
      extra: document.getElementById('opt-extra').checked,
    });
    document.getElementById('opt-gfm').addEventListener('change', flavorChanged);
    document.getElementById('opt-pandoc').addEventListener('change', flavorChanged);
    document.getElementById('opt-extra').addEventListener('change', flavorChanged);
    document.getElementById('content').addEventListener('click', onLinkClick);
    document.addEventListener('keydown', onKey);
    document.addEventListener('keydown', onHistoryKey);
    document.addEventListener('mousedown', onMouseButton);
    document.addEventListener('mouseup', onMouseButton);
    document.addEventListener('mousedown', onDragStart, true);
    document.addEventListener('selectstart', onSelectStart);
    document.addEventListener('mousemove', onDragMove);
    document.addEventListener('mouseup', endDragScroll);
    document.addEventListener('dragstart', endDragScroll);
    window.addEventListener('blur', endDragScroll);
    document.addEventListener('auxclick', (e) => { if (e.button === 3 || e.button === 4) e.preventDefault(); });
    const back = document.getElementById('nav-back');
    const forward = document.getElementById('nav-forward');
    back.addEventListener('click', goBack);
    forward.addEventListener('click', goForward);
    back.addEventListener('contextmenu', (e) => showHistoryMenu(e, historyState.back));
    forward.addEventListener('contextmenu', (e) => showHistoryMenu(e, historyState.forward));
    document.getElementById('history-menu').addEventListener('click', onHistoryMenuClick);
    window.addEventListener('scroll', onScroll, { passive: true });
    document.getElementById('doc-name').addEventListener('contextmenu', showNameMenu);
    document.getElementById('doc-name').addEventListener('mouseenter', schedulePathTip);
    document.getElementById('doc-name').addEventListener('mouseleave', hidePathTip);
    document.getElementById('doc-name').addEventListener('mousedown', hidePathTip);
    document.getElementById('name-menu').addEventListener('click', onNameMenuClick);
    document.addEventListener('mousedown', (e) => {
      if (!e.target.closest('.context-menu')) hideMenus();
    });
    document.addEventListener('keydown', (e) => { if (e.key === 'Escape') hideMenus(); });
    window.addEventListener('blur', hideMenus);
    window.addEventListener('scroll', hideMenus, { passive: true });
    if (document.body.dataset.platform === 'linux') {
      window.addEventListener('wheel', onWheel, { passive: false });
    }
    // A page served with its document: put the view where it belongs now,
    // before the first paint, rather than when Rust answers "ready".
    const content = document.getElementById('content');
    const prefilled = content.hasAttribute('data-doc');
    if (prefilled) {
      markBlockSizes(content);
      const heading = content.querySelector('#title-block-header .title, h1');
      if (heading) document.title = heading.textContent.trim();
      const target = content.dataset.anchor && document.getElementById(content.dataset.anchor);
      if (target) target.scrollIntoView();
      else if (content.dataset.scroll) scrollExactly(offsetFor(JSON.parse(content.dataset.scroll)));
    }
    send({ cmd: 'ready', prefilled });
  });

  function setTheme(dark) {
    document.documentElement.dataset.theme = dark ? 'dark' : 'light';
  }

  window.doqup = { setContent, setFlavor, setTheme, setHistory, setNav, restore, capture, showEditorDialog, toast };
})();
