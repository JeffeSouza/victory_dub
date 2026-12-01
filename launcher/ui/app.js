(() => {
  // ---------- IPC Bridge ----------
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
    else entry.reject(new Error(resp.error || 'Erro desconhecido'));
  };

  window.__onBackendEvent = (evt) => {
    if (!evt) return;
    if (evt.kind === 'prep_progress') handlePrepProgress(evt.payload);
    else if (evt.kind === 'game_state') handleGameState(evt.payload);
    else if (evt.kind === 'hkids_update') {
      if (evt.payload.hkids) state.hkids = evt.payload.hkids;
      if (evt.payload.paths) state.paths = evt.payload.paths;
      renderAll();
    } else if (evt.kind === 'toast') {
      showToast(evt.payload.message, evt.payload.kind || 'ok');
    }
  };

  // ---------- App State ----------
  const state = {
    hardware: null,
    settings: null,
    paths: null,
    tier: null,
    telemetry: null,
    hkids: { stale_count: 0, total_victory_count: 0 },
    gameRunning: false,
    prepRunning: false,
    prepLogLines: [],
  };

  const KEYMAP = [
    {
      group: 'Movimento & Câmera',
      rows: [
        { keys: ['W', 'A', 'S', 'D'], action: 'Mover', pad: 'Left Stick' },
        { keys: ['Shift'], action: 'Correr / Sprint', pad: 'A' },
        { keys: ['Space'], action: 'Pular / Escalar', pad: 'X' },
        { keys: ['Ctrl'], action: 'Agachar / Stealth / Buzina', pad: 'L3' },
        { keys: ['C'], action: 'Olhar para trás / Especial', pad: 'R3' },
        { keys: ['V'], action: 'Mudar câmera', pad: 'View' },
      ],
    },
    {
      group: 'Combate & Armas',
      rows: [
        { keys: ['LMB'], mouse: true, action: 'Atirar / Atacar', pad: 'RT' },
        { keys: ['RMB'], mouse: true, action: 'Mirar', pad: 'LT' },
        { keys: ['R'], action: 'Recarregar / Corpo a corpo', pad: 'B' },
        { keys: ['Q'], action: 'Cobertura / Freio de mão', pad: 'RB' },
        { keys: ['Tab'], action: 'Roda de armas (ou Scroll)', pad: 'LB' },
        { keys: ['G'], action: 'Arremessar / Contexto', pad: 'D-pad Left' },
      ],
    },
    {
      group: 'Interação & Veículo',
      rows: [
        { keys: ['E'], action: 'Interagir / Falar', pad: 'D-pad Right' },
        { keys: ['F'], action: 'Entrar / Sair de veículo', pad: 'Y' },
        { keys: ['M'], action: 'Abrir Celular', pad: 'D-pad Up' },
        { keys: ['Z'], action: 'Minimapa / Roda de personagem', pad: 'D-pad Down' },
      ],
    },
    {
      group: 'Sistema & Emulador',
      rows: [
        { keys: ['Esc', 'P'], action: 'Pausa / Mapa (libera cursor)', pad: 'Menu' },
        { keys: ['F2', '~'], action: 'Alternar captura do Mouse', pad: 'Host' },
        { keys: ['F3'], action: 'Mostrar / Ocultar Overlay FPS', pad: 'Host' },
        { keys: ['F4'], action: 'Sincronizar modo A Pé / Veículo (se W atirar)', pad: 'Host' },
        { keys: ['Alt', 'Enter'], action: 'Alternar Tela Cheia', pad: 'Host' },
      ],
    },
  ];

  // ---------- Toast ----------
  function showToast(msg, kind = 'ok') {
    const stack = document.getElementById('toast-stack');
    const el = document.createElement('div');
    el.className = `toast ${kind}`;
    el.textContent = msg;
    stack.appendChild(el);
    setTimeout(() => {
      el.style.opacity = '0';
      el.style.transform = 'translateY(6px)';
      el.style.transition = 'all 0.2s ease';
      setTimeout(() => el.remove(), 220);
    }, 3200);
  }

  // ---------- Navigation ----------
  function switchView(viewName, subtab = null) {
    document.querySelectorAll('.nav-item').forEach((b) =>
      b.classList.toggle('active', b.dataset.view === viewName)
    );
    document.querySelectorAll('.view').forEach((v) =>
      v.classList.toggle('active', v.id === `view-${viewName}`)
    );
    if (viewName === 'settings' && subtab) switchSubtab(subtab);
  }

  function switchSubtab(tab) {
    document.querySelectorAll('.subnav-item').forEach((b) =>
      b.classList.toggle('active', b.dataset.subtab === tab)
    );
    document.querySelectorAll('.subtab').forEach((s) =>
      s.classList.toggle('active', s.id === `subtab-${tab}`)
    );
  }

  // ---------- Renderers ----------
  function renderAll() {
    if (!state.settings || !state.hardware || !state.paths || !state.tier) return;
    renderHeaderAndPlay();
    renderHardwareAndPerf();
    renderSettingsControls();
    renderControlsView();
    renderToolsView();
  }

  function renderHeaderAndPlay() {
    const { settings, paths, tier, hkids, gameRunning, prepRunning } = state;
    document.getElementById('sidebar-version').textContent = paths.version;
    document.getElementById('about-version').textContent = `Native Rust + WebView2 · ${paths.version}`;
    document.getElementById('about-ini-path').textContent = paths.iniPath;

    const tbPill = document.getElementById('tb-status-pill');
    const heroTitle = document.getElementById('hero-title');
    const heroSub = document.getElementById('hero-sub');
    const dot = document.getElementById('ticket-dot');
    const strip = document.getElementById('ticket-strip');
    const ctaIcon = document.getElementById('ticket-cta-icon');
    const ctaText = document.getElementById('ticket-cta-text');
    const killBtn = document.getElementById('btn-home-kill');
    const buildChip = document.getElementById('ticket-build-chip');

    buildChip.textContent = settings.binary === 'Stock' ? 'STOCK' : 'NATIVE';

    if (prepRunning) {
      tbPill.textContent = 'WARMING SHADERS';
      tbPill.className = 'titlebar-pill warming';
      heroTitle.textContent = 'PREPARING SHADERS';
      heroSub.textContent = 'Compilando shaders e pipelines antes de abrir o jogo...';
      dot.className = 'ticket-dot';
      strip.className = 'ticket-strip';
      ctaIcon.textContent = '◌';
      ctaText.textContent = 'WARMING';
      killBtn.classList.add('hidden');
    } else if (gameRunning) {
      tbPill.textContent = 'RUNNING';
      tbPill.className = 'titlebar-pill running';
      heroTitle.textContent = 'GAME RUNNING';
      heroSub.textContent = `Grand Theft Auto VI em execucao · ${tier.summary}`;
      dot.className = 'ticket-dot running';
      strip.className = 'ticket-strip running';
      ctaIcon.textContent = '●';
      ctaText.textContent = 'RUNNING';
      killBtn.classList.remove('hidden');
    } else if (!paths.gameExeFound) {
      tbPill.textContent = 'SETUP';
      tbPill.className = 'titlebar-pill';
      heroTitle.textContent = 'SELECT GAME FOLDER';
      heroSub.textContent = 'Aponte a pasta do jogo (com game_scarlett_master.exe) em Settings > Motor.';
      dot.className = 'ticket-dot';
      strip.className = 'ticket-strip';
      ctaIcon.textContent = '▶';
      ctaText.textContent = 'SETUP';
      killBtn.classList.add('hidden');
    } else {
      tbPill.textContent = 'READY';
      tbPill.className = 'titlebar-pill';
      heroTitle.textContent = 'READY TO PLAY';
      heroSub.textContent = tier.summary;
      dot.className = 'ticket-dot';
      strip.className = 'ticket-strip';
      ctaIcon.textContent = '▶';
      ctaText.textContent = 'LAUNCH';
      killBtn.classList.add('hidden');
    }

    // Quick prompts toggle button on Home
    const promptsOn = settings.prompts === 'PC Keys';
    document.getElementById('dot-prompts').className = promptsOn ? 'dot-ind' : 'dot-ind off';
    document.getElementById('lbl-home-prompts').textContent = promptsOn ? 'PC Keys: On' : 'Prompts: Xbox';

    // Bottom 3 status cards
    const isCustom = settings.binary !== 'Stock' && paths.customExeExists;
    const buildVal = document.getElementById('stat-build-val');
    buildVal.textContent = isCustom ? 'Native' : 'Stock';
    buildVal.className = `status-val ${isCustom ? 'emerald' : 'amber'}`;
    document.getElementById('stat-build-meta').textContent = isCustom
      ? `victory-amd-jeff · ${promptsOn ? 'PC Keys' : 'Xbox'} + Engine`
      : 'D:\\Games\\GTA\\AMD\\victory.exe';

    const texMax = tier.env.VICTORY_TEXTURE_MAX || '1024';
    document.getElementById('stat-gfx-val').textContent = `${tier.qualityResolved} · ${texMax}px`;
    document.getElementById('stat-gfx-meta').textContent = `${tier.consoleLabel} · ${tier.resolutionResolved} · ${tier.upscalerResolved}${tier.framegenResolved !== 'Off' ? ' + ' + tier.framegenResolved : ''}`;

    const sysVal = document.getElementById('stat-sys-val');
    const stale = hkids.stale_count || 0;
    if (stale > 0) {
      sysVal.textContent = `${stale} HKIDs`;
      sysVal.className = 'status-val coral';
    } else if (!paths.gameExeFound) {
      sysVal.textContent = 'Check';
      sysVal.className = 'status-val amber';
    } else {
      sysVal.textContent = 'OK';
      sysVal.className = 'status-val emerald';
    }
    const cacheGb = (paths.cacheSizeMb / 1024).toFixed(2);
    document.getElementById('stat-sys-meta').textContent = `${state.hardware.gpu.replace('AMD Radeon ', '')} · Cache ${cacheGb} GB · Print ${stale === 0 ? 'OK' : 'Limpar'}`;
  }

  function renderHardwareAndPerf() {
    const { hardware: hw, telemetry: tel, hkids, paths } = state;

    document.getElementById('hw-cpu').textContent = hw.cpu;
    document.getElementById('hw-cpu-sub').textContent = `PROCESSOR / ${hw.threads} threads`;
    document.getElementById('hw-gpu').textContent = hw.gpu;
    document.getElementById('hw-gpu-sub').textContent = `GRAPHICS / ${hw.vram_gb} GB VRAM · ${hw.gpu_gen}`;
    document.getElementById('hw-ram').textContent = `${hw.ram_gb} GB`;
    document.getElementById('hw-os').textContent = hw.os_build ? `${hw.os_name} (${hw.os_build})` : hw.os_name;
    document.getElementById('hw-os-sub').textContent = `SYSTEM / ${hw.screen_width}x${hw.screen_height}`;

    // Real performance card
    const fpsEl = document.getElementById('perf-fps-val');
    const badgeEl = document.getElementById('perf-badge');
    const pillsEl = document.getElementById('perf-pills');
    const markerEl = document.getElementById('perf-marker');
    const detailEl = document.getElementById('perf-detail');

    const latest = tel && tel.latest;
    if (latest) {
      fpsEl.textContent = `${latest.avgFps.toFixed(1)} fps`;
      badgeEl.textContent = latest.rating;
      badgeEl.className =
        'perf-badge ' +
        (latest.rating === 'SMOOTH'
          ? 'smooth'
          : latest.rating === 'PLAYABLE 30'
          ? 'playable30'
          : latest.rating === 'PLAYABLE'
          ? 'playable'
          : 'below');

      const pct = Math.max(2, Math.min(98, (latest.avgFps / 60.0) * 100));
      markerEl.style.left = `${pct}%`;

      const pills = [
        `<span class="metric-pill">1% low <strong>${latest.low1pctFps.toFixed(1)}</strong></span>`,
      ];
      if (latest.peakVramMb > 0) {
        const vGb = (latest.peakVramMb / 1024).toFixed(2);
        const bGb = latest.vramBudgetMb ? `/${(latest.vramBudgetMb / 1024).toFixed(1)}G` : '';
        pills.push(`<span class="metric-pill">VRAM <strong>${vGb}${bGb}</strong></span>`);
      }
      if (latest.peakSharedMb > 0) {
        pills.push(`<span class="metric-pill">SH <strong>${(latest.peakSharedMb / 1024).toFixed(1)}G</strong></span>`);
      }
      if (latest.framegenOn) {
        pills.push(`<span class="metric-pill">FG <strong>~${Math.round(latest.avgFps * 2)} disp</strong></span>`);
      }
      if (latest.pcPromptsActive) {
        pills.push(`<span class="metric-pill">HUD <strong>PC Keys</strong></span>`);
      }
      pillsEl.innerHTML = pills.join('');

      const mins = Math.floor(latest.durationS / 60);
      const secs = Math.round(latest.durationS % 60);
      detailEl.textContent = `Última sessão (${latest.label}): geralmente ${Math.round(latest.rangeLowFps)} a ${Math.round(latest.rangeHighFps)} fps · duração ${mins}m ${secs}s · ${latest.gameplayFrames.toLocaleString()} frames.`;
    } else {
      fpsEl.textContent = '-- fps';
      badgeEl.textContent = 'SEM LOGS';
      badgeEl.className = 'perf-badge';
      markerEl.style.left = '4%';
      pillsEl.innerHTML = '';
      detailEl.textContent = 'Nenhuma sessão medida encontrada em D:\\Games\\GTA\\AMD\\logs.';
    }

    // Dynamic smart notes
    const notes = [];
    if (hw.gpu_gen === 'RDNA2' && hw.vram_gb <= 8) {
      notes.push(`<strong>RX 6600 8 GB otimizada:</strong> <span class="mono">POOL_SMALL=1</span> (alinhamento 4 KB) e <span class="mono">WINDOW_TAILS=1</span> mantêm texturas 1024 px sob controle.`);
    }
    if (hw.ram_gb >= 24) {
      notes.push(`<strong>${hw.ram_gb} GB RAM detectados:</strong> janelas mantidas em RAM (<span class="mono">FILE_PHYSICAL=0</span>) eliminando travamentos de leitura em SSD.`);
    }
    if (latest && latest.peakVramMb > 0 && latest.vramBudgetMb > 0) {
      const ratio = latest.peakVramMb / latest.vramBudgetMb;
      if (ratio > 0.94) {
        notes.push(`<strong>Alerta VRAM na última sessão:</strong> pico de ${(latest.peakVramMb / 1024).toFixed(2)} GB encostou no budget (${(latest.vramBudgetMb / 1024).toFixed(2)} GB). Prefira 936p ou Modo Performance se travar.`);
      } else {
        notes.push(`<strong>VRAM saudável na última sessão:</strong> pico de ${(latest.peakVramMb / 1024).toFixed(2)} GB abaixo do limite do Windows (${(latest.vramBudgetMb / 1024).toFixed(2)} GB).`);
      }
    }
    notes.push(
      hkids.stale_count === 0
        ? `<strong>Bug de print AMD protegido:</strong> 0 entradas órfãs em <span class="mono">HKCU\\Software\\AMD\\HKIDs</span>.`
        : `<strong>${hkids.stale_count} entradas órfãs de AMD HKIDs encontradas:</strong> limpe na aba Tools ou ao iniciar o jogo.`
    );
    if (paths.customExeExists) {
      notes.push(`<strong>Build nativa ativa:</strong> compilada localmente para ${hw.threads} threads com hook <span class="mono">PC Keys</span> e patches de engine.`);
    }
    document.getElementById('pc-notes-list').innerHTML = notes.map((n) => `<li>${n}</li>`).join('');

    // Recent sessions table
    const sessEl = document.getElementById('recent-sessions-list');
    const recent = (tel && tel.recent) || [];
    if (recent.length === 0) {
      sessEl.innerHTML = `<div class="session-meta">Nenhuma sessão registrada ainda.</div>`;
    } else {
      sessEl.innerHTML = recent
        .map((r) => {
          const vramTxt = r.peakVramMb ? ` · ${(r.peakVramMb / 1024).toFixed(1)} GB VRAM` : '';
          const tag = r.pcPromptsActive ? ' · PC Keys' : '';
          return `
            <div class="session-row">
              <div class="session-meta">
                <strong>${r.label}${tag}</strong>
                <span>${r.summary ? r.summary.slice(0, 44) : 'Sessão GTA VI'}${vramTxt}</span>
              </div>
              <div class="session-fps">
                ${r.avgFps.toFixed(1)} fps
                <small>1% low ${r.low1pctFps.toFixed(1)}</small>
              </div>
            </div>`;
        })
        .join('');
    }
  }

  function renderSettingsControls() {
    const s = state.settings;
    document.querySelectorAll('.seg-group[data-setting]').forEach((grp) => {
      const key = grp.dataset.setting;
      const cur = s[key];
      grp.querySelectorAll('.seg-btn').forEach((btn) => {
        btn.classList.toggle('active', btn.dataset.val === cur);
      });
    });

    document.querySelectorAll('select[data-select]').forEach((sel) => {
      const key = sel.dataset.select;
      if ([...sel.options].some((o) => o.value === s[key])) {
        sel.value = s[key];
      }
    });

    document.getElementById('input-game-dir').value = s.gameDir || '';
    document.getElementById('input-extra').value = s.extra || '';

    // Env preview
    const envEntries = Object.entries(state.tier.env || {});
    document.getElementById('env-count').textContent = envEntries.length;
    document.getElementById('env-preview').textContent = envEntries
      .map(([k, v]) => `${k}=${v}`)
      .join('\n');
  }

  function renderControlsView() {
    const pcKeys = state.settings.prompts === 'PC Keys';
    const preview = document.getElementById('keycap-preview');
    if (pcKeys) {
      preview.innerHTML = `
        <span class="preview-label">PREVIEW NO HUD (PC KEYS):</span>
        <span class="keycap">Shift</span><span class="keycap">Space</span><span class="keycap">E</span>
        <span class="keycap">F</span><span class="keycap">R</span><span class="keycap">Q</span>
        <span class="keycap">Tab</span><span class="keycap">Ctrl</span><span class="keycap">C</span>
        <span class="keycap mouse">LMB</span><span class="keycap mouse">RMB</span>`;
    } else {
      preview.innerHTML = `
        <span class="preview-label">PREVIEW NO HUD (XBOX):</span>
        <span class="keycap xbox">A</span><span class="keycap xbox">B</span><span class="keycap xbox">X</span>
        <span class="keycap xbox">Y</span><span class="keycap xbox">LB</span><span class="keycap xbox">RB</span>
        <span class="keycap xbox">LT</span><span class="keycap xbox">RT</span><span class="keycap xbox">L3</span>
        <span class="keycap xbox">R3</span>`;
    }

    const grid = document.getElementById('keymap-grid');
    if (!grid.dataset.built) {
      grid.dataset.built = '1';
      grid.innerHTML = KEYMAP.map(
        (g) => `
          <div class="glass-card">
            <div class="keymap-group-title">${g.group}</div>
            ${g.rows
              .map(
                (r) => `
              <div class="keymap-row">
                <div class="keymap-keys">${r.keys
                  .map((k) => `<span class="keycap${r.mouse ? ' mouse' : ''}">${k}</span>`)
                  .join('')}</div>
                <div class="keymap-action">${r.action}</div>
                <div class="keymap-pad">${r.pad}</div>
              </div>`
              )
              .join('')}
          </div>`
      ).join('');
    }
  }

  function renderToolsView() {
    const { paths, hkids, prepRunning } = state;
    document.getElementById('tools-cache-meta').textContent = `Cache atual: ${(paths.cacheSizeMb / 1024).toFixed(2)} GB (${paths.cacheFiles} arquivos) em ${paths.runtimeRoot}\\cache`;

    const hkidPill = document.getElementById('hkid-pill');
    hkidPill.textContent = hkids.stale_count === 0 ? '0 órfãs · OK' : `${hkids.stale_count} órfãs`;
    hkidPill.className = `pill-tag ${hkids.stale_count === 0 ? 'emerald' : 'coral'}`;

    const savePill = document.getElementById('save-pill');
    savePill.textContent = paths.saveExists ? 'Save detectado' : 'Sem save';
    savePill.className = `pill-tag ${paths.saveExists ? 'emerald' : ''}`;

    document.getElementById('btn-tools-cancel').classList.toggle('hidden', !prepRunning);
  }

  // ---------- Live Events ----------
  function handlePrepProgress(prog) {
    state.prepRunning = !!prog.active;
    const homeBox = document.getElementById('home-prep-box');
    const homeFill = document.getElementById('home-prep-fill');
    const toolsFill = document.getElementById('tools-prep-fill');
    const toolsLog = document.getElementById('tools-prep-log');

    if (prog.active || prog.done || prog.error) {
      homeBox.classList.toggle('hidden', !prog.active);
      document.getElementById('home-prep-phase').textContent =
        prog.step > 0 ? `Etapa ${prog.step}/${prog.totalSteps}: ${prog.phase}` : prog.phase;
      document.getElementById('home-prep-pct').textContent = `${Math.round(prog.percent)}%`;
      document.getElementById('home-prep-detail').textContent = prog.detail;
      homeFill.style.width = `${prog.percent}%`;
      toolsFill.style.width = `${prog.percent}%`;

      if (prog.logLine) {
        state.prepLogLines.push(prog.logLine);
        if (state.prepLogLines.length > 80) state.prepLogLines.shift();
        toolsLog.textContent = state.prepLogLines.join('\n');
        toolsLog.scrollTop = toolsLog.scrollHeight;
      }
    }
    renderHeaderAndPlay();
    renderToolsView();
  }

  function handleGameState(payload) {
    state.gameRunning = !!payload.running;
    if (payload.hkids) state.hkids = payload.hkids;
    if (payload.telemetry) state.telemetry = payload.telemetry;
    renderAll();
  }

  // ---------- Save helper ----------
  async function persistSettings(patch) {
    const next = { ...state.settings, ...patch };
    try {
      const res = await invoke('save_settings', next);
      state.settings = res.settings;
      state.paths = res.paths;
      state.tier = res.tier;
      renderAll();
    } catch (e) {
      showToast(e.message, 'err');
    }
  }

  // ---------- Wire DOM Events ----------
  function bindEvents() {
    // Window controls + dragging
    document.getElementById('btn-min').addEventListener('click', () => invoke('win_minimize'));
    document.getElementById('btn-max').addEventListener('click', () => invoke('win_maximize'));
    document.getElementById('btn-close').addEventListener('click', () => invoke('win_close'));
    const dragZone = document.querySelector('[data-drag]');
    dragZone.addEventListener('mousedown', (e) => {
      if (e.button === 0) invoke('win_drag');
    });
    dragZone.addEventListener('dblclick', () => invoke('win_maximize'));

    // Main nav & subnav
    document.querySelectorAll('.nav-item').forEach((btn) =>
      btn.addEventListener('click', () => switchView(btn.dataset.view))
    );
    document.querySelectorAll('.subnav-item').forEach((btn) =>
      btn.addEventListener('click', () => switchSubtab(btn.dataset.subtab))
    );
    document.querySelectorAll('[data-nav]').forEach((el) =>
      el.addEventListener('click', () => {
        const [v, sub] = el.dataset.nav.split(':');
        switchView(v, sub);
      })
    );

    // Launch ticket click
    document.getElementById('ticket-launch-btn').addEventListener('click', async () => {
      if (state.prepRunning) {
        showToast('Aguarde a compilacao de shaders terminar.', 'ok');
        return;
      }
      if (state.gameRunning) {
        showToast('GTA VI ja esta em execucao!', 'ok');
        return;
      }
      if (!state.paths.gameExeFound) {
        switchView('settings', 'engine');
        showToast('Selecione a pasta do jogo primeiro.', 'err');
        return;
      }
      try {
        state.prepLogLines = [];
        const res = await invoke('launch');
        if (res.startedPrep) {
          state.prepRunning = true;
          renderAll();
        } else if (res.message) {
          showToast(res.message, 'ok');
        }
      } catch (e) {
        showToast(e.message, 'err');
      }
    });

    // Home quick buttons
    document.getElementById('btn-home-warm').addEventListener('click', startWarmShaders);
    document.getElementById('btn-tools-warm').addEventListener('click', startWarmShaders);
    document.getElementById('btn-cancel-prep-home').addEventListener('click', () => invoke('cancel_prep'));
    document.getElementById('btn-tools-cancel').addEventListener('click', () => invoke('cancel_prep'));

    document.getElementById('btn-home-prompts').addEventListener('click', () => {
      const next = state.settings.prompts === 'PC Keys' ? 'Xbox' : 'PC Keys';
      persistSettings({ prompts: next });
      showToast(`Icones alterados para ${next}`, 'ok');
    });

    document.getElementById('btn-home-kill').addEventListener('click', async () => {
      try {
        await invoke('kill_game');
        showToast('Processo victory.exe encerrado.', 'ok');
      } catch (e) {
        showToast(e.message, 'err');
      }
    });

    // Segmented controls & selects
    document.querySelectorAll('.seg-group[data-setting]').forEach((grp) => {
      const key = grp.dataset.setting;
      grp.querySelectorAll('.seg-btn').forEach((btn) => {
        btn.addEventListener('click', () => {
          if (state.settings[key] === btn.dataset.val) return;
          persistSettings({ [key]: btn.dataset.val });
        });
      });
    });

    document.querySelectorAll('select[data-select]').forEach((sel) => {
      sel.addEventListener('change', () => {
        persistSettings({ [sel.dataset.select]: sel.value });
      });
    });

    // Recommended preset CTA
    document.getElementById('btn-apply-recommended').addEventListener('click', async () => {
      try {
        const res = await invoke('apply_recommended');
        state.settings = res.settings;
        state.paths = res.paths;
        state.tier = res.tier;
        renderAll();
        showToast('Preset recomendado RX 6600 8 GB aplicado e salvo!', 'ok');
      } catch (e) {
        showToast(e.message, 'err');
      }
    });

    // Refresh telemetry
    document.getElementById('btn-refresh-tel').addEventListener('click', async () => {
      const res = await invoke('refresh_telemetry');
      state.telemetry = res.telemetry;
      state.hkids = res.hkids;
      state.paths = res.paths;
      renderAll();
      showToast('Telemetria atualizada!', 'ok');
    });

    // Engine inputs
    document.getElementById('btn-pick-gamedir').addEventListener('click', async () => {
      const res = await invoke('pick_game_dir');
      if (res.picked) {
        state.settings = res.settings;
        state.paths = res.paths;
        state.tier = res.tier;
        renderAll();
        showToast('Pasta do jogo atualizada!', 'ok');
      }
    });

    document.getElementById('btn-save-extra').addEventListener('click', () => {
      const val = document.getElementById('input-extra').value.trim();
      persistSettings({ extra: val });
      showToast('Switches avancados salvos!', 'ok');
    });

    document.getElementById('btn-toggle-env').addEventListener('click', () => {
      document.getElementById('env-preview').classList.toggle('hidden');
    });

    // Tools buttons
    document.getElementById('btn-clean-hkids').addEventListener('click', async () => {
      try {
        const res = await invoke('clean_hkids', { restartSnipping: true });
        state.hkids = res;
        renderAll();
        showToast(
          res.cleaned > 0
            ? `${res.cleaned} entradas AMD HKIDs limpas! Print destravado.`
            : 'Registro AMD HKIDs ja estava limpo!',
          'ok'
        );
      } catch (e) {
        showToast(e.message, 'err');
      }
    });

    document.getElementById('btn-import-save').addEventListener('click', async () => {
      try {
        const res = await invoke('import_save');
        if (res.imported) showToast(res.message || 'Save importado!', 'ok');
      } catch (e) {
        showToast(e.message, 'err');
      }
    });

    document.getElementById('btn-reset-shaders').addEventListener('click', async () => {
      try {
        const res = await invoke('reset_shaders');
        state.paths = res.paths;
        renderAll();
        showToast(res.message, 'ok');
      } catch (e) {
        showToast(e.message, 'err');
      }
    });

    document.querySelectorAll('[data-open]').forEach((btn) =>
      btn.addEventListener('click', () => invoke('open_folder', { target: btn.dataset.open }))
    );
  }

  async function startWarmShaders() {
    if (state.prepRunning) return;
    try {
      state.prepLogLines = [];
      await invoke('warm_shaders');
      state.prepRunning = true;
      renderAll();
      showToast('Aquecimento de shaders iniciado!', 'ok');
    } catch (e) {
      showToast(e.message, 'err');
    }
  }

  // ---------- Animated floating warm embers (Leila signature atmosphere) ----------
  function initEmbers() {
    const canvas = document.getElementById('ember-canvas');
    const ctx = canvas.getContext('2d');
    let w = 0, h = 0;
    const colors = ['#ff7c4d', '#ff5474', '#ffaa66', '#e63c8c'];
    const particles = Array.from({ length: 46 }, () => ({
      x: Math.random(),
      y: Math.random(),
      r: 0.9 + Math.random() * 1.9,
      vy: 0.00018 + Math.random() * 0.00042,
      vx: (Math.random() - 0.5) * 0.00018,
      alpha: 0.16 + Math.random() * 0.52,
      phase: Math.random() * Math.PI * 2,
      color: colors[Math.floor(Math.random() * colors.length)],
    }));

    function resize() {
      w = canvas.width = window.innerWidth;
      h = canvas.height = window.innerHeight;
    }
    resize();
    window.addEventListener('resize', resize);

    let last = 0;
    function tick(now) {
      requestAnimationFrame(tick);
      if (document.hidden || state.gameRunning) return;
      if (now - last < 32) return; // gentle 30 fps for near-zero CPU/GPU overhead
      last = now;
      ctx.clearRect(0, 0, w, h);
      for (const p of particles) {
        p.y -= p.vy;
        p.x += p.vx + Math.sin(now * 0.0007 + p.phase) * 0.00009;
        if (p.y < -0.02) {
          p.y = 1.03;
          p.x = Math.random();
        }
        if (p.x < -0.02) p.x = 1.02;
        if (p.x > 1.02) p.x = -0.02;
        const pulse = 0.65 + 0.35 * Math.sin(now * 0.0018 + p.phase);
        ctx.globalAlpha = p.alpha * pulse;
        ctx.fillStyle = p.color;
        ctx.beginPath();
        ctx.arc(p.x * w, p.y * h, p.r, 0, Math.PI * 2);
        ctx.fill();
      }
      ctx.globalAlpha = 1;
    }
    requestAnimationFrame(tick);
  }

  // ---------- Boot ----------
  async function boot() {
    bindEvents();
    initEmbers();
    try {
      const data = await invoke('get_state');
      Object.assign(state, data);
      renderAll();
    } catch (e) {
      showToast('Falha ao carregar estado inicial: ' + e.message, 'err');
    }
  }

  document.addEventListener('DOMContentLoaded', boot);
})();
