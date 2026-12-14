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
  }

  async function setContent(payload) {
    const gen = ++generation;
    const content = document.getElementById('content');
    const scroll = payload.keepScroll ? window.scrollY : 0;
    content.innerHTML = payload.html;
    document.getElementById('doc-name').textContent = payload.name || '';
    document.getElementById('doc-name').dataset.path = payload.path || '';
    setFlavor(payload.flavor);
    const heading = content.querySelector('#title-block-header .title, h1');
    document.title = (heading && heading.textContent.trim()) || payload.name || 'doqup';
    window.scrollTo(0, scroll);
    await typesetMath(content, gen);
    if (gen !== generation) return;
    window.scrollTo(0, scroll);
    if (payload.anchor) {
      const target = document.getElementById(payload.anchor);
      if (target) target.scrollIntoView();
    }
    // Wait for images so a PDF export taken now is complete.
    await Promise.all(Array.from(content.querySelectorAll('img')).map((img) =>
      img.complete ? null : new Promise((r) => { img.onload = img.onerror = r; })));
    if (gen === generation) send({ cmd: 'rendered' });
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

  // Right-click menu of the file name in the toolbar.
  function hideNameMenu() {
    const menu = document.getElementById('name-menu');
    menu.hidden = true;
  }

  function showNameMenu(event) {
    if (!document.getElementById('doc-name').dataset.path) return;
    event.preventDefault();
    hidePathTip();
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
      const target = document.getElementById(decodeURIComponent(href.slice(1)));
      if (target) target.scrollIntoView({ behavior: 'smooth' });
      return;
    }
    event.preventDefault();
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

  function onKey(event) {
    // On Windows the web view has the keyboard, so the menu's shortcuts are
    // handled here. Elsewhere the native menu handles them.
    if (document.body.dataset.platform !== 'windows') return;
    if (!event.ctrlKey || event.altKey) return;
    const key = event.key.toLowerCase();
    const map = {
      'o': 'open', 'r': 'reload', 'p': 'print', 'q': 'quit',
      '=': 'zoom_in', '+': 'zoom_in', '-': 'zoom_out', '0': 'zoom_reset',
    };
    if (event.shiftKey && (key === 'g' || key === 'd')) {
      event.preventDefault();
      const box = document.getElementById(key === 'g' ? 'opt-gfm' : 'opt-pandoc');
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
    document.querySelectorAll('#toolbar button[data-cmd]').forEach((b) => {
      b.addEventListener('click', () => send({ cmd: b.dataset.cmd }));
    });
    const flavorChanged = () => send({
      cmd: 'flavor',
      gfm: document.getElementById('opt-gfm').checked,
      pandoc: document.getElementById('opt-pandoc').checked,
    });
    document.getElementById('opt-gfm').addEventListener('change', flavorChanged);
    document.getElementById('opt-pandoc').addEventListener('change', flavorChanged);
    document.getElementById('content').addEventListener('click', onLinkClick);
    document.addEventListener('keydown', onKey);
    document.getElementById('doc-name').addEventListener('contextmenu', showNameMenu);
    document.getElementById('doc-name').addEventListener('mouseenter', schedulePathTip);
    document.getElementById('doc-name').addEventListener('mouseleave', hidePathTip);
    document.getElementById('doc-name').addEventListener('mousedown', hidePathTip);
    document.getElementById('name-menu').addEventListener('click', onNameMenuClick);
    document.addEventListener('mousedown', (e) => {
      if (!e.target.closest('#name-menu')) hideNameMenu();
    });
    document.addEventListener('keydown', (e) => { if (e.key === 'Escape') hideNameMenu(); });
    window.addEventListener('blur', hideNameMenu);
    window.addEventListener('scroll', hideNameMenu, { passive: true });
    if (document.body.dataset.platform === 'linux') {
      window.addEventListener('wheel', onWheel, { passive: false });
    }
    send({ cmd: 'ready' });
  });

  function setTheme(dark) {
    document.documentElement.dataset.theme = dark ? 'dark' : 'light';
  }

  window.doqup = { setContent, setFlavor, setTheme, toast };
})();
