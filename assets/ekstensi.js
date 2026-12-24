// Penyesuai Aura untuk ekstensi. Di WebView2 setiap tab adalah "jendela" tersendiri dan popup ekstensi
// dihitung sebagai tab, jadi tanpa ini ekstensi mengira popup-nya sendiri adalah halaman yang sedang dibuka.
(() => {
  if (self.location.protocol !== 'chrome-extension:') return;
  const c = globalThis.chrome;
  if (!c?.runtime?.getManifest || c.runtime.__aura) return;
  try { Object.defineProperty(c.runtime, '__aura', { value: true }); } catch { return; }
  const KLIK = c.runtime.getURL('aura-klik.html');

  // Halaman pembawa pesan "ikon diklik" untuk ekstensi tanpa popup. Isi kosongnya supaya
  // pendengar milik ekstensi yang memeriksa method/type/action tidak tersandung.
  // Dengan hash #cmd=<nama>, pesannya adalah perintah papan ketik manifest.
  if (self.document && self.location.href.split('#')[0] === KLIK) {
    const hp = new URLSearchParams(self.location.hash.slice(1));
    const cmd = hp.get('cmd'), data = hp.get('d');
    const msg = data ? { aura: 'bridge', data: JSON.parse(data) }
      : cmd ? { aura: 'command', name: cmd } : { aura: 'klik', method: '', type: '', action: '' };
    c.runtime.sendMessage(msg).catch(() => {}).finally(() => self.close());
    return;
  }
  // Halaman sinyal panel/popup: Aura sudah menerima sinyalnya dari navigasi
  // ini, jadi halaman kecilnya langsung menutup diri.
  if (self.document && /\/aura-(panel|popup|bridge)\.html$/.test(self.location.pathname)) {
    setTimeout(() => self.close(), 30);
    return;
  }
  // Pengganti chrome.userScripts, yang tidak tersedia di WebView2. Berkas didaftarkan sebagai skrip konten
  // biasa; teks disimpan di sini dan diambil `aura-kode.js` di tiap halaman. Lihat `aura-skrip.js`.
  const S = c.scripting;
  if (c.runtime.getManifest().permissions?.includes('userScripts') && S?.registerContentScripts && !c.userScripts) {
    const PRE = 'aura-us:', KODE = 'aura-kode', RUN = 'aura-skrip.js', BOX = 'https://aura.invalid/us';
    const box = async () => (await caches.open('aura')).match(BOX).then(r => (r ? r.json() : [])).catch(() => []);
    const save = async l => (await caches.open('aura')).put(BOX, new Response(JSON.stringify(l)));
    let lock = Promise.resolve();
    const turn = f => (lock = lock.catch(() => {}).then(f));
    const isFile = s => s.js.every(j => j.file);
    const glob = g => new RegExp('^' + g.replace(/[.+^${}()|[\]\\]/g, '\\$&').replace(/\*/g, '.*').replace(/\?/g, '.') + '$');
    const match = (p, url) => {
      if (p === '<all_urls>') return /^(https?|file|ftp):/.test(url);
      const m = /^(\*|[a-z]+):\/\/(\*|(?:\*\.)?[^/*]*)(\/.*)$/i.exec(p), u = new URL(url);
      if (!m) return false;
      const host = m[2] === '*' || (m[2].startsWith('*.') ? u.hostname === m[2].slice(2) || u.hostname.endsWith(m[2].slice(1)) : m[2] === u.hostname || m[2] === u.host);
      return (m[1] === '*' ? /^https?:$/.test(u.protocol) : u.protocol === m[1] + ':') && host && glob(m[3]).test(u.pathname + u.search);
    };
    const hits = (s, url, top) => {
      const inc = s.matches || [], g = s.includeGlobs || [];
      return (top || s.allFrames) && (inc.some(p => match(p, url)) || g.some(p => glob(p).test(url)))
        && !(s.excludeMatches || []).some(p => match(p, url)) && !(s.excludeGlobs || []).some(p => glob(p).test(url));
    };
    const native = s => ({
      id: PRE + s.id, js: s.world === 'MAIN' ? s.js.map(j => j.file) : [RUN, ...s.js.map(j => j.file)], matches: s.matches?.length ? s.matches : ['<all_urls>'],
      ...(s.excludeMatches?.length ? { excludeMatches: s.excludeMatches } : {}), allFrames: !!s.allFrames,
      runAt: s.runAt || 'document_idle', world: s.world === 'MAIN' ? 'MAIN' : 'ISOLATED', persistAcrossSessions: true,
    });
    const ours = async () => (await S.getRegisteredContentScripts()).filter(s => s.id === KODE || s.id.startsWith(PRE)).map(s => s.id);
    // Samakan daftar di mesin web dengan daftar kita.
    const sync = async (l, renew = []) => {
      const have = await ours(), want = l.filter(isFile).map(native);
      if (l.some(s => !isFile(s))) want.push({ id: KODE, js: [RUN, 'aura-kode.js'], matches: ['<all_urls>'], allFrames: true, runAt: 'document_start', persistAcrossSessions: true });
      const drop = have.filter(id => !want.some(w => w.id === id) || renew.includes(id));
      if (drop.length) await S.unregisterContentScripts({ ids: drop });
      const add = want.filter(w => !have.includes(w.id) || drop.includes(w.id));
      if (add.length) await S.registerContentScripts(add);
      await save(l);
    };
    const pick = (l, f) => (f?.ids ? l.filter(s => f.ids.includes(s.id)) : l);
    const both = f => (...a) => {
      const back = typeof a[a.length - 1] === 'function' ? a.pop() : null, p = turn(() => f(...a));
      return back ? void p.then(back, () => back()) : p;
    };
    const api = {
      ExecutionWorld: { MAIN: 'MAIN', USER_SCRIPT: 'USER_SCRIPT' },
      configureWorld: both(async () => {}), resetWorldConfiguration: both(async () => {}), getWorldConfigurations: both(async () => []),
      getScripts: both(async f => pick(await box(), f)),
      register: both(async add => {
        const l = await box(), twin = add.find((s, i) => l.concat(add.slice(0, i)).some(o => o.id === s.id));
        if (twin) throw new Error(`Duplicate script ID '${twin.id}'`);
        await sync(l.concat(add));
      }),
      update: both(async up => {
        const l = await box();
        for (const s of up) if (!l.some(o => o.id === s.id)) throw new Error(`Script with ID '${s.id}' does not exist`);
        await sync(l.map(o => ({ ...o, ...up.find(s => s.id === o.id) })), up.map(s => PRE + s.id));
      }),
      unregister: both(async f => { const l = await box(), gone = pick(l, f); await sync(l.filter(s => !gone.includes(s))); }),
    };
    try {
      Object.defineProperty(c, 'userScripts', { value: api, configurable: true, enumerable: true });
      // Pesan dari dunia skrip datang lewat jalur biasa.
      if (!c.runtime.onUserScriptMessage) Object.defineProperty(c.runtime, 'onUserScriptMessage', { value: c.runtime.onMessage, configurable: true });
      if (!c.runtime.onUserScriptConnect) Object.defineProperty(c.runtime, 'onUserScriptConnect', { value: c.runtime.onConnect, configurable: true });
    } catch {}
    if (!self.document) {
      c.runtime.onConnect.addListener(p => {
        if (p.name !== 'aura-skrip' || !p.sender?.url) return;
        const { url, frameId } = p.sender;
        turn(box).then(l => p.postMessage({ auraSkrip: l.filter(s => !isFile(s) && hits(s, url, frameId === 0))
          .map(s => ({ runAt: s.runAt || 'document_idle', main: s.world === 'MAIN', code: s.js.map(j => j.code || '') })) })).catch(() => {});
      });
    }
  }

  const T = c.tabs, W = c.windows;
  if (!T?.query) return;
  const m = c.runtime.getManifest(), base = u => (u || '').split(/[?#]/)[0];
  const POP = m.action?.default_popup ? base(c.runtime.getURL(m.action.default_popup)) : '';
  const PANEL = m.side_panel?.default_path ? base(c.runtime.getURL(m.side_panel.default_path)) : '';
  const SIGNALS = ['aura-panel.html', 'aura-popup.html'].map(f => base(c.runtime.getURL(f)));
  const ours = t => { const u = base(t.url || t.pendingUrl); return u !== '' && (u === POP || u === KLIK || u === PANEL || SIGNALS.includes(u)); };
  const raw = {};
  for (const n of ['query', 'get', 'getCurrent', 'create', 'update', 'remove', 'reload', 'goBack', 'goForward', 'captureVisibleTab']) raw[n] = T[n]?.bind(T);
  for (const n of ['get', 'getCurrent', 'getLastFocused', 'getAll', 'create']) raw['w' + n] = W?.[n]?.bind(W);

  const all = async () => (await raw.query({})).filter(t => !ours(t));
  // Tab yang terakhir ditampilkan Aura adalah tab yang sedang dilihat pengguna.
  const newest = l => l.reduce((a, t) => (!a || (t.lastAccessed || 0) > (a.lastAccessed || 0) ? t : a), undefined);
  const active = async () => newest(await all());
  const norm = (t, a) => t && { ...t, windowId: a ? a.windowId : t.windowId, active: t.id === a?.id, highlighted: t.id === a?.id, selected: t.id === a?.id };

  // Fungsi pengganti: mendukung gaya Promise maupun callback.
  const put = (o, n, f) => {
    if (!o?.[n]) return;
    try {
      o[n] = (...a) => {
        const cb = typeof a[a.length - 1] === 'function' ? a.pop() : null;
        const p = f(...a);
        if (!cb) return p;
        p.then(v => cb(v), () => cb());
      };
    } catch {}
  };
  // Fungsi asli dengan argumen yang dilengkapi; callback diteruskan supaya runtime.lastError tetap benar.
  const pass = (n, fill) => {
    if (!raw[n]) return;
    try {
      T[n] = (...a) => {
        const cb = typeof a[a.length - 1] === 'function' ? a.pop() : null;
        const p = active().then(t => fill(t, a));
        if (!cb) return p.then(a => raw[n](...a));
        p.then(a => raw[n](...a, cb));
      };
    } catch {}
  };

  // ---- Standar MV3 yang tidak punya tuan rumah UI di WebView2 ----
  // chrome.sidePanel ada di mesin, tetapi open() menuntut gestur peramban asli
  // dan tidak ada panel yang menampilkannya; action.openPopup gagal dengan
  // "Could not find an active browser window"; pintasan commands tidak
  // didaftarkan mesin. Aura menyediakan tuan rumahnya: shim memberi sinyal
  // lewat navigasi ke halaman aura-panel/aura-popup, Aura membuka panel/popup
  // aslinya, dan pintasan manifest didaftarkan Aura sendiri.
  const signal = async (kind, path, extra) => {
    const q = [path ? 'p=' + encodeURIComponent(path) : '', extra || ''].filter(Boolean).join('&');
    const url = c.runtime.getURL('aura-' + kind + '.html') + (q ? '?' + q : '');
    try { await raw.create({ url, active: false }); }
    catch { try { await raw.wcreate({ url, type: 'popup', width: 420, height: 640 }); } catch {} }
  };
  const ev = () => {
    const ls = new Set();
    return {
      addListener: f => ls.add(f), removeListener: f => ls.delete(f), hasListener: f => ls.has(f),
      dispatch: (...a) => ls.forEach(f => { try { f(...a); } catch {} }),
    };
  };
  const bothCb = f => (...a) => {
    const cb = typeof a[a.length - 1] === 'function' ? a.pop() : null;
    const p = Promise.resolve().then(() => f(...a));
    return cb ? void p.then(v => cb(v), () => cb()) : p;
  };
  // Mesin dapat mengganti objek chrome.sidePanel/action/commands dengan
  // pengikatan aslinya sesaat sesudah worker mulai (terukur pada ekstensi
  // Muse), jadi penyesuai ini dipasang ulang beberapa kali di awal.
  const bridge = obj => signal('bridge', '', 'd=' + encodeURIComponent(JSON.stringify(obj)));
  const captureSets = {};
  const capture = (obj, name) => {
    // Ganti objek event dengan pencatat pendengar milik shim. Tập pendengar
    // giữ nguyên qua các lần máy thay objek chrome.* lúc worker khởi động.
    if (!obj || obj[name]?.__auraEv) return obj?.[name];
    const set = captureSets[name] || (captureSets[name] = new Set());
    const evObj = {
      addListener: f => set.add(f), removeListener: f => set.delete(f),
      hasListener: f => set.has(f), hasListeners: () => set.size > 0,
      dispatch: (...a) => set.forEach(f => { try { f(...a); } catch {} }),
      __auraEv: true,
    };
    try { Object.defineProperty(obj, name, { value: evObj, configurable: true, enumerable: true }); }
    catch { try { obj[name] = evObj; } catch {} }
    return evObj;
  };
  const auraEvents = {};
  const applyPolyfills = () => {
  if ((m.side_panel || m.permissions?.includes('sidePanel')) && !c.sidePanel?.__auraPanel) {
    const native = c.sidePanel;
    let opts = { enabled: true, path: m.side_panel?.default_path || '' };
    let behavior = { openPanelOnActionClick: false };
    const api = {
      Side: { LEFT: 'left', RIGHT: 'right' },
      open: bothCb(async () => { await signal('panel', opts.path); }),
      close: bothCb(async () => { await signal('panel', '', 'c=1'); }),
      setOptions: bothCb(async (o = {}) => { opts = { ...opts, ...o }; try { await native?.setOptions?.(o); } catch {} }),
      getOptions: bothCb(async () => ({ ...opts })),
      setPanelBehavior: bothCb(async (b = {}) => { behavior = { ...behavior, ...b }; try { await native?.setPanelBehavior?.(b); } catch {} }),
      getPanelBehavior: bothCb(async () => ({ ...behavior })),
      getLayout: bothCb(async () => ({ side: 'right' })),
      onOpened: ev(), onClosed: ev(), __auraPanel: true,
    };
    try { Object.defineProperty(c, 'sidePanel', { value: api, configurable: true, enumerable: true }); }
    catch { try { c.sidePanel = api; } catch {} }
    if (self.document && PANEL && base(self.location.href) === PANEL) {
      setTimeout(() => api.onOpened.dispatch({ windowId: 0, path: opts.path }), 0);
    }
  }
  // MV2: browserAction/pageAction adalah nama lama action.
  if (!c.action && (c.browserAction || c.pageAction)) {
    try { Object.defineProperty(c, 'action', { value: c.browserAction || c.pageAction, configurable: true, enumerable: true }); } catch {}
  }
  if (c.action && !c.action.__auraAction) {
    try { Object.defineProperty(c.action, '__auraAction', { value: true }); } catch {}
    if (c.action.__auraPopupPath === undefined) {
      try { c.action.__auraPopupPath = m.action?.default_popup || m.browser_action?.default_popup || ''; } catch {}
    }
    const origSet = c.action.setPopup?.bind(c.action);
    try {
      c.action.setPopup = bothCb(async (o = {}) => {
        if (typeof o.popup === 'string') c.action.__auraPopupPath = o.popup;
        try { await origSet?.(o); } catch {}
      });
    } catch {}
    try { c.action.openPopup = bothCb(async () => { await signal('popup', c.action.__auraPopupPath || ''); }); } catch {}
  }
  if (c.commands?.getAll && !c.commands.__auraCmd) {
    try { Object.defineProperty(c.commands, '__auraCmd', { value: true }); } catch {}
    const orig = c.commands.getAll.bind(c.commands);
    try {
      c.commands.getAll = bothCb(async () => {
        const list = await orig().catch(() => []);
        const want = m.commands || {};
        return list.map(x => ({ ...x, shortcut: x.shortcut || want[x.name]?.suggested_key?.default || '' }));
      });
    } catch {}
  }
  // identity.launchWebAuthFlow: coba jalur asli dulu, bila mesin menolak,
  // buka tab biasa dan tunggu pengalihan ke alamat chromiumapp.org.
  if (c.identity?.launchWebAuthFlow && !c.identity.__auraId) {
    try { Object.defineProperty(c.identity, '__auraId', { value: true }); } catch {}
    const orig = c.identity.launchWebAuthFlow.bind(c.identity);
    try {
      c.identity.launchWebAuthFlow = bothCb(async details => {
        try { return await orig(details); } catch {}
        const redirect = c.identity.getRedirectURL();
        const tab = await raw.create({ url: details.url, active: true });
        return await new Promise((resolve, reject) => {
          const done = (fn, v) => { c.tabs.onUpdated.removeListener(lis); fn(v); };
          const lis = (tabId, info) => {
            if (info.url && info.url.startsWith(redirect)) {
              try { raw.remove?.(tabId); } catch {}
              done(resolve, info.url);
            }
          };
          c.tabs.onUpdated.addListener(lis);
          setTimeout(() => done(reject, new Error('Authorization page could not be loaded.')), 300000);
          if (!tab) done(reject, new Error('Authorization page could not be loaded.'));
        });
      });
    } catch {}
  }

  // ---- Jembatan Aura: contextMenus (action), omnibox ----
  // Mesin WebView2 tidak punya tuan rumah UI untuk ketiganya di Aura, jadi
  // shim mencatatnya dan memberi sinyal ke Aura lewat navigasi aura-bridge;
  // Aura menampilkan menu/gợi ý/toast aslinya dan mengirim klik kembali
  // lewat halaman klik (#d=<json>), yang di-dispatch di bawah.
  if (m.permissions?.includes('contextMenus') && c.contextMenus && !c.contextMenus.__auraMenus) {
    // Menu trang do máy web tự hiện (đã đo thật); shim chỉ ghi registry để
    // Aura hiện mục context "action" trong menu chuột phải icon toolbar,
    // nơi máy web không có chỗ. Mọi lệnh vẫn gọi API gốc.
    const native = c.contextMenus;
    let items = [], loadP = null, timer = 0;
    const load = () => loadP || (loadP = (async () => {
      try { items = (await c.storage.local.get('auraMenus')).auraMenus || []; } catch {}
      // Máy web không giữ menu qua lần mở lại và onInstalled không chạy lại:
      // tạo lại mục gốc từ registry đã lưu mỗi khi worker thức dậy.
      for (const i of items) {
        try { native.create({ ...i }, () => void c.runtime.lastError); } catch {}
      }
      try {
        const at = (await c.storage.local.get('auraMenusAt')).auraMenusAt || 0;
        if (items.length && Date.now() - at > 3600e3) push();
      } catch {}
    })());
    const push = () => {
      clearTimeout(timer);
      timer = setTimeout(() => {
        bridge({ t: 'menus', items }).catch(() => {});
        c.storage.local.set({ auraMenus: items, auraMenusAt: Date.now() }).catch(() => {});
      }, 250);
    };
    load();
    const listeners = captureSets.contextMenusOnClicked || (captureSets.contextMenusOnClicked = new Set());
    const onClicked = {
      addListener: f => { listeners.add(f); try { native.onClicked.addListener(f); } catch {} },
      removeListener: f => { listeners.delete(f); try { native.onClicked.removeListener(f); } catch {} },
      hasListener: f => listeners.has(f),
      hasListeners: () => listeners.size > 0,
      dispatch: (...a) => listeners.forEach(f => { try { f(...a); } catch {} }),
      __auraEv: true,
    };
    const api = {
      create: (props, cb) => {
        const id = native.create(props, cb);
        const mid = props.id ?? id;
        load().then(() => {
          items = items.filter(i => i.id !== mid);
          items.push({ ...props, id: mid, contexts: props.contexts || ['page'] });
          push();
        });
        return id;
      },
      update: (id, props, cb) => {
        const r = native.update(id, props, cb);
        load().then(() => {
          const i = items.findIndex(x => x.id === id);
          if (i >= 0) { items[i] = { ...items[i], ...props, id }; push(); }
        });
        return r;
      },
      remove: (id, cb) => {
        const r = native.remove(id, cb);
        load().then(() => { items = items.filter(i => i.id !== id && i.parentId !== id); push(); });
        return r;
      },
      removeAll: cb => {
        const r = native.removeAll(cb);
        load().then(() => { items = []; push(); });
        return r;
      },
      onClicked,
      ACTION_MENU_TOP_LEVEL_LIMIT: native.ACTION_MENU_TOP_LEVEL_LIMIT ?? 6,
      __auraMenus: true,
    };
    auraEvents.menuClick = onClicked;
    try { Object.defineProperty(c, 'contextMenus', { value: api, configurable: true, enumerable: true }); }
    catch { try { c.contextMenus = api; } catch {} }
  }
  if (m.omnibox?.keyword && !c.omnibox?.__auraOmni) {
    const native = c.omnibox || {};
    let def = null;
    const api = {
      setDefaultSuggestion: bothCb(async s => { def = s; }),
      onInputStarted: capture(native, 'onInputStarted') || ev(),
      onInputChanged: capture(native, 'onInputChanged') || ev(),
      onInputEntered: capture(native, 'onInputEntered') || ev(),
      onInputCancelled: capture(native, 'onInputCancelled') || ev(),
      __auraOmni: true,
    };
    auraEvents.omni = { api, getDef: () => def };
    try { Object.defineProperty(c, 'omnibox', { value: api, configurable: true, enumerable: true }); }
    catch { try { c.omnibox = api; } catch {} }
  }
  // storage.managed: Aura không có chính sách doanh nghiệp; máy web có thể
  // treo khi đọc. Trả rỗng ngay như Chrome không quản lý.
  if (c.storage && !c.storage.__auraManaged) {
    try { Object.defineProperty(c.storage, '__auraManaged', { value: true }); } catch {}
    const managed = {
      get: bothCb(async keys => {
        if (Array.isArray(keys)) return {};
        if (keys && typeof keys === 'object') return { ...keys };
        return {};
      }),
      getKeys: bothCb(async () => []),
      getBytesInUse: bothCb(async () => 0),
      set: bothCb(async () => { throw new Error('storage.managed is read-only.'); }),
      remove: bothCb(async () => { throw new Error('storage.managed is read-only.'); }),
      clear: bothCb(async () => { throw new Error('storage.managed is read-only.'); }),
      onChanged: ev(),
    };
    try { Object.defineProperty(c.storage, 'managed', { value: managed, configurable: true, enumerable: true }); }
    catch { try { c.storage.managed = managed; } catch {} }
  }
  // Badge/icon theo tab: id tab tổng hợp của Aura có thể không khớp máy web
  // ("No tab with id"); thử lại không kèm tabId thay vì lỗi.
  if (c.action && !c.action.__auraBadge) {
    try { Object.defineProperty(c.action, '__auraBadge', { value: true }); } catch {}
    for (const name of ['setBadgeText', 'setBadgeBackgroundColor', 'setBadgeTextColor', 'setIcon', 'setTitle', 'enable', 'disable']) {
      const orig = c.action[name]?.bind(c.action);
      if (!orig) continue;
      try {
        c.action[name] = bothCb(async (details = {}) => {
          try { return await orig(details); }
          catch (e) {
            if (details && typeof details === 'object' && 'tabId' in details) {
              const { tabId, ...rest } = details;
              return orig(rest);
            }
            throw e;
          }
        });
      } catch {}
    }
  }
  // identity.getAuthToken: Edge chặn cứng API này ("not supported on
  // Microsoft Edge"). Nếu manifest khai oauth2, tự làm OAuth qua
  // launchWebAuthFlow và cache token; không khai thì giữ lỗi gốc của máy.
  if (c.identity?.getAuthToken && m.oauth2?.client_id && !c.identity.__auraToken) {
    try { Object.defineProperty(c.identity, '__auraToken', { value: true }); } catch {}
    const origLaunch = c.identity.launchWebAuthFlow.bind(c.identity);
    try {
      c.identity.getAuthToken = bothCb(async (details = {}) => {
        const cached = (await c.storage.local.get('auraToken')).auraToken;
        if (cached?.token && cached.exp > Date.now() + 60e3) return cached.token;
        if (!details.interactive) throw new Error('OAuth2 not granted or revoked.');
        const scopes = (details.scopes || m.oauth2.scopes || []).join(' ');
        const url = 'https://accounts.google.com/o/oauth2/v2/auth?client_id=' +
          encodeURIComponent(m.oauth2.client_id) +
          '&response_type=token&redirect_uri=' + encodeURIComponent(c.identity.getRedirectURL()) +
          '&scope=' + encodeURIComponent(scopes);
        const back = await origLaunch({ url, interactive: true });
        const frag = new URLSearchParams(back.split('#')[1] || '');
        const token = frag.get('access_token');
        if (!token) throw new Error(frag.get('error') || 'Authorization page could not be loaded.');
        const exp = Date.now() + parseInt(frag.get('expires_in') || '3600', 10) * 1000;
        await c.storage.local.set({ auraToken: { token, exp } });
        return token;
      });
      c.identity.removeCachedAuthToken = bothCb(async () => { await c.storage.local.remove('auraToken'); });
      c.identity.clearAllCachedAuthTokens = bothCb(async () => { await c.storage.local.remove('auraToken'); });
    } catch {}
  }
  // API yang benar-benar tidak ada di WebView2 walau izinnya dinyatakan:
  // sediakan permukaan minimal yang menolak dengan jelas, supaya ekstensi
  // yang memeriksanya secara opsional tidak runtuh saat memuat.
  const missing = {
    certificateProvider: ['requestPin', 'setCertificates', 'onCertificatesRequested', 'onSignatureRequested'],
    documentScan: ['scan'],
    fileBrowserHandler: ['onExecute'],
    loginState: ['onSessionStateChanged'],
    platformKeys: ['getKeyPair', 'getKeyPairBySpki', 'verifyTLSServerCertificate', 'selectClientCertificates', 'subtleCrypto'],
    vpnProvider: ['createConfig', 'destroyConfig', 'setParameters', 'sendPacket', 'notifyConnectionStateChanged', 'onPlatformMessage', 'onPacketReceived', 'onConfigCreated', 'onConfigRemoved', 'onUIEvent'],
    wallpaper: ['setWallpaper', 'resetWallpaper'],
    networking: ['config'],
    enterprise: ['deviceAttributes', 'hardwarePlatform', 'networkingAttributes', 'platformKeys'],
  };
  for (const [name, methods] of Object.entries(missing)) {
    if (c[name] || !m.permissions?.includes(name)) continue;
    const api = {};
    for (const fn of methods) {
      api[fn] = fn.startsWith('on') ? ev() : bothCb(async () => { throw new Error(`chrome.${name} is not supported in Aura.`); });
    }
    try { Object.defineProperty(c, name, { value: api, configurable: true, enumerable: true }); } catch {}
  }
  };
  applyPolyfills();
  if (!self.document) for (const ms of [0, 300, 1500, 5000]) setTimeout(applyPolyfills, ms);

  put(T, 'query', async (info = {}) => {
    const { active: on, highlighted: hi, currentWindow, lastFocusedWindow, windowId, windowType, index, ...rest } = info;
    const a = await active();
    let l = (await raw.query(rest)).filter(t => !ours(t)).map(t => norm(t, a));
    if (on !== undefined) l = l.filter(t => t.active === on);
    if (hi !== undefined) l = l.filter(t => t.highlighted === hi);
    return l;
  });
  put(T, 'get', async id => norm(await raw.get(id), await active()));
  put(T, 'getCurrent', async () => { const t = await raw.getCurrent(); return t && !ours(t) ? norm(t, await active()) : undefined; });

  const tabId = (t, a) => {
    if (typeof a[0] === 'number') return a;
    if (a[0] === null || a[0] === undefined) a = a.slice(1);
    return t ? [t.id, ...a] : a;
  };
  for (const n of ['update', 'reload', 'goBack', 'goForward']) pass(n, tabId);
  pass('captureVisibleTab', (t, a) => {
    const o = a.find(x => x && typeof x === 'object');
    return [...(t ? [t.windowId] : []), ...(o ? [o] : [])];
  });

  // Tanpa tab tujuan, mesin web merekam popup-nya sendiri. Isi dengan tab yang sedang dilihat.
  const C = c.tabCapture, streamId = C?.getMediaStreamId?.bind(C);
  if (streamId) {
    try {
      C.getMediaStreamId = (...a) => {
        const cb = typeof a[a.length - 1] === 'function' ? a.pop() : null;
        const o = { ...a[0] };
        const p = (typeof o.targetTabId === 'number' ? Promise.resolve() : active().then(t => { if (t) o.targetTabId = t.id; else delete o.targetTabId; })).then(() => o);
        if (!cb) return p.then(o => streamId(o));
        p.then(o => streamId(o, cb));
      };
    } catch {}
    // `capture` tidak bisa diberi tahu tab mana, jadi dibuat ulang dari dua langkah penyusunnya.
    put(C, 'capture', async (o = {}) => {
      const t = await active();
      const id = await streamId(t ? { targetTabId: t.id } : {});
      const src = x => ({ mandatory: { ...x?.mandatory, chromeMediaSource: 'tab', chromeMediaSourceId: id }, ...(x?.optional ? { optional: x.optional } : {}) });
      return navigator.mediaDevices.getUserMedia({
        audio: o.audio ? src(o.audioConstraints) : false,
        video: o.video ? src(o.videoConstraints) : false,
      });
    });
  }

  // WebView2 membuka tabnya tetapi tidak mengembalikan datanya.
  const born = async open => {
    const old = new Set((await raw.query({})).map(t => t.id));
    const r = await open();
    if (r) return { r };
    for (let i = 0; i < 60; i++) {
      const t = (await all()).filter(t => !old.has(t.id)).pop();
      if (t) return { t };
      await new Promise(r => setTimeout(r, 50));
    }
    return {};
  };
  put(T, 'create', async (o = {}) => { const { r, t } = await born(() => raw.create(o)); return r || norm(t, t); });
  if (!W) return;
  const win = async (o, a) => {
    a = a || await active();
    const w = (a && await raw.wget(a.windowId).catch(() => null)) || {};
    return { ...w, type: 'normal', focused: true, ...(o?.populate ? { tabs: (await all()).map(t => norm(t, a)) } : {}) };
  };
  put(W, 'getCurrent', o => win(o));
  put(W, 'getLastFocused', o => win(o));
  put(W, 'getAll', async o => [await win(o)]);
  put(W, 'get', async (id, o) => { await raw.wget(id); return win(o); });
  put(W, 'create', async (o = {}) => { const { r, t } = await born(() => raw.wcreate(o)); return r || (t && { ...(await win(null, t)), tabs: [norm(t, t)] }); });

  if (!self.document) {
    c.runtime.onMessage.addListener((x, from) => {
      if (base(from.url) !== KLIK) return;
      if (x?.aura === 'klik') {
        active().then(a => { if (a) c.action?.onClicked?.dispatch?.(norm(a, a)); });
      } else if (x?.aura === 'command' && x.name) {
        active().then(a => c.commands?.onCommand?.dispatch?.(x.name, a ? norm(a, a) : undefined));
      } else if (x?.aura === 'bridge' && x.data) {
        const d = x.data;
        if (d.t === 'menu-click') {
          active().then(a => auraEvents.menuClick?.dispatch?.(d.info, a ? norm(a, a) : undefined));
        } else if (d.t === 'omni-started') auraEvents.omni?.api.onInputStarted.dispatch();
        else if (d.t === 'omni-cancelled') auraEvents.omni?.api.onInputCancelled.dispatch();
        else if (d.t === 'omni-entered') auraEvents.omni?.api.onInputEntered.dispatch(d.text || '', d.disposition || 'currentTab');
        else if (d.t === 'omni-input') {
          const suggest = list => bridge({ t: 'omni-sugg', q: d.text || '', def: auraEvents.omni?.getDef() || null, list: list || [] }).catch(() => {});
          if (!auraEvents.omni?.api.onInputChanged.hasListeners()) suggest([]);
          else auraEvents.omni.api.onInputChanged.dispatch(d.text || '', suggest);
        }
      }
    });
  }
})();
