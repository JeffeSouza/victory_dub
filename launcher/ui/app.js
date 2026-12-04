// Victory Dub launcher UI. Talks to the Rust side through window.ipc;
// every text comes from i18n.json, every switch from the catalog.
(() => {
  'use strict';

  // ------------------------------------------------------------------ IPC
  let reqId = 1;
  const pending = new Map();
  function invoke(cmd, payload = {}) {
    return new Promise((resolve, reject) => {
      const id = reqId++;
      pending.set(id, { resolve, reject });
      window.ipc.postMessage(JSON.stringify({ id, cmd, payload }));
    });
  }
  window.__onIpcResponse = (resp) => {
    const entry = pending.get(resp.id);
    if (!entry) return;
    pending.delete(resp.id);
    if (resp.ok) entry.resolve(resp.data);
    else entry.reject(new Error(resp.error || '?'));
  };
  window.__onBackendEvent = (evt) => {
    if (!evt) return;
    const p = evt.payload || {};
    if (evt.kind === 'prep_progress') onPrep(p);
    else if (evt.kind === 'game_state') onGameState(p);
    else if (evt.kind === 'hkids_update') {
      if (p.hkids) S.hkids = p.hkids;
      if (p.paths) S.paths = p.paths;
      renderAll();
    } else if (evt.kind === 'toast') toast(p.message, p.kind || 'ok');
    else if (evt.kind === 'update_progress') onUpdateProgress(p);
    else if (evt.kind === 'update_done') { toast(t('update.done', { v: p.tag }), 'ok'); }
    else if (evt.kind === 'update_failed') {
      S.updating = false; $('#update-box').hidden = true; renderUpdate(); toast(p.message, 'err');
    }
  };

  // ---------------------------------------------------------------- state
  const S = {
    dict: {}, lang: 'pt',
    catalog: { flags: [], base: [], categories: [] },
    hardware: null, settings: null, recommended: null, cardTier: 'small', recommendedMeasured: true, paths: null, tier: null,
    telemetry: null, hkids: { stale_count: 0 }, gameRunning: false, prepRunning: false,
    release: null, releaseState: 'idle', updating: false, version: '',
    view: 'play', flagCat: 'all', flagStatus: 'all', search: '',
  };
  const STATUSES = ['rec', 'base', 'exp', 'flat', 'risk', 'diag'];
  const STATUS_CLASS = { rec: 'ok', base: 'info', exp: 'warn', flat: 'flat', risk: 'bad', diag: 'diag' };
  const STATUS_COLOR = { rec: '--ok', base: '--info', exp: '--warn', flat: '--flat', risk: '--bad', diag: '--diag' };
  const IMPACT_CLASS = {
    fps_up: 'ok', vram_down: 'info', vram_up: 'warn', stability: 'info', visual_risk: 'bad',
    neutral: 'flat', recompile: 'warn', latency: 'warn', heavy: 'bad',
  };
  const BIN_ORDER = ['<3k', '3–5k', '5–7k', '7–9k', '9k+'];

  const $ = (sel, root = document) => root.querySelector(sel);
  const $$ = (sel, root = document) => Array.from(root.querySelectorAll(sel));

  function t(key, vars) {
    let s = (S.dict[S.lang] && S.dict[S.lang][key]) ?? (S.dict.pt && S.dict.pt[key]) ?? key;
    if (vars) for (const [k, v] of Object.entries(vars)) s = s.replace(`{${k}}`, v);
    return s;
  }
  function esc(v) {
    return String(v ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  }
  function num(v, digits = 1) {
    return Number(v).toLocaleString(S.lang === 'pt' ? 'pt-BR' : 'en-US', { minimumFractionDigits: digits, maximumFractionDigits: digits });
  }
  function int(v) {
    return Number(v).toLocaleString(S.lang === 'pt' ? 'pt-BR' : 'en-US', { maximumFractionDigits: 0 });
  }
  function flagText(f) { return f[S.lang] || f.pt; }
  function isOn(f) {
    const v = S.settings.switches[f.id];
    return v === undefined ? f.default : v;
  }
  function extraPairs() {
    return (S.settings.extra || '').split(';').map((p) => p.trim()).filter((p) => p.includes('='));
  }

  const ICON = {
    ok: '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M5 12l5 5 9-10"/></svg>',
    warn: '<svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="9"/><path d="M12 7v6M12 16.5v.5"/></svg>',
    bad: '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18"/></svg>',
    chart: '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 20V10M10 20V4M16 20v-7M22 20H2"/></svg>',
  };

  // ------------------------------------------------------------- language
  function resolveLang() {
    const pick = S.settings && S.settings.language;
    if (pick === 'pt' || pick === 'en') return pick;
    return (navigator.language || 'pt').toLowerCase().startsWith('pt') ? 'pt' : 'en';
  }
  function applyStatic() {
    document.documentElement.lang = S.lang === 'pt' ? 'pt-BR' : 'en';
    $$('[data-i18n]').forEach((el) => { el.textContent = t(el.dataset.i18n); });
    $$('[data-i18n-aria]').forEach((el) => el.setAttribute('aria-label', t(el.dataset.i18nAria)));
    $$('[data-i18n-placeholder]').forEach((el) => el.setAttribute('placeholder', t(el.dataset.i18nPlaceholder)));
    $$('#lang-group button').forEach((b) => b.classList.toggle('active', b.dataset.lang === S.lang));
    try { localStorage.setItem('vd.lang', S.lang); } catch (e) {}
  }
  function setLang(lang) {
    S.settings.language = lang;
    S.lang = lang;
    invoke('set_language', { lang }).catch(() => {});
    applyStatic();
    renderAll();
    save();
  }

  // ----------------------------------------------------------------- save
  let saveTimer = null;
  function save() {
    clearTimeout(saveTimer);
    saveTimer = setTimeout(async () => {
      try {
        const r = await invoke('save_settings', S.settings);
        S.settings = r.settings; S.paths = r.paths; S.tier = r.tier;
        renderAll();
        const saved = $('#gfx-saved');
        saved.hidden = false;
        clearTimeout(saved._t);
        saved._t = setTimeout(() => { saved.hidden = true; }, 1600);
      } catch (e) { toast(e.message, 'err'); }
    }, 200);
  }
  function setSetting(key, value) {
    S.settings[key] = value;
    renderAll();
    save();
  }

  // --------------------------------------------------------------- render
  function renderAll() {
    if (!S.settings) return;
    renderHardware();
    renderNav();
    renderPlay();
    renderGraphics();
    renderFlags();
    renderTools();
    renderUpdate();
  }

  function renderHardware() {
    const h = S.hardware;
    if (!h) return;
    const warns = (h.warning || '').split(';').map((w) => w.trim()).filter(Boolean)
      .map((w) => `<span class="warn">${esc(t('hw.warn.' + w))}</span>`).join('');
    $('#hw-card').innerHTML = `
      <strong>${esc(h.gpu)} · ${h.vram_gb} GB</strong>
      <span>${esc(h.gpu_gen)}</span>
      <span>${esc(h.cpu)}</span>
      <span>${h.threads} ${esc(t('hw.threads'))} · ${h.ram_gb} GB ${esc(t('hw.ram'))}</span>
      <span>${esc(h.os_name)} ${esc(h.os_build)}</span>${warns}`;
  }

  function renderNav() {
    $$('.nav-item').forEach((b) => b.classList.toggle('active', b.dataset.view === S.view));
    $$('.view').forEach((v) => v.classList.toggle('active', v.id === 'view-' + S.view));
    $('#nav-flag-count').textContent = S.catalog.flags.filter(isOn).length;
    $('#flag-cats').hidden = S.view !== 'flags';
    const cats = ['all', ...S.catalog.categories, 'advanced'];
    $('#flag-cat-list').innerHTML = cats.map((c) => {
      const n = c === 'all' ? S.catalog.flags.length
        : c === 'advanced' ? S.catalog.base.length + 1
          : S.catalog.flags.filter((f) => f.category === c).length;
      const label = c === 'all' ? t('flags.all') : t('cat.' + c);
      return `<button type="button" class="cat-item${S.flagCat === c ? ' active' : ''}" data-cat="${c}">${esc(label)}<span class="n">${n}</span></button>`;
    }).join('');
  }

  function isRecommended() {
    const rec = S.recommended;
    if (!rec) return false;
    const skip = new Set(['gameDir', 'language', 'extra']);
    return Object.keys(rec).every((k) => skip.has(k) || JSON.stringify(rec[k]) === JSON.stringify(S.settings[k]));
  }

  function recommendedBasis() {
    const gb = S.hardware ? S.hardware.vram_gb : 0;
    return S.recommendedMeasured ? t('play.basis.measured') : t('play.basis.estimated', { gb });
  }

  function renderPlay() {
    const p = S.paths || {};
    const ready = p.gameExeFound && (p.customExeExists || p.stockExeExists);
    const status = $('#play-status');
    status.className = 'kicker ' + (S.gameRunning ? 'info' : ready ? 'ok' : 'warn');
    status.textContent = S.gameRunning ? t('play.running') : ready ? t('play.ready') : t('play.notReady');
    $('#play-profile').textContent = isRecommended()
      ? `${t('play.profileRecommended')} (${recommendedBasis()})`
      : t('play.profileCustom');

    const exeOk = p.customExeExists || p.stockExeExists;
    const cacheOk = p.cacheFiles > 0;
    $('#play-checks').innerHTML = [
      p.gameExeFound
        ? `<li class="ok">${ICON.ok}${esc(t('play.check.game'))} <span class="sub mono">${esc(S.settings.gameDir)}</span></li>`
        : `<li class="bad">${ICON.bad}${esc(t('play.check.gameMissing'))} <button type="button" class="linkbtn" data-act="pick-game">${esc(t('play.check.pick'))}</button></li>`,
      exeOk
        ? `<li class="ok">${ICON.ok}${esc(t('play.check.exe'))} <span class="sub">${esc(p.activeBuildLabel)} · ${esc(p.version)}</span></li>`
        : `<li class="bad">${ICON.bad}${esc(t('play.check.exeMissing'))}</li>`,
      cacheOk
        ? `<li class="ok">${ICON.ok}${esc(t('play.check.cache'))} <span class="sub">${esc(cacheText())}</span></li>`
        : `<li class="warn">${ICON.warn}${esc(t('play.check.cacheEmpty'))} <button type="button" class="linkbtn" data-act="warm">${esc(t('play.check.warmNow'))}</button></li>`,
    ].join('');

    const play = $('#btn-play');
    play.classList.toggle('stop', S.gameRunning);
    play.disabled = S.prepRunning || (!S.gameRunning && !ready);
    $('#btn-play-label').textContent = S.gameRunning ? t('play.close') : t('play.button');
    $('#btn-warm-play').disabled = S.prepRunning || S.gameRunning;
    $('#chk-precompile').checked = S.settings.precompile !== 'Off';
    $('#prep-box').hidden = !S.prepRunning;

    renderLast();

    const chips = (S.tier ? S.tier.summary.split(' · ') : []).filter(Boolean);
    chips.push(S.settings.frameRate.startsWith('Uncapped') ? t('opt.uncapped') : t('opt.locked30'));
    $('#applied-chips').innerHTML = chips.map((c) => `<span class="chip">${esc(c)}</span>`).join('');

    const on = S.catalog.flags.filter(isOn);
    const counts = STATUSES.map((st) => [st, on.filter((f) => f.status === st).length]).filter(([, n]) => n > 0);
    const extra = extraPairs().length;
    $('#applied-flags').innerHTML = `${esc(t('play.flagsLabel'))} ` + counts.map(([st, n]) =>
      `<span class="count-pill t-${STATUS_CLASS[st]}" style="border-color:var(${STATUS_COLOR[st]})">${esc(t('st.' + st))}: ${n}</span>`).join('') +
      (extra ? `<span class="count-pill t-warn" style="border-color:var(--warn)">Extra: ${extra}</span>` : '') +
      ` <button type="button" class="linkbtn" data-goto="flags">${esc(t('play.manageFlags'))}</button>`;

    const stale = (S.hkids && S.hkids.stale_count) || 0;
    $('#statusline').innerHTML = `
      <span><span class="dot" style="background:var(${S.gameRunning ? '--ok' : '--flat'})"></span>${esc(S.gameRunning ? t('play.gameOpen') : t('play.gameClosed'))}</span>
      <span><span class="dot" style="background:var(${stale ? '--warn' : '--ok'})"></span>${esc(stale ? t('play.hkidsStale', { n: stale }) : t('play.hkidsClean'))}</span>
      <span class="mono">${esc((S.paths && S.paths.runtimeRoot) || '')}\\logs</span>`;
  }

  function cacheText() {
    const p = S.paths;
    const size = p.cacheSizeMb >= 1024 ? `${num(p.cacheSizeMb / 1024, 2)} GB` : `${num(p.cacheSizeMb, 1)} MB`;
    return `${size} · ${int(p.cacheFiles)} ${t('tools.cache.files')}`;
  }

  function renderLast() {
    const m = S.telemetry && S.telemetry.latest;
    $('#last-mode').textContent = m ? `${m.label} · ${m.framegenOn ? t('play.withFg') : t('play.native')}` : '';
    if (!m) {
      $('#last-body').innerHTML = `<p class="help">${esc(t('play.noData'))}</p>`;
      return;
    }
    const rows = m.bins.map((b) => `<tr><td>${esc(b.label)}</td><td class="r mono">${num(b.medianMs)} ms</td><td class="r fps">${num(1000 / b.medianMs)}</td></tr>`).join('');
    const vramPct = m.vramBudgetMb ? Math.min(100, (m.medianVramMb / m.vramBudgetMb) * 100) : 0;
    const vramCls = vramPct >= 100 ? 'bad' : vramPct >= 92 ? 'warn' : 'ok';
    $('#last-body').innerHTML = `
      <table class="bins">
        <thead><tr><th>${esc(t('play.draws'))}</th><th class="r">${esc(t('play.median'))}</th><th class="r">${esc(t('play.fps'))}</th></tr></thead>
        <tbody>${rows}</tbody>
      </table>
      <div class="kv"><span class="muted">${esc(t('play.vram'))}</span><span>${int(m.medianVramMb)} / ${int(m.vramBudgetMb)} MB</span></div>
      <div class="bar"><div class="bar-fill ${vramCls}" style="width:${vramPct.toFixed(0)}%"></div></div>
      <div class="kv"><span class="muted">${esc(t('play.slow'))}</span><span>${num(m.slowPerMin)} ${esc(t('play.perMin'))}</span></div>
      <div class="kv"><span class="muted">${esc(t('play.errors'))}</span><span style="color:var(${m.errors ? '--bad-fg' : '--ok'})">${m.errors}</span></div>`;
  }

  // ------------------------------------------------------------ graphics
  const O = (v, key) => [v, key ? { key } : { raw: v }];
  const GFX = [
    { title: 'gfx.screen', rows: [
      { key: 'resolution', label: 'gfx.resolution', opts: [O('Auto', 'opt.auto'), O('720p'), O('936p'), O('1080p'), O('1440p'), O('4K')] },
      { key: 'console', label: 'gfx.console', opts: [O('Series S'), O('Series X')] },
      { key: 'window', label: 'gfx.window', opts: [O('Borderless', 'opt.borderless'), O('Windowed', 'opt.windowed')] },
      { key: 'frameRate', label: 'gfx.frameRate', opts: [O('Locked 30', 'opt.locked30'), O('Uncapped', 'opt.uncapped')] },
      { key: 'ultrawide', label: 'gfx.ultrawide', toggle: true },
    ] },
    { title: 'gfx.upscaler', rows: [
      { key: 'upscaler', label: 'gfx.upscalerSel', opts: [O('Auto', 'opt.auto'), O('FSR 3'), O('FSR 4'), O('Off', 'opt.off')] },
      { key: 'upscaleQuality', label: 'gfx.upscaleQuality', tags: ['fps_up'], opts: [O('Quality'), O('Balanced'), O('Performance')] },
      { key: 'fsrSharp', label: 'gfx.sharp', range: [0, 1, 0.05] },
      { key: 'frameGen', label: 'gfx.frameGen', tags: ['latency'], opts: [O('Off', 'opt.off'), O('Auto', 'opt.auto'), O('FSR 3 FG'), O('FSR 4 FG')] },
    ] },
    { title: 'gfx.world', rows: [
      { key: 'quality', label: 'gfx.quality', tags: ['vram_down'], opts: [O('Auto', 'opt.auto'), O('Low'), O('Medium'), O('High')] },
      { key: 'nearMode', label: 'gfx.near', tags: ['fps_up'], opts: [O('Off', 'opt.off'), O('Smart'), O('Balanced'), O('Aggressive')] },
      { key: 'shadows', label: 'gfx.shadows', opts: [O('Default', 'opt.default'), ['1024px (faster)', { raw: '1024 px' }], ['1280px', { raw: '1280 px' }], ['1536px (med)', { raw: '1536 px' }], ['2048px', { raw: '2048 px' }]] },
      { key: 'lodScale', label: 'gfx.lod', opts: [O('Default', 'opt.default'), O('0.75'), O('0.5'), O('0.35')] },
      { key: 'smallCull', label: 'gfx.smallCull', opts: [O('Default', 'opt.default'), O('1.5'), O('2.0'), O('3.0')] },
      { key: 'vehicleLodBias', label: 'gfx.vehicleLod', opts: [O('Default', 'opt.default'), O('0.5'), O('1.0')] },
      { key: 'rayTracing', label: 'gfx.rt', tags: ['heavy'], opts: [O('Off', 'opt.off'), O('Software', 'opt.software')] },
      { key: 'performance', label: 'gfx.performance', tags: ['fps_up', 'visual_risk'], opts: [O('Off', 'opt.off'), O('On', 'opt.on')] },
    ] },
    { title: 'gfx.controls', rows: [
      { key: 'lighting', label: 'gfx.lighting', opts: [O('Stock', 'opt.stock'), O('Balanced Bright', 'opt.balancedBright'), O('Bright Night', 'opt.brightNight')] },
      { key: 'mouse', label: 'gfx.mouse', toggle: true },
      { key: 'mouseSens', label: 'gfx.mouseSens', range: [0.5, 6, 0.1], noHelp: true },
      { key: 'prompts', label: 'gfx.prompts', opts: [O('PC Keys', 'opt.pcKeys'), O('Xbox', 'opt.xbox')] },
      { key: 'skipIntro', label: 'gfx.skipIntro', toggle: true, noHelp: true },
      { key: 'overlay', label: 'gfx.overlay', toggle: true, noHelp: true },
    ] },
  ];

  function optLabel(o) { return o.key ? t(o.key) : o.raw; }
  function tagsHtml(tags) {
    return (tags || []).map((k) => `<span class="tag t-${IMPACT_CLASS[k]}">${esc(t('imp.' + k))}</span>`).join('');
  }

  function renderGraphics() {
    const grid = $('#gfx-grid');
    if (grid.contains(document.activeElement) && document.activeElement.type === 'range') return;
    grid.innerHTML = GFX.map((sec) => `
      <section class="card">
        <h2 class="sec-title">${esc(t(sec.title))}</h2>
        <div>${sec.rows.map(gfxRow).join('')}</div>
      </section>`).join('');
  }

  function gfxRow(r) {
    const id = 'g-' + r.key;
    const val = S.settings[r.key];
    let ctl;
    if (r.toggle) {
      const on = val !== 'Off';
      ctl = `<button type="button" class="switch" role="switch" id="${id}" aria-checked="${on}" aria-label="${esc(t(r.label))}" data-set-toggle="${r.key}"></button>`;
    } else if (r.range) {
      const [min, max, step] = r.range;
      const n = Number.parseFloat(val);
      const v = Number.isFinite(n) ? n : min;
      ctl = `<input type="range" id="${id}" min="${min}" max="${max}" step="${step}" value="${v}" data-set-range="${r.key}"><span class="range-val">${num(v, 2)}</span>`;
    } else {
      const opts = r.opts.slice();
      if (!opts.some(([v]) => v === val)) opts.push([val, { raw: val }]);
      ctl = `<select id="${id}" data-set="${r.key}">${opts.map(([v, o]) => `<option value="${esc(v)}"${v === val ? ' selected' : ''}>${esc(optLabel(o))}</option>`).join('')}</select>`;
    }
    const help = r.noHelp ? '' : `<span class="help">${esc(t(r.label + '.help'))}</span>`;
    const labelEl = r.toggle ? `<span class="lbl">${esc(t(r.label))}${tagsHtml(r.tags)}</span>` : `<label for="${id}">${esc(t(r.label))}${tagsHtml(r.tags)}</label>`;
    return `<div class="set-row"><div class="set-text">${labelEl}${help}</div><div class="set-ctl">${ctl}</div></div>`;
  }

  // ---------------------------------------------------------------- flags
  function flagMatches(f) {
    if (S.flagCat !== 'all' && f.category !== S.flagCat) return false;
    if (S.flagStatus !== 'all' && f.status !== S.flagStatus) return false;
    const q = S.search.trim().toLowerCase();
    if (!q) return true;
    const tx = flagText(f);
    return [tx.name, tx.does, tx.measured, tx.note, ...Object.keys(f.env)].join(' ').toLowerCase().includes(q);
  }

  function renderFlags() {
    const present = STATUSES.filter((st) => S.catalog.flags.some((f) => f.status === st));
    $('#status-chips').hidden = S.flagCat === 'advanced';
    $('#status-chips').innerHTML = [['all', '--text']].concat(present.map((st) => [st, STATUS_COLOR[st]])).map(([st, c]) =>
      `<button type="button" class="pill${S.flagStatus === st ? ' active' : ''}" data-status="${st}"><span class="dot" style="background:var(${c})"></span>${esc(st === 'all' ? t('flags.all') : t('st.' + st))}</button>`).join('');

    const list = $('#flag-list');
    if (S.flagCat === 'advanced') {
      if (!list.contains(document.activeElement)) list.innerHTML = advancedHtml();
    } else {
      const shown = S.catalog.flags.filter(flagMatches);
      list.innerHTML = shown.length ? shown.map(flagHtml).join('') : `<div class="empty">${esc(t('flags.none'))}</div>`;
    }

    $('#legend').innerHTML = present.map((st) =>
      `<div class="legend-row"><span class="dot" style="background:var(${STATUS_COLOR[st]})"></span><span><strong>${esc(t('st.' + st))}</strong> <span class="t">${esc(t('st.' + st + '.help'))}</span></span></div>`).join('');

    const lines = [];
    S.catalog.flags.filter(isOn).forEach((f) => Object.entries(f.env).forEach(([k, v]) => lines.push(`<div>+ ${esc(k)}=${esc(v)}</div>`)));
    extraPairs().forEach((p) => lines.push(`<div class="extra">+ ${esc(p)}</div>`));
    $('#env-diff').innerHTML = lines.length ? lines.join('') : `<span class="none">${esc(t('flags.envEmpty'))}</span>`;
  }

  function flagHtml(f) {
    const tx = flagText(f);
    const on = isOn(f);
    const env = Object.entries(f.env).map(([k, v]) => `${k}=${v}`).join(' · ');
    const cls = STATUS_CLASS[f.status];
    return `
      <article class="flag${on ? ' on' : ''}">
        <div class="flag-head">
          <button type="button" class="switch" role="switch" aria-checked="${on}" aria-label="${esc(tx.name)}" data-flag="${esc(f.id)}"></button>
          <div class="flag-title"><span class="flag-name">${esc(tx.name)}</span><span class="flag-env">${esc(env)}</span></div>
          <span class="badge t-${cls}">${esc(t('st.' + f.status))}</span>
        </div>
        <p>${esc(tx.does)}</p>
        <div class="flag-tags">${tagsHtml(f.impacts)}${tx.note ? `<span class="flag-note">${esc(tx.note)}</span>` : ''}</div>
        ${tx.measured ? `<div class="measure">${ICON.chart}<span>${esc(tx.measured)}</span></div>` : ''}
      </article>`;
  }

  function advancedHtml() {
    const groups = S.catalog.base.map((g) => {
      const tx = g[S.lang] || g.pt;
      const env = Object.entries(g.env).map(([k, v]) => `<div>${esc(k)}=${esc(v)}</div>`).join('');
      return `<article class="flag base-group"><div class="flag-head"><div class="flag-title"><span class="flag-name">${esc(tx.name)}</span></div><span class="badge t-info">${esc(t('st.base'))}</span></div><p>${esc(tx.does)}</p><div class="env-list">${env}</div></article>`;
    }).join('');
    return `
      <article class="flag">
        <div class="flag-title"><span class="flag-name">${esc(t('flags.extra.title'))}</span></div>
        <p>${esc(t('flags.extra.help'))}</p>
        <textarea id="extra-input" spellcheck="false" placeholder="${esc(t('flags.extra.placeholder'))}">${esc(S.settings.extra)}</textarea>
      </article>
      <div class="card" style="padding:14px 16px;gap:4px"><h2 class="h3">${esc(t('flags.base.title'))}</h2><p class="help">${esc(t('flags.base.help'))}</p></div>
      ${groups}`;
  }

  // ---------------------------------------------------------------- tools
  function renderTools() {
    const p = S.paths || {};
    $('#cache-size').textContent = p.cacheFiles ? cacheText() : '—';
    $('#save-found').textContent = p.saveExists ? t('tools.yes') : t('tools.no');
    $('#save-found').style.color = p.saveExists ? 'var(--ok)' : 'var(--muted)';
    const stale = (S.hkids && S.hkids.stale_count) || 0;
    $('#hkid-count').textContent = stale;
    $('#hkid-count').style.color = stale ? 'var(--warn-fg)' : 'var(--ok)';
    const busy = S.prepRunning || S.gameRunning;
    $('#btn-warm').textContent = S.prepRunning ? t('tools.cancel') : t('tools.warm');
    $('#btn-warm').disabled = S.gameRunning;
    $('#btn-reset-cache').disabled = busy;
    $('#btn-import-save').disabled = S.gameRunning;

    const recent = (S.telemetry && S.telemetry.recent) || [];
    if (!recent.length) {
      $('#sessions').innerHTML = `<p class="help">${esc(t('tools.noSessions'))}</p>`;
    } else {
      const bins = BIN_ORDER.filter((b) => recent.some((m) => m.bins.some((x) => x.label === b)));
      const head = [t('tools.session'), t('tools.duration'), t('tools.medianAll'), ...bins, '> 100 ms', 'VRAM', t('play.errors').split(' /')[0]];
      const rows = recent.map((m) => {
        const cells = bins.map((b) => {
          const x = m.bins.find((y) => y.label === b);
          return `<td class="r">${x ? num(x.medianMs) + ' ms' : '—'}</td>`;
        }).join('');
        return `<tr><td>${esc(m.label)}${m.framegenOn ? ' · FG' : ''}</td><td>${num(m.durationS / 60)} ${esc(t('unit.min'))}</td><td class="r">${num(m.medianMs)} ms</td>${cells}<td class="r">${num(m.slowPerMin)} /min</td><td class="r">${int(m.medianVramMb)} MB</td><td class="r" style="color:var(${m.errors ? '--bad-fg' : '--ok'})">${m.errors}</td></tr>`;
      }).join('');
      $('#sessions').innerHTML = `<table><thead><tr>${head.map((h, i) => `<th${i >= 2 ? ' class="r"' : ''}>${esc(h)}</th>`).join('')}</tr></thead><tbody>${rows}</tbody></table>`;
    }

    if (!$('#paths').contains(document.activeElement)) {
      $('#paths').innerHTML = `
        <span class="muted">${esc(t('tools.runtime'))}</span><span class="mono">${esc(p.runtimeRoot)}</span><span></span>
        <span class="muted">${esc(t('tools.game'))}</span><span class="mono">${esc(S.settings.gameDir || '—')}</span><button type="button" class="btn btn-sm" data-act="pick-game">${esc(t('tools.change'))}</button>
        <span class="muted">${esc(t('tools.exe'))}</span><span class="mono">${esc(p.activeExe)}</span><span></span>
        <label class="muted" for="sel-binary">${esc(t('tools.binary'))}</label>
        <span><select id="sel-binary" data-set="binary">
          <option value="Custom Native"${S.settings.binary !== 'Stock' ? ' selected' : ''}>${esc(t('tools.binary.custom'))}</option>
          <option value="Stock"${S.settings.binary === 'Stock' ? ' selected' : ''}>${esc(t('tools.binary.stock'))}</option>
        </select></span><span></span>`;
    }
  }

  function sessionsReport() {
    const recent = (S.telemetry && S.telemetry.recent) || [];
    return recent.map((m) => {
      const bins = m.bins.map((b) => `${b.label}: ${b.medianMs} ms (${b.frames})`).join(', ');
      return `${m.label} | ${(m.durationS / 60).toFixed(1)} min | median ${m.medianMs} ms | ${bins} | >100ms ${m.slowPerMin}/min | VRAM ${m.medianVramMb}/${m.vramBudgetMb} MB | errors ${m.errors}${m.framegenOn ? ' | FG' : ''}\n  ${m.summary}`;
    }).join('\n');
  }

  // --------------------------------------------------------------- events
  function onPrep(p) {
    S.prepRunning = !!p.active;
    $('#prep-phase').textContent = p.phase || t('prep.title');
    $('#prep-pct').textContent = p.percent != null ? `${Math.round(p.percent)} %` : '';
    $('#prep-bar').style.width = `${Math.max(0, Math.min(100, p.percent || 0))}%`;
    $('#prep-detail').textContent = p.detail || p.log_line || p.logLine || '';
    if (!p.active) refresh();
    renderPlay();
    renderTools();
  }
  function onGameState(p) {
    S.gameRunning = !!p.running;
    if (p.hkids) S.hkids = p.hkids;
    if (p.telemetry) S.telemetry = p.telemetry;
    renderAll();
  }

  async function refresh() {
    try {
      const r = await invoke('refresh_telemetry');
      S.telemetry = r.telemetry; S.hkids = r.hkids; S.paths = r.paths;
      renderAll();
    } catch (e) { /* the next poll will do */ }
  }

  async function run(cmd, payload) {
    try { return await invoke(cmd, payload); } catch (e) { toast(e.message, 'err'); return null; }
  }

  async function startWarm() {
    if (S.prepRunning) { await run('cancel_prep'); return; }
    const r = await run('warm_shaders');
    if (r) { S.prepRunning = true; renderAll(); }
  }

  async function onPlay() {
    if (S.gameRunning) {
      const r = await run('kill_game');
      if (r) { S.gameRunning = false; renderAll(); }
      return;
    }
    const r = await run('launch');
    if (!r) return;
    if (r.startedPrep) S.prepRunning = true;
    else { S.gameRunning = true; toast(r.message, 'ok'); }
    renderAll();
  }

  async function pickGame() {
    const r = await run('pick_game_dir');
    if (r && r.picked) { S.settings = r.settings; S.paths = r.paths; S.tier = r.tier; renderAll(); }
  }

  function openEnv() {
    const env = S.tier ? S.tier.env : {};
    $('#env-full').textContent = Object.entries(env).map(([k, v]) => `${k}=${v}`).join('\n');
    $('#env-modal').hidden = false;
    $('#btn-env-close').focus();
  }

  async function copyText(text, okKey) {
    try { await navigator.clipboard.writeText(text); toast(t(okKey), 'ok'); } catch (e) { toast(e.message, 'err'); }
  }

  function toast(message, kind = 'ok') {
    if (!message) return;
    const el = document.createElement('div');
    el.className = `toast ${kind}`;
    el.textContent = message;
    $('#toasts').appendChild(el);
    setTimeout(() => el.remove(), 4200);
  }

  function bind() {
    // window chrome
    $('#titlebar').addEventListener('mousedown', (e) => {
      if (e.button === 0 && !e.target.closest('button')) invoke('win_drag');
    });
    $('#titlebar').addEventListener('dblclick', (e) => { if (!e.target.closest('button')) invoke('win_maximize'); });
    $('#win-min').addEventListener('click', () => invoke('win_minimize'));
    $('#win-max').addEventListener('click', () => invoke('win_maximize'));
    $('#win-close').addEventListener('click', () => invoke('win_close'));
    $$('#lang-group button').forEach((b) => b.addEventListener('click', () => setLang(b.dataset.lang)));

    document.addEventListener('click', (e) => {
      const el = e.target.closest('button, [data-goto]');
      if (!el) return;
      if (el.dataset.view) { S.view = el.dataset.view; renderAll(); $('.main').scrollTop = 0; return; }
      if (el.dataset.goto) { S.view = el.dataset.goto; renderAll(); return; }
      if (el.dataset.cat) { S.flagCat = el.dataset.cat; renderAll(); return; }
      if (el.dataset.status) { S.flagStatus = el.dataset.status; renderFlags(); return; }
      if (el.dataset.flag) {
        const f = S.catalog.flags.find((x) => x.id === el.dataset.flag);
        S.settings.switches = Object.assign({}, S.settings.switches, { [f.id]: !isOn(f) });
        renderAll(); save(); return;
      }
      if (el.dataset.setToggle) { const k = el.dataset.setToggle; setSetting(k, S.settings[k] === 'Off' ? 'On' : 'Off'); return; }
      if (el.dataset.openFolder) { run('open_folder', { target: el.dataset.openFolder }); return; }
      if (el.hasAttribute('data-open-env')) { openEnv(); return; }
      if (el.hasAttribute('data-restore')) { restore(); return; }
      if (el.dataset.act === 'pick-game') { pickGame(); return; }
      if (el.dataset.act === 'warm') { startWarm(); }
    });

    document.addEventListener('change', (e) => {
      const el = e.target;
      if (el.dataset.set) setSetting(el.dataset.set, el.value);
      else if (el.dataset.setRange) setSetting(el.dataset.setRange, Number(el.value).toFixed(2).replace(/0$/, ''));
      else if (el.id === 'chk-precompile') setSetting('precompile', el.checked ? 'On' : 'Off');
      else if (el.id === 'extra-input') { S.settings.extra = el.value.replace(/\s*\n\s*/g, ';').trim(); save(); }
    });
    document.addEventListener('input', (e) => {
      const el = e.target;
      if (el.dataset.setRange) el.nextElementSibling.textContent = num(Number(el.value), 2);
      if (el.id === 'flag-search') { S.search = el.value; renderFlags(); }
    });

    $('#btn-play').addEventListener('click', onPlay);
    $('#btn-warm-play').addEventListener('click', startWarm);
    $('#btn-warm').addEventListener('click', startWarm);
    $('#btn-cancel-prep').addEventListener('click', () => run('cancel_prep'));
    $('#btn-flags-restore').addEventListener('click', () => {
      S.settings.switches = Object.fromEntries(S.catalog.flags.map((f) => [f.id, f.default]));
      renderAll(); save();
    });
    $('#btn-reset-cache').addEventListener('click', async () => {
      if (!window.confirm(t('tools.resetConfirm'))) return;
      const r = await run('reset_shaders');
      if (r) { S.paths = r.paths; toast(r.message, 'ok'); renderAll(); }
    });
    $('#btn-import-save').addEventListener('click', async () => {
      const r = await run('import_save');
      if (r && r.imported) { toast(r.message, 'ok'); refresh(); }
    });
    $('#btn-clean-hkids').addEventListener('click', async () => {
      const r = await run('clean_hkids', { restartSnipping: true });
      if (r) { toast(t('toast.hkids', { n: r.cleaned }), 'ok'); refresh(); }
    });
    $('#btn-copy-report').addEventListener('click', () => copyText(sessionsReport(), 'tools.copied'));
    $('#btn-env-copy').addEventListener('click', () => copyText($('#env-full').textContent, 'env.copied'));
    $('#btn-env-close').addEventListener('click', () => { $('#env-modal').hidden = true; });
    $('#env-modal').addEventListener('click', (e) => { if (e.target.id === 'env-modal') e.currentTarget.hidden = true; });
    $('#env-modal').addEventListener('keydown', (e) => { if (e.key === 'Escape') e.currentTarget.hidden = true; });
  }

  async function restore() {
    const r = await run('apply_recommended');
    if (!r) return;
    S.settings = r.settings; S.paths = r.paths; S.tier = r.tier;
    renderAll();
    toast(t('toast.restored'), 'ok');
  }

  // -------------------------------------------------------------- updates
  // Release notes are Markdown; only what they use is rendered: headings,
  // lists, code blocks, inline code, bold.
  function mdInline(text) {
    return esc(text)
      .replace(/`([^`]+)`/g, '<code>$1</code>')
      .replace(/\*\*([^*]+)\*\*/g, '<strong>$1</strong>');
  }
  function renderMarkdown(md) {
    const out = [];
    let list = null, code = null;
    const closeList = () => { if (list) { out.push(`</${list}>`); list = null; } };
    for (const raw of String(md || '').replace(/\r/g, '').split('\n')) {
      if (raw.startsWith('```')) {
        if (code) { out.push(`<pre>${esc(code.join('\n'))}</pre>`); code = null; } else { closeList(); code = []; }
        continue;
      }
      if (code) { code.push(raw); continue; }
      const line = raw.trim();
      let m;
      if (!line) { closeList(); continue; }
      if ((m = line.match(/^#{1,6}\s+(.*)$/))) { closeList(); out.push(`<h3>${mdInline(m[1])}</h3>`); continue; }
      if ((m = line.match(/^[-*]\s+(.*)$/))) {
        if (list !== 'ul') { closeList(); out.push('<ul>'); list = 'ul'; }
        out.push(`<li>${mdInline(m[1])}</li>`); continue;
      }
      if ((m = line.match(/^\d+\.\s+(.*)$/))) {
        if (list !== 'ol') { closeList(); out.push('<ol>'); list = 'ol'; }
        out.push(`<li>${mdInline(m[1])}</li>`); continue;
      }
      closeList();
      out.push(`<p>${mdInline(line)}</p>`);
    }
    closeList();
    if (code) out.push(`<pre>${esc(code.join('\n'))}</pre>`);
    return out.join('');
  }

  function renderUpdate() {
    const r = S.release;
    const newer = !!(r && r.newer);
    $('#update-current').textContent = S.version || '—';
    let latest = '—';
    if (S.releaseState === 'checking') latest = t('update.checking');
    else if (S.releaseState === 'failed') latest = t('update.failedCheck');
    else if (r) latest = newer ? r.latest : t('update.upToDate', { v: r.latest });
    $('#update-latest').textContent = latest;
    $('#update-latest').className = newer ? 'kicker info' : '';
    $('#sw-update-check').setAttribute('aria-checked', String(S.settings.updateCheck !== 'Off'));
    $('#btn-update-check').disabled = S.releaseState === 'checking' || S.updating;

    $('#update-banner').hidden = !newer;
    if (newer) {
      $('#update-banner-title').textContent = t('update.available', { v: r.latest });
      $('#update-banner-sub').textContent = t('update.youHave', { cur: S.version });
      $('#update-modal-title').textContent = r.name || r.latest;
      $('#update-modal-sub').textContent = t('update.modalSub', { cur: S.version, mb: num(r.assetSize / 1048576, 0) });
    }
    $$('[data-update-install]').forEach((b) => { b.disabled = !newer || S.updating; });
  }

  async function checkUpdate(manual) {
    S.releaseState = 'checking'; renderUpdate();
    try {
      S.release = await invoke('check_update');
      S.releaseState = 'done';
      if (manual && !S.release.newer) toast(t('update.none'), 'ok');
    } catch (e) {
      S.releaseState = 'failed';
      if (manual) toast(e.message, 'err');
    }
    renderUpdate();
  }

  function openUpdateModal() {
    if (!S.release) return;
    $('#update-notes').innerHTML = renderMarkdown(S.release.notes);
    renderUpdate();
    $('#update-modal').hidden = false;
  }

  async function installUpdate() {
    if (!S.release || !S.release.newer || S.updating) return;
    if (S.gameRunning) { toast(t('update.closeGame'), 'err'); return; }
    if (!window.confirm(t('update.confirm', { v: S.release.latest }))) return;
    if ($('#update-modal').hidden) openUpdateModal();
    const r = await run('install_update');
    if (!r) return;
    S.updating = true;
    onUpdateProgress({ phase: t('update.checking'), percent: 0, detail: '' });
    renderUpdate();
  }

  function onUpdateProgress(p) {
    $('#update-box').hidden = false;
    $('#update-phase').textContent = p.phase || '';
    $('#update-pct').textContent = `${Math.round(p.percent || 0)}%`;
    $('#update-bar').style.width = `${Math.max(0, Math.min(100, p.percent || 0))}%`;
    $('#update-detail').textContent = p.detail || '';
  }

  function bindUpdate() {
    $('#btn-update-check').addEventListener('click', () => checkUpdate(true));
    $('#btn-update-page').addEventListener('click', () => run('open_release_page'));
    $('#btn-update-page2').addEventListener('click', () => run('open_release_page'));
    $$('[data-update-open]').forEach((b) => b.addEventListener('click', openUpdateModal));
    $$('[data-update-install]').forEach((b) => b.addEventListener('click', installUpdate));
    $('#sw-update-check').addEventListener('click', (e) => {
      e.preventDefault();
      setSetting('updateCheck', S.settings.updateCheck === 'Off' ? 'On' : 'Off');
    });
    $('#btn-update-close').addEventListener('click', () => { if (!S.updating) $('#update-modal').hidden = true; });
    $('#update-modal').addEventListener('click', (e) => {
      if (e.target.id === 'update-modal' && !S.updating) e.currentTarget.hidden = true;
    });
    $('#update-modal').addEventListener('keydown', (e) => {
      if (e.key === 'Escape' && !S.updating) e.currentTarget.hidden = true;
    });
  }

  // ----------------------------------------------------------------- init
  function hideSplash() {
    const sp = $('#splash');
    if (!sp) return;
    sp.classList.add('done');
    setTimeout(() => sp.remove(), 300);
  }
  async function init() {
    try {
      S.dict = await fetch('/i18n.json').then((r) => r.json());
    } catch (e) { S.dict = { pt: {}, en: {} }; }
    bind();
    bindUpdate();
    try {
      const st = await invoke('get_state');
      Object.assign(S, {
        catalog: st.catalog, hardware: st.hardware, settings: st.settings, recommended: st.recommended,
        cardTier: st.cardTier, recommendedMeasured: st.recommendedMeasured,
        paths: st.paths, tier: st.tier, telemetry: st.telemetry, hkids: st.hkids,
        gameRunning: st.gameRunning, prepRunning: st.prepRunning, version: st.version,
      });
    } catch (e) { hideSplash(); toast(e.message, 'err'); return; }
    S.lang = resolveLang();
    invoke('set_language', { lang: S.lang }).catch(() => {});
    applyStatic();
    renderAll();
    hideSplash();
    if (S.settings.updateCheck !== 'Off') checkUpdate(false);
    // While the game runs its logs grow every second; the game's exit event brings fresh telemetry.
    setInterval(() => { if (!S.prepRunning && !S.gameRunning) refresh(); }, 15000);
  }

  init();
})();
