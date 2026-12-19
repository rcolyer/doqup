// Wheel scrolling on Linux, for every doqup page (the document, the Bookmark
// Manager, Find in Repo); the pages include it only there. WebKitGTK eases
// each wheel scroll in and out and restarts the animation on every event,
// so scrolling lags, surges and coasts. Here each wheel event moves the view
// by its own amount, at once.
(function () {
  'use strict';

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
    // The innermost box under the pointer that can scroll that way; else
    // the page, which may have nowhere to go (a page that fits its window).
    let target = document.scrollingElement;
    for (let el = event.target instanceof Element ? event.target : null;
      el && el !== document.body && el !== document.documentElement; el = el.parentElement) {
      if (canScroll(el, dx, dy)) {
        target = el;
        break;
      }
    }
    event.preventDefault();
    target.scrollBy({ left: dx, top: dy, behavior: 'instant' });
  }

  window.addEventListener('wheel', onWheel, { passive: false });
})();
