const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const { getCurrentWindow } = window.__TAURI__.window;

const dockBar = document.getElementById('dock-bar');
const dockAppsEl = document.getElementById('dock-apps');
const launcherBtn = document.getElementById('launcher-btn');
const calendarBtn = document.getElementById('calendar-btn');
const calDowEl = document.getElementById('cal-dow');
const calDayEl = document.getElementById('cal-day');
const tooltipEl = document.getElementById('dock-tooltip');
const searchPill = document.getElementById('search-pill');

const searchPopover = document.getElementById('search-popover');
const searchInput = document.getElementById('search-input');
const searchResultsEl = document.getElementById('search-results');
const winSearchBtn = document.getElementById('win-search-btn');

const contextMenu = document.getElementById('context-menu');
const ctxTitle = document.getElementById('ctx-title');
const ctxOpen = document.getElementById('ctx-open');
const ctxNew = document.getElementById('ctx-new');
const ctxPin = document.getElementById('ctx-pin');
const ctxClose = document.getElementById('ctx-close');
const ctxQuit = document.getElementById('ctx-quit');

let dockItems = [];
let showSearchPill = true;
let activeCtxItem = null;
let searchMatches = [];
let searchSelectedIdx = 0;
let lastSignature = '';

const prefersReducedMotion = window.matchMedia('(prefers-reduced-motion: reduce)').matches;

function reportHitRects() {
  const rects = [];
  const barR = dockBar.getBoundingClientRect();
  if (barR.width > 0 && barR.height > 0) {
    // Include slight vertical padding for hover magnification
    rects.push({ x: barR.left - 8, y: barR.top - 16, w: barR.width + 16, h: barR.height + 24 });
  }
  if (showSearchPill && !searchPill.classList.contains('hidden')) {
    const sr = searchPill.getBoundingClientRect();
    if (sr.width > 0 && sr.height > 0) {
      rects.push({ x: sr.left, y: sr.top, w: sr.width, h: sr.height });
    }
  }
  if (searchPopover.matches(':popover-open')) {
    const r = searchPopover.getBoundingClientRect();
    rects.push({ x: r.left, y: r.top, w: r.width, h: r.height });
  }
  if (contextMenu.matches(':popover-open')) {
    const r = contextMenu.getBoundingClientRect();
    rects.push({ x: r.left, y: r.top, w: r.width, h: r.height });
  }
  invoke('update_hit_rects', { windowLabel: 'dock', rects }).catch(() => {});
}

function updateCalendarIcon() {
  const now = new Date();
  const days = ['SUN', 'MON', 'TUE', 'WED', 'THU', 'FRI', 'SAT'];
  calDowEl.textContent = days[now.getDay()];
  calDayEl.textContent = String(now.getDate());
}

function settingsFallbackSvg() {
  return `<svg viewBox="0 0 38 38" width="38" height="38" aria-hidden="true">
    <defs>
      <linearGradient id="sg" x1="0" y1="0" x2="1" y2="1">
        <stop offset="0%" stop-color="#6c82a8"/>
        <stop offset="100%" stop-color="#3c4b68"/>
      </linearGradient>
    </defs>
    <rect x="2" y="2" width="34" height="34" rx="10" fill="url(#sg)"/>
    <circle cx="19" cy="19" r="5.5" fill="none" stroke="#ffffff" stroke-width="2.5"/>
    <path d="M19 8.5v3M19 26.5v3M8.5 19h3M26.5 19h3M11.6 11.6l2.1 2.1M24.3 24.3l2.1 2.1M26.4 11.6l-2.1 2.1M13.7 24.3l-2.1 2.1" stroke="#ffffff" stroke-width="2.4" stroke-linecap="round"/>
  </svg>`;
}

function createIconNode(item) {
  const wrap = document.createElement('span');
  wrap.className = 'dock-icon-wrap';

  if (item.icon) {
    const img = document.createElement('img');
    img.src = item.icon;
    img.alt = item.name;
    img.draggable = false;
    wrap.appendChild(img);
  } else if (item.id === 'settings' || item.target === 'ms-settings:') {
    wrap.innerHTML = settingsFallbackSvg();
  } else {
    const tile = document.createElement('span');
    tile.className = 'fallback-tile';
    tile.textContent = (item.name || '?').slice(0, 1).toUpperCase();
    wrap.appendChild(tile);
  }
  return wrap;
}

function computeSignature(items) {
  return items
    .map((i) => `${i.id}|${i.pinned}|${i.running}|${i.focused}|${i.minimized}|${Boolean(i.icon)}`)
    .join(';');
}

function renderDock(payload) {
  dockItems = payload.items || [];
  showSearchPill = payload.config?.show_search_pill !== false;
  searchPill.classList.toggle('hidden', !showSearchPill);

  const sig = computeSignature(dockItems);
  if (sig === lastSignature) {
    return;
  }
  lastSignature = sig;

  dockAppsEl.innerHTML = '';
  const pinned = dockItems.filter((i) => i.pinned);
  const unpinned = dockItems.filter((i) => !i.pinned);

  for (const item of pinned) {
    dockAppsEl.appendChild(buildDockButton(item));
  }

  if (pinned.length > 0 && unpinned.length > 0) {
    const div = document.createElement('div');
    div.className = 'dock-divider';
    dockAppsEl.appendChild(div);
  }

  for (const item of unpinned) {
    dockAppsEl.appendChild(buildDockButton(item));
  }

  // Keep Search pill anchored cleanly over the right-third of the dock
  requestAnimationFrame(() => {
    const barR = dockBar.getBoundingClientRect();
    if (barR.width > 0) {
      const targetX = barR.left + barR.width * 0.68;
      searchPill.style.left = `${targetX}px`;
    }
    reportHitRects();
  });
}

function buildDockButton(item) {
  const btn = document.createElement('button');
  btn.className = 'dock-item';
  if (item.running) btn.classList.add('running');
  if (item.focused) btn.classList.add('focused');
  btn.type = 'button';
  btn.dataset.label = item.name;
  btn.setAttribute('aria-label', item.name);

  btn.appendChild(createIconNode(item));

  const dot = document.createElement('span');
  dot.className = 'dock-dot';
  btn.appendChild(dot);

  btn.addEventListener('click', () => {
    if (item.running && item.hwnds && item.hwnds.length > 0) {
      invoke('focus_or_toggle_window', { hwnd: item.hwnds[0] });
    } else {
      invoke('launch_app', { target: item.target, args: item.args || null });
    }
  });

  btn.addEventListener('contextmenu', (e) => {
    e.preventDefault();
    openContextMenu(item, btn);
  });

  return btn;
}

function allDockButtons() {
  return Array.from(dockBar.querySelectorAll('.dock-item'));
}

function showTooltipFor(btn) {
  const label = btn.dataset.label;
  if (!label) return;
  const r = btn.getBoundingClientRect();
  tooltipEl.textContent = label;
  tooltipEl.style.left = `${r.left + r.width / 2}px`;
  tooltipEl.classList.add('visible');
  tooltipEl.setAttribute('aria-hidden', 'false');
}

function hideTooltip() {
  tooltipEl.classList.remove('visible');
  tooltipEl.setAttribute('aria-hidden', 'true');
}

// Smooth macOS-style cosine hover magnification
dockBar.addEventListener('pointermove', (e) => {
  const buttons = allDockButtons();
  let closestBtn = null;
  let closestDist = Infinity;

  for (const btn of buttons) {
    const r = btn.getBoundingClientRect();
    const cx = r.left + r.width / 2;
    const dist = Math.abs(e.clientX - cx);
    if (dist < closestDist) {
      closestDist = dist;
      closestBtn = btn;
    }

    if (!prefersReducedMotion) {
      const radius = 115;
      if (dist < radius) {
        const factor = Math.cos((dist / radius) * (Math.PI / 2));
        const scale = 1 + 0.30 * factor;
        const lift = -8 * factor;
        btn.style.transform = `translateY(${lift.toFixed(1)}px) scale(${scale.toFixed(3)})`;
      } else {
        btn.style.transform = '';
      }
    }
  }

  if (closestBtn && closestDist < 34) {
    showTooltipFor(closestBtn);
  } else {
    hideTooltip();
  }
});

dockBar.addEventListener('pointerleave', () => {
  for (const btn of allDockButtons()) {
    btn.style.transform = '';
  }
  hideTooltip();
});

// Launcher & Calendar actions
launcherBtn.addEventListener('click', () => {
  invoke('trigger_shortcut', { action: 'start' });
});

calendarBtn.addEventListener('click', () => {
  invoke('trigger_shortcut', { action: 'notifications' });
});

// Context Menu
function openContextMenu(item, anchorBtn) {
  activeCtxItem = item;
  ctxTitle.textContent = item.name;
  ctxOpen.textContent = item.running ? 'Focus / Minimize' : 'Open';
  ctxNew.classList.toggle('hidden', !item.target);
  ctxPin.textContent = item.pinned ? 'Unpin from Dock' : 'Pin to Dock';
  ctxClose.classList.toggle('hidden', !item.running);

  const r = anchorBtn.getBoundingClientRect();
  const menuW = 192;
  const left = Math.max(12, Math.min(window.innerWidth - menuW - 12, r.left + r.width / 2 - menuW / 2));
  contextMenu.style.left = `${left}px`;
  contextMenu.style.bottom = '86px';
  contextMenu.style.top = 'auto';
  contextMenu.showPopover();
}

ctxOpen.addEventListener('click', () => {
  contextMenu.hidePopover();
  if (!activeCtxItem) return;
  if (activeCtxItem.running && activeCtxItem.hwnds?.length) {
    invoke('focus_or_toggle_window', { hwnd: activeCtxItem.hwnds[0] });
  } else {
    invoke('launch_app', { target: activeCtxItem.target, args: activeCtxItem.args || null });
  }
});

ctxNew.addEventListener('click', () => {
  contextMenu.hidePopover();
  if (!activeCtxItem?.target) return;
  invoke('launch_app', { target: activeCtxItem.target, args: activeCtxItem.args || null });
});

ctxPin.addEventListener('click', async () => {
  contextMenu.hidePopover();
  if (!activeCtxItem) return;
  if (activeCtxItem.pinned) {
    await invoke('unpin_app', { id: activeCtxItem.id });
  } else {
    await invoke('pin_app', {
      name: activeCtxItem.name,
      target: activeCtxItem.target,
      matchExe: activeCtxItem.match_exe,
    });
  }
});

ctxClose.addEventListener('click', () => {
  contextMenu.hidePopover();
  if (!activeCtxItem?.hwnds?.length) return;
  for (const hwnd of activeCtxItem.hwnds) {
    invoke('close_window', { hwnd });
  }
});

ctxQuit.addEventListener('click', () => {
  contextMenu.hidePopover();
  invoke('quit_app');
});

// Spotlight Quick Search
async function runSearch(query) {
  searchMatches = await invoke('search_apps', { query });
  searchSelectedIdx = 0;
  renderSearchResults();
}

function renderSearchResults() {
  searchResultsEl.innerHTML = '';
  if (!searchMatches.length) {
    const empty = document.createElement('div');
    empty.className = 'search-empty';
    empty.textContent = 'No matching apps found. Try Win+S for full Windows Search.';
    searchResultsEl.appendChild(empty);
    return;
  }

  searchMatches.forEach((app, idx) => {
    const row = document.createElement('button');
    row.className = 'search-row' + (idx === searchSelectedIdx ? ' selected' : '');
    row.type = 'button';
    row.setAttribute('role', 'option');

    if (app.icon) {
      const img = document.createElement('img');
      img.src = app.icon;
      img.alt = '';
      row.appendChild(img);
    }

    const span = document.createElement('span');
    span.textContent = app.name;
    row.appendChild(span);

    row.addEventListener('click', () => launchSearchResult(app));
    searchResultsEl.appendChild(row);
  });
}

function launchSearchResult(app) {
  searchPopover.hidePopover();
  invoke('launch_app', { target: app.path, args: null });
}

searchPill.addEventListener('click', async () => {
  if (searchPopover.matches(':popover-open')) {
    searchPopover.hidePopover();
    return;
  }
  searchInput.value = '';
  searchPopover.showPopover();
  await getCurrentWindow().setFocus().catch(() => {});
  searchInput.focus();
  runSearch('');
});

searchInput.addEventListener('input', () => runSearch(searchInput.value));

searchInput.addEventListener('keydown', (e) => {
  if (e.isComposing) return;
  if (e.key === 'ArrowDown') {
    e.preventDefault();
    searchSelectedIdx = Math.min(searchMatches.length - 1, searchSelectedIdx + 1);
    renderSearchResults();
  } else if (e.key === 'ArrowUp') {
    e.preventDefault();
    searchSelectedIdx = Math.max(0, searchSelectedIdx - 1);
    renderSearchResults();
  } else if (e.key === 'Enter' && searchMatches[searchSelectedIdx]) {
    e.preventDefault();
    launchSearchResult(searchMatches[searchSelectedIdx]);
  }
});

winSearchBtn.addEventListener('click', () => {
  searchPopover.hidePopover();
  invoke('trigger_shortcut', { action: 'search' });
});

for (const pop of [searchPopover, contextMenu]) {
  pop.addEventListener('toggle', () => {
    requestAnimationFrame(reportHitRects);
    setTimeout(reportHitRects, 60);
  });
}

new ResizeObserver(reportHitRects).observe(dockBar);

async function init() {
  updateCalendarIcon();
  setInterval(updateCalendarIcon, 60 * 1000);

  const state = await invoke('get_dock_state');
  renderDock(state);

  listen('dock-update', (ev) => renderDock(ev.payload));

  reportHitRects();
  setTimeout(reportHitRects, 250);
}

init();
