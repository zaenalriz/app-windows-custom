const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const pillEl = document.getElementById('topbar-pill');
const cpuValEl = document.getElementById('cpu-val');
const ramValEl = document.getElementById('ram-val');
const popCpuEl = document.getElementById('pop-cpu');
const popCpuBarEl = document.getElementById('pop-cpu-bar');
const popRamEl = document.getElementById('pop-ram');
const popRamBarEl = document.getElementById('pop-ram-bar');
const popBatteryRow = document.getElementById('pop-battery-row');
const popBatteryEl = document.getElementById('pop-battery');

const weatherIconEl = document.getElementById('weather-icon');
const weatherTempEl = document.getElementById('weather-temp');
const popWeatherCity = document.getElementById('pop-weather-city');
const popWeatherBigTemp = document.getElementById('pop-weather-big-temp');
const popWeatherCond = document.getElementById('pop-weather-cond');
const cityForm = document.getElementById('city-form');
const cityInput = document.getElementById('city-input');
const weatherRefreshBtn = document.getElementById('weather-refresh-btn');

const appBadgesEl = document.getElementById('app-badges');
const statusIconEl = document.getElementById('status-icon');
const volumeIconEl = document.getElementById('volume-icon');
const volumeBtn = document.getElementById('volume-btn');
const volSlider = document.getElementById('vol-slider');
const popVolVal = document.getElementById('pop-vol-val');
const muteToggleBtn = document.getElementById('mute-toggle-btn');

const clockTextEl = document.getElementById('clock-text');
const taskbarBadge = document.getElementById('taskbar-pill-badge');
const searchPillBadge = document.getElementById('search-pill-badge');

const popovers = Array.from(document.querySelectorAll('[popover]'));

let currentStats = {
  cpu_percent: 0,
  ram_percent: 0,
  ram_used_gb: 0,
  ram_total_gb: 0,
  volume: 50,
  muted: false,
  online: true,
  has_battery: false,
  battery_percent: 100,
  battery_charging: false,
};

let taskbarHidden = true;
let showSearchPill = true;

function reportHitRects() {
  const rects = [];
  const pillRect = pillEl.getBoundingClientRect();
  if (pillRect.width > 0 && pillRect.height > 0) {
    rects.push({ x: pillRect.left, y: pillRect.top, w: pillRect.width, h: pillRect.height });
  }
  for (const pop of popovers) {
    if (pop.matches(':popover-open')) {
      const r = pop.getBoundingClientRect();
      if (r.width > 0 && r.height > 0) {
        rects.push({ x: r.left, y: r.top, w: r.width, h: r.height });
      }
    }
  }
  invoke('update_hit_rects', { windowLabel: 'topbar', rects }).catch(() => {});
}

function weatherSvg(kind) {
  switch (kind) {
    case 'moon':
      return `<svg width="14" height="14" viewBox="0 0 24 24" fill="currentColor"><path d="M21 12.79A9 9 0 1 1 11.21 3a7 7 0 0 0 9.79 9.79Z"/></svg>`;
    case 'sun':
      return `<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><circle cx="12" cy="12" r="4" fill="currentColor"/><path d="M12 2v2M12 20v2M4.93 4.93l1.41 1.41M17.66 17.66l1.41 1.41M2 12h2M20 12h2M4.93 19.07l1.41-1.41M17.66 6.34l1.41-1.41"/></svg>`;
    case 'rain':
      return `<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="#85c4ff" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M4 14.9A7 7 0 1 1 15.7 8h1.8a4.5 4.5 0 0 1 2.5 8.2"/><path d="M8 19v2M12 19v2M16 19v2"/></svg>`;
    case 'storm':
      return `<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="#ffd166" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M6 16.3A7 7 0 1 1 15.7 8h1.8a4.5 4.5 0 0 1 2 8.5"/><path d="m13 12-3 5h4l-3 5"/></svg>`;
    case 'snow':
      return `<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="#d9ecff" stroke-width="2" stroke-linecap="round"><path d="M12 2v20M2 12h20M4.9 4.9l14.2 14.2M19.1 4.9 4.9 19.1"/></svg>`;
    default:
      return `<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="#cfd8ec" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M17.5 19H9a7 7 0 1 1 6.7-9h1.8a4.5 4.5 0 1 1 0 9Z"/></svg>`;
  }
}

function volumeSvg(vol, muted) {
  if (muted || vol === 0) {
    return `<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="#ff8288" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M11 5 6 9H2v6h4l5 4V5Z"/><line x1="22" y1="9" x2="16" y2="15"/><line x1="16" y1="9" x2="22" y2="15"/></svg>`;
  }
  if (vol < 45) {
    return `<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M11 5 6 9H2v6h4l5 4V5Z"/><path d="M15.54 8.46a5 5 0 0 1 0 7.07"/></svg>`;
  }
  return `<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M11 5 6 9H2v6h4l5 4V5Z"/><path d="M15.54 8.46a5 5 0 0 1 0 7.07"/><path d="M19.07 4.93a10 10 0 0 1 0 14.14"/></svg>`;
}

function statusSvg(stats) {
  if (stats.has_battery) {
    const color = stats.battery_charging ? '#68e39e' : stats.battery_percent <= 20 ? '#ff6b72' : 'currentColor';
    const fillW = Math.max(1, Math.round((stats.battery_percent / 100) * 12));
    return `<svg width="16" height="15" viewBox="0 0 24 24" fill="none" stroke="${color}" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><rect x="2" y="7" width="16" height="10" rx="2"/><rect x="4" y="9" width="${fillW}" height="6" rx="1" fill="${color}" stroke="none"/><path d="M22 11v2"/></svg>`;
  }
  if (!stats.online) {
    return `<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="#ff8288" stroke-width="2" stroke-linecap="round"><path d="M2 8.82a15 15 0 0 1 20 0"/><path d="M5 12.86a10 10 0 0 1 14 0"/><line x1="2" y1="2" x2="22" y2="22"/></svg>`;
  }
  // Headset / Audio ready icon matching reference bar
  return `<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M3 14h3a2 2 0 0 1 2 2v3a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-7a9 9 0 0 1 18 0v7a2 2 0 0 1-2 2h-1a2 2 0 0 1-2-2v-3a2 2 0 0 1 2-2h3"/></svg>`;
}

function updateClock() {
  const now = new Date();
  const days = ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'];
  const day = days[now.getDay()];
  const month = now.getMonth() + 1;
  const date = now.getDate();
  let hours = now.getHours();
  const mins = String(now.getMinutes()).padStart(2, '0');
  const ampm = hours >= 12 ? 'PM' : 'AM';
  hours = hours % 12 || 12;
  clockTextEl.textContent = `${day} ${month}/${date} · ${hours}:${mins} ${ampm}`;
}

function renderStats(stats) {
  currentStats = stats;
  cpuValEl.textContent = `${stats.cpu_percent}%`;
  ramValEl.textContent = `${stats.ram_percent}%`;

  popCpuEl.textContent = `${stats.cpu_percent}%`;
  popCpuBarEl.style.width = `${stats.cpu_percent}%`;
  popRamEl.textContent = `${stats.ram_used_gb.toFixed(1)} / ${stats.ram_total_gb.toFixed(1)} GB`;
  popRamBarEl.style.width = `${stats.ram_percent}%`;

  if (stats.has_battery) {
    popBatteryRow.classList.remove('hidden');
    popBatteryEl.textContent = `${stats.battery_percent}%${stats.battery_charging ? ' ⚡' : ''}`;
  } else {
    popBatteryRow.classList.add('hidden');
  }

  statusIconEl.innerHTML = statusSvg(stats);
  renderVolume(stats.volume, stats.muted);
}

function renderVolume(vol, muted) {
  volumeIconEl.innerHTML = volumeSvg(vol, muted);
  volSlider.value = String(vol);
  popVolVal.textContent = muted ? 'Muted' : `${vol}%`;
  muteToggleBtn.textContent = muted ? 'Unmute' : 'Mute';
}

function renderWeather(info) {
  weatherIconEl.innerHTML = weatherSvg(info.icon_kind);
  weatherTempEl.textContent = `${info.temp_c}°`;
  popWeatherCity.textContent = info.city || 'Local Weather';
  popWeatherBigTemp.textContent = `${info.temp_c}°C`;
  popWeatherCond.textContent = info.condition;
  requestAnimationFrame(reportHitRects);
}

function renderBadges(badges) {
  appBadgesEl.innerHTML = '';
  for (const b of badges.slice(0, 3)) {
    const btn = document.createElement('button');
    btn.className = 'app-badge-btn';
    btn.type = 'button';
    btn.title = b.name;
    btn.setAttribute('aria-label', b.name);
    if (b.icon) {
      const img = document.createElement('img');
      img.src = b.icon;
      img.alt = b.name;
      btn.appendChild(img);
    } else {
      btn.textContent = b.name.slice(0, 1);
    }
    btn.addEventListener('click', () => {
      invoke('focus_or_toggle_window', { hwnd: b.hwnd }).catch(() => {});
    });
    appBadgesEl.appendChild(btn);
  }
  requestAnimationFrame(reportHitRects);
}

function updateToggleBadges() {
  taskbarBadge.textContent = taskbarHidden ? 'ON' : 'OFF';
  taskbarBadge.classList.toggle('on', taskbarHidden);
  searchPillBadge.textContent = showSearchPill ? 'ON' : 'OFF';
  searchPillBadge.classList.toggle('on', showSearchPill);
}

async function loadWeather(force = false) {
  try {
    const info = await invoke('get_weather', { city: null, force });
    renderWeather(info);
  } catch {
    weatherIconEl.innerHTML = weatherSvg('moon');
    weatherTempEl.textContent = '--°';
    popWeatherCond.textContent = 'Offline / Retry';
  }
}

// Event listeners
volumeBtn.addEventListener('wheel', async (e) => {
  e.preventDefault();
  const delta = e.deltaY < 0 ? 4 : -4;
  const next = Math.max(0, Math.min(100, currentStats.volume + delta));
  const [vol, muted] = await invoke('set_volume', { percent: next });
  currentStats.volume = vol;
  currentStats.muted = muted;
  renderVolume(vol, muted);
});

volSlider.addEventListener('input', async () => {
  const next = Number(volSlider.value);
  const [vol, muted] = await invoke('set_volume', { percent: next });
  currentStats.volume = vol;
  currentStats.muted = muted;
  renderVolume(vol, muted);
});

muteToggleBtn.addEventListener('click', async () => {
  const [vol, muted] = await invoke('toggle_mute');
  currentStats.volume = vol;
  currentStats.muted = muted;
  renderVolume(vol, muted);
});

document.getElementById('status-btn').addEventListener('click', () => {
  invoke('trigger_shortcut', { action: 'quick_settings' });
});

document.getElementById('notif-btn').addEventListener('click', () => {
  invoke('trigger_shortcut', { action: 'notifications' });
});

document.getElementById('clock-btn').addEventListener('click', () => {
  invoke('trigger_shortcut', { action: 'notifications' });
});

weatherRefreshBtn.addEventListener('click', () => loadWeather(true));

cityForm.addEventListener('submit', async (e) => {
  e.preventDefault();
  popWeatherCond.textContent = 'Updating...';
  try {
    const info = await invoke('set_weather_city', { city: cityInput.value });
    renderWeather(info);
  } catch {
    popWeatherCond.textContent = 'City not found';
  }
});

document.getElementById('toggle-taskbar-btn').addEventListener('click', async () => {
  taskbarHidden = await invoke('set_hide_taskbar', { hide: !taskbarHidden });
  updateToggleBadges();
});

document.getElementById('toggle-search-pill-btn').addEventListener('click', async () => {
  showSearchPill = await invoke('set_show_search_pill', { show: !showSearchPill });
  updateToggleBadges();
});

document.getElementById('open-quick-settings-btn').addEventListener('click', () => {
  document.getElementById('menu-popover').hidePopover();
  invoke('trigger_shortcut', { action: 'quick_settings' });
});

document.getElementById('open-task-view-btn').addEventListener('click', () => {
  document.getElementById('menu-popover').hidePopover();
  invoke('trigger_shortcut', { action: 'task_view' });
});

document.getElementById('open-win-settings-btn').addEventListener('click', () => {
  document.getElementById('menu-popover').hidePopover();
  invoke('launch_app', { target: 'ms-settings:', args: null });
});

document.getElementById('quit-restore-btn').addEventListener('click', () => {
  invoke('quit_app');
});

// Track popover open/close to dynamically adjust Win32 click-through regions
for (const pop of popovers) {
  pop.addEventListener('toggle', () => {
    requestAnimationFrame(reportHitRects);
    setTimeout(reportHitRects, 60);
  });
}

// Right-click anywhere on topbar pill opens the StepAside menu
pillEl.addEventListener('contextmenu', (e) => {
  e.preventDefault();
  const menu = document.getElementById('menu-popover');
  menu.togglePopover();
});

new ResizeObserver(reportHitRects).observe(pillEl);

async function init() {
  updateClock();
  setInterval(updateClock, 1000);

  weatherIconEl.innerHTML = weatherSvg('moon');

  const [stats, dockState, badges] = await Promise.all([
    invoke('get_system_stats'),
    invoke('get_dock_state'),
    invoke('get_topbar_badges'),
  ]);
  renderStats(stats);
  renderBadges(badges);

  taskbarHidden = dockState.taskbar_hidden;
  showSearchPill = dockState.config.show_search_pill;
  cityInput.value = dockState.config.weather_city || '';
  updateToggleBadges();

  loadWeather(false);
  setInterval(() => loadWeather(true), 15 * 60 * 1000);

  listen('stats-update', (ev) => renderStats(ev.payload));
  listen('topbar-badges', (ev) => renderBadges(ev.payload));
  listen('taskbar-state', (ev) => {
    taskbarHidden = Boolean(ev.payload);
    updateToggleBadges();
  });
  listen('weather-update', (ev) => renderWeather(ev.payload));

  reportHitRects();
  setTimeout(reportHitRects, 250);
}

init();
