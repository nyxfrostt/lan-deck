(() => {
  const TOKEN_KEY = 'lan_deck_token';
  const HAPTICS_KEY = 'lan_deck_haptics';
  const WAKELOCK_KEY = 'lan_deck_wakelock';
  const PAGE_KEY = 'lan_deck_active_page';

  const SVG_ICONS = {
    cpu: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="4" y="4" width="16" height="16" rx="2"/><rect x="9" y="9" width="6" height="6"/><path d="M9 1v3m6-3v3M9 20v3m6-3v3M20 9h3m-3 6h3M1 9h3m-3 6h3"/></svg>',
    ram: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="2" y="6" width="20" height="10" rx="2"/><path d="M6 10h2m4 0h2m4 0h0M6 16v3m4-3v3m4-3v3m4-3v3"/></svg>',
    clock: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="10"/><polyline points="12 6 12 12 16 14"/></svg>',
    play: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polygon points="6 4 20 12 6 20 6 4"/></svg>',
    next: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polygon points="5 4 15 12 5 20 5 4"/><line x1="19" y1="5" x2="19" y2="19"/></svg>',
    prev: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polygon points="19 20 9 12 19 4 19 20"/><line x1="5" y1="19" x2="5" y2="5"/></svg>',
    vol_up: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5"/><path d="M15.54 8.46a5 5 0 0 1 0 7.07"/><path d="M19.07 4.93a10 10 0 0 1 0 14.14"/></svg>',
    vol_down: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5"/><path d="M15.54 8.46a5 5 0 0 1 0 7.07"/></svg>',
    mute: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5"/><line x1="23" y1="9" x2="17" y2="15"/><line x1="17" y1="9" x2="23" y2="15"/></svg>',
    terminal: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="4 17 10 11 4 5"/><line x1="12" y1="19" x2="20" y2="19"/></svg>',
    globe: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="10"/><line x1="2" y1="12" x2="22" y2="12"/><path d="M12 2a15.3 15.3 0 0 1 4 10 15.3 15.3 0 0 1-4 10 15.3 15.3 0 0 1-4-10 15.3 15.3 0 0 1 4-10z"/></svg>',
  };

  const state = {
    token: '',
    ws: null,
    reconnectTimer: null,
    reconnectDelay: 1000,
    config: { grid: { cols: 4, rows: 3 }, pages: [] },
    activePageId: localStorage.getItem(PAGE_KEY) || '',
    telemetry: { cpu_percent: 0, ram_used_gb: 0, ram_total_gb: 0, ram_percent: 0 },
    hapticsEnabled: localStorage.getItem(HAPTICS_KEY) !== 'false',
    wakeLockEnabled: localStorage.getItem(WAKELOCK_KEY) === 'true',
    wakeLockSentinel: null,
    toastTimer: null,
  };

  const dom = {
    statusDot: document.getElementById('status-dot'),
    statusText: document.getElementById('status-text'),
    tileGrid: document.getElementById('tile-grid'),
    pageTabs: document.getElementById('page-tabs'),
    btnWakeLock: document.getElementById('btn-wakelock'),
    btnHaptics: document.getElementById('btn-haptics'),
    btnReload: document.getElementById('btn-reload'),
    btnToken: document.getElementById('btn-token'),
    toast: document.getElementById('toast'),
    authModal: document.getElementById('auth-modal'),
    authForm: document.getElementById('auth-form'),
    authCancel: document.getElementById('auth-cancel'),
    tokenInput: document.getElementById('token-input'),
  };

  function init() {
    extractTokenFromUrl();
    syncControlButtons();
    bindEvents();

    if (state.wakeLockEnabled) {
      acquireWakeLock(true);
    }

    if (state.token) {
      connectWebSocket();
    } else {
      setStatus('disconnected', 'Brak tokenu');
      openAuthModal();
    }

    setInterval(updateClockWidgets, 1000);
  }

  function extractTokenFromUrl() {
    const params = new URLSearchParams(window.location.search);
    const urlToken = params.get('token');
    if (urlToken && urlToken.trim()) {
      state.token = urlToken.trim();
      localStorage.setItem(TOKEN_KEY, state.token);
      params.delete('token');
      const cleanUrl = window.location.pathname + (params.toString() ? `?${params}` : '');
      window.history.replaceState({}, '', cleanUrl);
    } else {
      state.token = localStorage.getItem(TOKEN_KEY) || '';
    }
  }

  function bindEvents() {
    dom.btnHaptics.addEventListener('click', () => {
      state.hapticsEnabled = !state.hapticsEnabled;
      localStorage.setItem(HAPTICS_KEY, String(state.hapticsEnabled));
      syncControlButtons();
      if (state.hapticsEnabled) vibrate(15);
      showToast(state.hapticsEnabled ? 'Wibracje włączone' : 'Wibracje wyłączone');
    });

    dom.btnWakeLock.addEventListener('click', async () => {
      state.wakeLockEnabled = !state.wakeLockEnabled;
      localStorage.setItem(WAKELOCK_KEY, String(state.wakeLockEnabled));
      if (state.wakeLockEnabled) {
        await acquireWakeLock(false);
      } else {
        await releaseWakeLock();
        showToast('Wake Lock wyłączony');
      }
      syncControlButtons();
    });

    dom.btnReload.addEventListener('click', () => {
      if (!state.ws || state.ws.readyState !== WebSocket.OPEN) {
        showToast('Brak połączenia z serwerem', true);
        return;
      }
      dom.btnReload.classList.add('spinning');
      vibrate(10);
      sendMessage({ type: 'reload_config', request_id: String(Date.now()) });
    });

    dom.btnToken.addEventListener('click', () => openAuthModal());
    dom.authCancel.addEventListener('click', () => closeAuthModal());

    dom.authForm.addEventListener('submit', (event) => {
      event.preventDefault();
      const entered = dom.tokenInput.value.trim();
      if (!entered) return;
      state.token = entered;
      localStorage.setItem(TOKEN_KEY, entered);
      closeAuthModal();
      reconnectNow();
    });

    document.addEventListener('visibilitychange', () => {
      if (document.visibilityState === 'visible') {
        if (state.wakeLockEnabled) {
          acquireWakeLock(true);
        }
        if (state.token && (!state.ws || state.ws.readyState !== WebSocket.OPEN)) {
          reconnectNow();
        }
      }
    });

    window.addEventListener('online', () => {
      if (state.token) reconnectNow();
    });
  }

  function syncControlButtons() {
    dom.btnHaptics.classList.toggle('active', state.hapticsEnabled);
    dom.btnHaptics.setAttribute('aria-pressed', String(state.hapticsEnabled));

    const wakeActive = state.wakeLockEnabled && Boolean(state.wakeLockSentinel);
    dom.btnWakeLock.classList.toggle('active', wakeActive || state.wakeLockEnabled);
    dom.btnWakeLock.setAttribute('aria-pressed', String(state.wakeLockEnabled));
  }

  async function acquireWakeLock(silent) {
    if (!('wakeLock' in navigator)) {
      state.wakeLockEnabled = false;
      localStorage.setItem(WAKELOCK_KEY, 'false');
      syncControlButtons();
      if (!silent) showToast('Wake Lock nie jest wspierany przez tę przeglądarkę', true);
      return;
    }

    try {
      state.wakeLockSentinel = await navigator.wakeLock.request('screen');
      state.wakeLockSentinel.addEventListener('release', () => {
        state.wakeLockSentinel = null;
        syncControlButtons();
      });
      syncControlButtons();
      if (!silent) showToast('Ekran pozostanie włączony (Wake Lock)');
    } catch (err) {
      if (!silent) showToast('Nie udało się włączyć Wake Lock', true);
    }
  }

  async function releaseWakeLock() {
    if (state.wakeLockSentinel) {
      try {
        await state.wakeLockSentinel.release();
      } catch (_) {
        // Ignore release errors
      }
      state.wakeLockSentinel = null;
    }
  }

  function setStatus(kind, label) {
    dom.statusDot.className = `status-dot ${kind}`;
    dom.statusText.textContent = label;
  }

  function connectWebSocket() {
    clearTimeout(state.reconnectTimer);
    if (state.ws) {
      try { state.ws.close(); } catch (_) {}
      state.ws = null;
    }

    const proto = window.location.protocol === 'https:' ? 'wss:' : 'ws:';
    const url = `${proto}//${window.location.host}/ws?token=${encodeURIComponent(state.token)}`;

    setStatus('connecting', 'Łączenie…');
    const ws = new WebSocket(url);
    state.ws = ws;

    let opened = false;

    ws.addEventListener('open', () => {
      opened = true;
      state.reconnectDelay = 1000;
      setStatus('connected', 'Połączono');
    });

    ws.addEventListener('message', (event) => {
      try {
        const msg = JSON.parse(event.data);
        handleServerMessage(msg);
      } catch (err) {
        console.error('Invalid WS payload:', err);
      }
    });

    ws.addEventListener('close', () => {
      dom.btnReload.classList.remove('spinning');
      if (!opened) {
        verifyAuthFailure();
      }
      setStatus('disconnected', 'Rozłączono');
      scheduleReconnect();
    });

    ws.addEventListener('error', () => {
      ws.close();
    });
  }

  async function verifyAuthFailure() {
    try {
      const res = await fetch(`/api/config?token=${encodeURIComponent(state.token)}`);
      if (res.status === 401) {
        setStatus('disconnected', 'Błędny token (401)');
        showToast('Token odrzucony (401) — wpisz poprawny PIN', true);
        openAuthModal();
      }
    } catch (_) {
      // Network unreachable; standard reconnect will handle it.
    }
  }

  function scheduleReconnect() {
    clearTimeout(state.reconnectTimer);
    state.reconnectTimer = setTimeout(() => {
      if (state.token) {
        connectWebSocket();
      }
    }, state.reconnectDelay);
    state.reconnectDelay = Math.min(state.reconnectDelay * 1.6, 8000);
  }

  function reconnectNow() {
    state.reconnectDelay = 1000;
    connectWebSocket();
  }

  function sendMessage(payload) {
    if (state.ws && state.ws.readyState === WebSocket.OPEN) {
      state.ws.send(JSON.stringify(payload));
      return true;
    }
    return false;
  }

  function handleServerMessage(msg) {
    switch (msg.type) {
      case 'config':
        state.config = { grid: msg.grid, pages: msg.pages || [] };
        if (!state.config.pages.some((p) => p.id === state.activePageId)) {
          state.activePageId = state.config.pages[0]?.id || '';
        }
        renderTabs();
        renderActivePage();
        break;
      case 'telemetry':
        if (msg.data) {
          state.telemetry = msg.data;
          updateTelemetryWidgets();
        }
        break;
      case 'action_result':
        handleActionResult(msg);
        break;
      case 'reload_result':
        dom.btnReload.classList.remove('spinning');
        showToast(msg.message, msg.status !== 'ok');
        vibrate(msg.status === 'ok' ? 18 : [20, 40, 20]);
        break;
      default:
        break;
    }
  }

  function handleActionResult(msg) {
    const tileEl = dom.tileGrid.querySelector(`[data-tile-id="${CSS.escape(msg.tile_id)}"]`);
    if (tileEl) {
      const cls = msg.status === 'ok' ? 'feedback-ok' : 'feedback-error';
      tileEl.classList.remove('feedback-ok', 'feedback-error');
      void tileEl.offsetWidth;
      tileEl.classList.add(cls);
    }

    if (msg.status !== 'ok') {
      vibrate([25, 45, 25]);
      showToast(msg.message || 'Błąd wykonania akcji', true);
    }
  }

  function renderTabs() {
    dom.pageTabs.innerHTML = '';
    for (const page of state.config.pages) {
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.className = `tab-btn${page.id === state.activePageId ? ' active' : ''}`;
      btn.textContent = page.icon ? `${page.icon} ${page.name}` : page.name;
      btn.addEventListener('click', () => {
        if (state.activePageId === page.id) return;
        state.activePageId = page.id;
        localStorage.setItem(PAGE_KEY, page.id);
        vibrate(10);
        renderTabs();
        renderActivePage();
      });
      dom.pageTabs.appendChild(btn);
    }
  }

  function renderActivePage() {
    const page = state.config.pages.find((p) => p.id === state.activePageId);
    dom.tileGrid.innerHTML = '';
    if (!page) return;

    const cols = page.cols || state.config.grid.cols || 4;
    const rows = page.rows || state.config.grid.rows || 3;
    dom.tileGrid.style.setProperty('--cols', String(cols));
    dom.tileGrid.style.setProperty('--rows', String(rows));

    for (const tile of page.tiles) {
      const el = tile.type === 'widget' ? createWidgetTile(tile) : createActionTile(tile);
      dom.tileGrid.appendChild(el);
    }

    updateTelemetryWidgets();
    updateClockWidgets();
  }

  function renderIcon(iconStr) {
    if (!iconStr) return '';
    if (iconStr.startsWith('svg:')) {
      const key = iconStr.slice(4);
      return SVG_ICONS[key] || '';
    }
    return escapeHtml(iconStr);
  }

  function createActionTile(tile) {
    const btn = document.createElement('button');
    btn.type = 'button';
    btn.className = 'tile';
    btn.dataset.tileId = tile.id;
    btn.style.setProperty('--tile-color', tile.color || '#27272a');

    btn.innerHTML = `
      <div class="tile-icon">${renderIcon(tile.icon)}</div>
      <div class="tile-label">${escapeHtml(tile.label)}</div>
    `;

    btn.addEventListener('click', () => {
      vibrate(15);
      if (!sendMessage({ type: 'trigger_tile', tile_id: tile.id, request_id: String(Date.now()) })) {
        btn.classList.add('feedback-error');
        showToast('Brak połączenia z komputerem', true);
      }
    });

    return btn;
  }

  function createWidgetTile(tile) {
    const div = document.createElement('div');
    div.className = 'tile is-widget';
    div.dataset.tileId = tile.id;
    div.dataset.widgetMetric = tile.metric;
    div.style.setProperty('--tile-color', tile.color || '#18181b');

    const hasBar = tile.metric === 'cpu_usage' || tile.metric === 'ram_usage';
    div.innerHTML = `
      <div class="widget-header">
        <span>${escapeHtml(tile.label)}</span>
        <span>${renderIcon(tile.icon)}</span>
      </div>
      <div class="widget-value">--</div>
      ${
        hasBar
          ? '<div class="widget-sub"></div><div class="widget-bar"><div class="widget-bar-fill"></div></div>'
          : '<div class="widget-sub"></div>'
      }
    `;

    return div;
  }

  function updateTelemetryWidgets() {
    const { cpu_percent, ram_used_gb, ram_total_gb, ram_percent } = state.telemetry;

    dom.tileGrid.querySelectorAll('[data-widget-metric="cpu_usage"]').forEach((el) => {
      const val = el.querySelector('.widget-value');
      const sub = el.querySelector('.widget-sub');
      const bar = el.querySelector('.widget-bar-fill');
      if (val) val.textContent = `${Math.round(cpu_percent)}%`;
      if (sub) sub.textContent = 'Obciążenie';
      if (bar) {
        bar.style.width = `${Math.min(100, Math.max(0, cpu_percent))}%`;
        bar.classList.toggle('high', cpu_percent >= 80);
      }
    });

    dom.tileGrid.querySelectorAll('[data-widget-metric="ram_usage"]').forEach((el) => {
      const val = el.querySelector('.widget-value');
      const sub = el.querySelector('.widget-sub');
      const bar = el.querySelector('.widget-bar-fill');
      if (val) val.textContent = `${Math.round(ram_percent)}%`;
      if (sub) sub.textContent = `${ram_used_gb.toFixed(1)} / ${ram_total_gb.toFixed(0)} GB`;
      if (bar) {
        bar.style.width = `${Math.min(100, Math.max(0, ram_percent))}%`;
        bar.classList.toggle('high', ram_percent >= 85);
      }
    });
  }

  function updateClockWidgets() {
    const now = new Date();
    const timeStr = now.toLocaleTimeString('pl-PL', { hour: '2-digit', minute: '2-digit' });
    const dateStr = now.toLocaleDateString('pl-PL', { weekday: 'short', day: '2-digit', month: '2-digit' });

    dom.tileGrid.querySelectorAll('[data-widget-metric="clock"]').forEach((el) => {
      const val = el.querySelector('.widget-value');
      const sub = el.querySelector('.widget-sub');
      if (val) val.textContent = timeStr;
      if (sub) sub.textContent = dateStr;
    });
  }

  function openAuthModal() {
    dom.tokenInput.value = state.token || '';
    dom.authModal.classList.remove('hidden');
    setTimeout(() => dom.tokenInput.focus(), 50);
  }

  function closeAuthModal() {
    dom.authModal.classList.add('hidden');
  }

  function vibrate(pattern) {
    if (state.hapticsEnabled && typeof navigator.vibrate === 'function') {
      try {
        navigator.vibrate(pattern);
      } catch (_) {}
    }
  }

  function showToast(text, isError = false) {
    clearTimeout(state.toastTimer);
    dom.toast.textContent = text;
    dom.toast.classList.toggle('error', isError);
    dom.toast.classList.add('visible');
    state.toastTimer = setTimeout(() => {
      dom.toast.classList.remove('visible');
    }, 2600);
  }

  function escapeHtml(str) {
    return String(str)
      .replace(/&/g, '&amp;')
      .replace(/</g, '&lt;')
      .replace(/>/g, '&gt;')
      .replace(/"/g, '&quot;');
  }

  init();
})();
