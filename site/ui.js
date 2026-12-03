// The shared behaviour of the index and the three simulators: the light or dark theme, ?controls=0, the help (the
// ? button or the ? key opens the page's <dialog data-ui="help">), and the links between the pages.  build.sh copies
// this file into the <script data-ui> block of site/index.html and of each simulator page; edit it here, not in the
// pages.
(function () {
  'use strict';
  const root = document.documentElement, query = new URLSearchParams(location.search), KEY = 'ma-theme';
  let framed; try { framed = window.self !== window.top; } catch (e) { framed = true; }
  // ?theme= wins; otherwise the visitor's choice (not in a frame: there the host page decides), otherwise the system's
  let theme = query.get('theme');
  if (theme !== 'light' && theme !== 'dark' && !framed) { try { theme = localStorage.getItem(KEY); } catch (e) { theme = null; } }
  if (theme === 'light' || theme === 'dark') root.dataset.theme = theme;
  if (query.get('controls') === '0') root.classList.add('nocontrols');
  const system = matchMedia('(prefers-color-scheme: dark)');
  const isDark = () => (root.dataset.theme ? root.dataset.theme === 'dark' : system.matches);
  function wire() {
    const button = document.querySelector('[data-ui="theme"]');
    const show = () => {
      if (!button) return;
      const next = isDark() ? 'light' : 'dark';
      button.textContent = isDark() ? '☀' : '☾';
      button.title = `Switch to the ${next} theme`;
      button.setAttribute('aria-label', button.title);
    };
    if (button) button.addEventListener('click', () => {
      root.dataset.theme = isDark() ? 'light' : 'dark';
      try { localStorage.setItem(KEY, root.dataset.theme); } catch (e) { /* not kept: private window or blocked storage */ }
      show();
      window.dispatchEvent(new CustomEvent('ma:theme', { detail: root.dataset.theme }));
    });
    if (system.addEventListener) system.addEventListener('change', show);
    show();
    // the help: opened by its button or the ? key (not while typing), closed by Esc, its × or a click beside it
    const help = document.querySelector('dialog[data-ui="help"]');
    if (help && help.showModal) {
      const open = () => { if (!help.open) help.showModal(); };
      document.querySelectorAll('[data-ui="help-open"]').forEach((b) => b.addEventListener('click', open));
      help.addEventListener('click', (e) => {
        const r = help.getBoundingClientRect();
        if (e.target === help && (e.clientX < r.left || e.clientX > r.right || e.clientY < r.top || e.clientY > r.bottom)) help.close();
      });
      document.addEventListener('keydown', (e) => {
        if (e.key !== '?' || e.ctrlKey || e.metaKey || e.altKey || e.target.closest('input, select, textarea, [contenteditable]')) return;
        e.preventDefault(); if (help.open) help.close(); else open();
      });
    }
    // opened from disk, a link to a folder shows the folder: point the links between the pages at their index.html
    if (location.protocol === 'file:') {
      document.querySelectorAll('a[data-ui="page"]').forEach((a) => { const h = a.getAttribute('href'); if (h.endsWith('/')) a.setAttribute('href', h + 'index.html'); });
    }
  }
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', wire); else wire();
})();
