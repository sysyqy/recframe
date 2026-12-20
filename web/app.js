(() => {
  const root = document.documentElement;
  // 版本号集中在这里一处；HTML 里的下载链接是未加载 JS 前的兜底，同一版本。
  const APP_VERSION = "0.5.9";
  const REPO = "sysyqy/recframe";
  const ZIP_NAME = `RECFrame-v${APP_VERSION}-windows-x64.zip`;
  const EXE_NAME = `RECFrame-v${APP_VERSION}.exe`;
  const ZIP_URL = `https://github.com/${REPO}/releases/download/v${APP_VERSION}/${ZIP_NAME}`;
  const EXE_URL = `https://github.com/${REPO}/releases/download/v${APP_VERSION}/${EXE_NAME}`;

  let lang = "zh";
  const TITLE_ZH = document.title;
  const TEXT_EN = window.RECFRAME_TEXT_EN || {};
  const textOriginals = new WeakMap();
  const $ = (sel, el = document) => el.querySelector(sel);
  const $$ = (sel, el = document) => Array.from(el.querySelectorAll(sel));

  // ---------- 提示音：与 crates/platform-windows/src/sound.rs 同一张合成矩阵 ----------
  // 分音表：(频率倍数, 音量, 衰减倍率)
  const PARTIALS = {
    soft: [[1.0, 1.0, 1.0], [2.0, 0.26, 1.7], [3.01, 0.09, 2.6], [4.17, 0.04, 3.6]],
    chime: [[1.0, 1.0, 1.0], [2.0, 0.26, 1.7], [3.01, 0.09, 2.6], [4.17, 0.04, 3.6]],
    glass: [[1.0, 1.0, 1.0], [2.76, 0.20, 1.9], [5.40, 0.07, 3.1]],
    marimba: [[1.0, 1.0, 1.0], [4.0, 0.16, 2.6], [9.2, 0.05, 4.2]],
    tick: [[1.0, 1.0, 1.0], [2.0, 0.10, 2.4], [3.0, 0.035, 3.4]],
    pop: [[1.0, 1.0, 1.0], [2.0, 0.30, 1.5], [3.0, 0.10, 2.2]],
  };
  // 每组：第一声 f1/d1、第二声 f2/d2、两声起音间隔 offset、总增益 gain。
  // 顺序 start / pause / resume / stop，数值与 sound.rs 的 SOFT/CHIME/GLASS/MARIMBA/TICK/POP 一致。
  const CUES = {
    soft: {
      start:  { f1: 523.25, d1: 0.16, f2: 659.25, d2: 0.22, offset: 0.07,  gain: 0.16 },
      pause:  { f1: 587.33, d1: 0.12, f2: 440.00, d2: 0.18, offset: 0.06,  gain: 0.13 },
      resume: { f1: 440.00, d1: 0.12, f2: 587.33, d2: 0.18, offset: 0.06,  gain: 0.13 },
      stop:   { f1: 659.25, d1: 0.16, f2: 523.25, d2: 0.26, offset: 0.075, gain: 0.15 },
    },
    chime: {
      start:  { f1: 783.99, d1: 0.26, f2: 1046.50, d2: 0.34, offset: 0.105, gain: 0.17 },
      pause:  { f1: 1046.50, d1: 0.22, f2: 783.99, d2: 0.30, offset: 0.09,  gain: 0.15 },
      resume: { f1: 783.99, d1: 0.22, f2: 1046.50, d2: 0.30, offset: 0.09,  gain: 0.15 },
      stop:   { f1: 1046.50, d1: 0.26, f2: 783.99, d2: 0.38, offset: 0.105, gain: 0.16 },
    },
    glass: {
      start:  { f1: 1318.51, d1: 0.10, f2: 1975.53, d2: 0.16, offset: 0.045, gain: 0.12 },
      pause:  { f1: 1661.22, d1: 0.09, f2: 1244.51, d2: 0.14, offset: 0.04,  gain: 0.10 },
      resume: { f1: 1244.51, d1: 0.09, f2: 1661.22, d2: 0.14, offset: 0.04,  gain: 0.10 },
      stop:   { f1: 1975.53, d1: 0.10, f2: 1318.51, d2: 0.18, offset: 0.05,  gain: 0.11 },
    },
    marimba: {
      start:  { f1: 523.25, d1: 0.18, f2: 783.99, d2: 0.22, offset: 0.09, gain: 0.15 },
      pause:  { f1: 783.99, d1: 0.15, f2: 587.33, d2: 0.18, offset: 0.08, gain: 0.13 },
      resume: { f1: 587.33, d1: 0.15, f2: 783.99, d2: 0.18, offset: 0.08, gain: 0.13 },
      stop:   { f1: 783.99, d1: 0.18, f2: 523.25, d2: 0.24, offset: 0.09, gain: 0.14 },
    },
    tick: {
      start:  { f1: 1046.50, d1: 0.045, f2: 1567.98, d2: 0.07, offset: 0.03,  gain: 0.12 },
      pause:  { f1: 880.00,  d1: 0.04,  f2: 660.00,  d2: 0.06, offset: 0.03,  gain: 0.10 },
      resume: { f1: 660.00,  d1: 0.04,  f2: 880.00,  d2: 0.06, offset: 0.03,  gain: 0.10 },
      stop:   { f1: 1567.98, d1: 0.045, f2: 1046.50, d2: 0.09, offset: 0.035, gain: 0.11 },
    },
    pop: {
      start:  { f1: 392.00, d1: 0.10, f2: 587.33, d2: 0.14, offset: 0.05,  gain: 0.15 },
      pause:  { f1: 523.25, d1: 0.09, f2: 392.00, d2: 0.12, offset: 0.045, gain: 0.13 },
      resume: { f1: 392.00, d1: 0.09, f2: 523.25, d2: 0.12, offset: 0.045, gain: 0.13 },
      stop:   { f1: 587.33, d1: 0.10, f2: 392.00, d2: 0.16, offset: 0.05,  gain: 0.14 },
    },
  };
  const STYLE_OPTS = [
    ["soft", "柔和", "Soft"],
    ["chime", "双音", "Chime"],
    ["glass", "玻璃", "Glass"],
    ["marimba", "木琴", "Marimba"],
    ["tick", "极简", "Tick"],
    ["pop", "气泡", "Pop"],
  ];
  let soundStyle = "soft";
  let audioCtx = null;
  let audioUnlocked = false;

  function ensureAudio() {
    const AC = window.AudioContext || window.webkitAudioContext;
    if (!AC) return null;
    if (!audioCtx) audioCtx = new AC();
    return audioCtx;
  }
  function unlockAudioOnce() {
    if (audioUnlocked) return;
    audioUnlocked = true;
    try {
      const ctx = ensureAudio();
      if (ctx && ctx.state === "suspended") ctx.resume().catch(() => {});
    } catch (e) {}
  }
  ["pointerdown", "keydown", "touchstart"].forEach((ev) => {
    document.addEventListener(ev, unlockAudioOnce, { passive: true });
  });

  // 单声：起音 4ms、基础衰减 5.6 / max(dur, 0.03)、尾音 0.045s 平方收束，与 sound.rs 的 note() 一致。
  function synthNote(ctx, out, t0, freq, dur, partials) {
    const baseDecay = 5.6 / Math.max(dur, 0.03);
    partials.forEach(([ratio, amp, damp]) => {
      const osc = ctx.createOscillator();
      const g = ctx.createGain();
      osc.type = "sine";
      osc.frequency.setValueAtTime(freq * ratio, t0);
      g.gain.setValueAtTime(0.0001, t0);
      g.gain.linearRampToValueAtTime(Math.max(amp, 0.0002), t0 + 0.004);
      const endAmp = amp * Math.exp(-Math.max(dur, 0.001) * baseDecay * damp);
      g.gain.exponentialRampToValueAtTime(Math.max(endAmp, 0.0002), t0 + Math.max(dur, 0.005));
      g.gain.exponentialRampToValueAtTime(0.0001, t0 + dur + 0.045);
      osc.connect(g);
      g.connect(out);
      osc.start(t0);
      osc.stop(t0 + dur + 0.06);
    });
  }
  function playCue(kind = "start", style = soundStyle) {
    try {
      const ctx = ensureAudio();
      if (!ctx) return;
      const cueSet = CUES[style] || CUES.soft;
      const spec = cueSet[kind] || cueSet.start;
      const partials = PARTIALS[style] || PARTIALS.soft;
      const t0 = ctx.currentTime + 0.015;
      const master = ctx.createGain();
      master.gain.value = spec.gain;
      master.connect(ctx.destination);
      synthNote(ctx, master, t0, spec.f1, spec.d1, partials);
      synthNote(ctx, master, t0 + spec.offset, spec.f2, spec.d2, partials);
      if (ctx.state === "suspended") ctx.resume().catch(() => {});
    } catch (e) {}
  }

  // ---------- 主题：自动 / 浅色 / 深色 ----------
  const topNav = $("#top-nav");
  const themeBtn = $("#theme-toggle");
  const themeLabel = $("#theme-label");
  const media = window.matchMedia ? matchMedia("(prefers-color-scheme: dark)") : null;
  const modes = ["auto", "light", "dark"];
  const labels = { auto: "自动", light: "浅色", dark: "深色" };
  let mode = "auto";
  try {
    const saved = localStorage.getItem("recframe-theme");
    if (modes.includes(saved)) mode = saved;
  } catch (e) {}
  function effective(next) {
    if (next !== "auto") return next;
    return media && media.matches ? "dark" : "light";
  }
  function applyTheme(next, persist = true) {
    mode = next;
    const actual = effective(next);
    root.setAttribute("data-theme", actual);
    const words = lang === "en" ? { auto: "Auto", light: "Light", dark: "Dark" } : labels;
    if (themeLabel) themeLabel.textContent = words[next];
    if (themeBtn) themeBtn.title = next === "auto" ? (lang === "en" ? "Follow system" : "跟随系统") : words[next];
    const meta = $('meta[name="theme-color"]');
    if (meta) meta.setAttribute("content", actual === "dark" ? "#111316" : "#faf9f5");
    if (!persist) return;
    try {
      if (next === "auto") localStorage.removeItem("recframe-theme");
      else localStorage.setItem("recframe-theme", next);
    } catch (e) {}
  }
  applyTheme(mode, false);
  if (media) {
    const onChange = () => { if (mode === "auto") applyTheme("auto", false); };
    if (media.addEventListener) media.addEventListener("change", onChange);
    else if (media.addListener) media.addListener(onChange);
  }
  if (themeBtn) themeBtn.addEventListener("click", () => applyTheme(modes[(modes.indexOf(mode) + 1) % modes.length]));

  if (topNav) {
    const onScroll = () => topNav.classList.toggle("is-scrolled", scrollY > 8);
    addEventListener("scroll", onScroll, { passive: true });
    onScroll();
  }

  // ---------- 首屏演示：空闲 / 录制 / 暂停 ----------
  const win = $("#demo-window");
  const recBtn = $("#demo-rec-btn");
  const pauseBtn = $("#demo-pause-btn");
  const sceneBtn = $("#demo-scene-btn");
  const winTitle = $("#demo-win-title");
  const tallyLabel = $("#tally-label");
  const tallyTime = $("#tally-time");
  const heroScenes = $$(".scene-view");
  const SCENE_ORDER = ["code", "article", "design"];
  const SCENE_TITLES = { code: "代码录屏", article: "文档录屏", design: "设计稿录屏" };
  const SCENE_TITLES_EN = { code: "Code capture", article: "Document capture", design: "Design capture" };
  let sceneIdx = 0;
  let demoState = "idle";
  let demoSecs = 8;
  const pad = (n) => String(n).padStart(2, "0");
  const L = (zh, en) => (lang === "en" ? en : zh);

  function applyStaticText() {
    if (!document.body) return;
    const skipTags = new Set(["SCRIPT", "STYLE", "NOSCRIPT", "TEXTAREA"]);
    const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT, {
      acceptNode(node) {
        const p = node.parentElement;
        if (!p || skipTags.has(p.tagName)) return NodeFilter.FILTER_REJECT;
        if (p.closest("[data-i18n],[data-i18n-html],#feature-mock")) return NodeFilter.FILTER_REJECT;
        return NodeFilter.FILTER_ACCEPT;
      },
    });
    const nodes = [];
    while (walker.nextNode()) nodes.push(walker.currentNode);
    nodes.forEach((node) => {
      if (!textOriginals.has(node)) textOriginals.set(node, node.nodeValue);
      const orig = textOriginals.get(node);
      const key = orig.trim();
      if (!key) return;
      if (lang === "en") {
        const val = TEXT_EN[key];
        if (val) {
          const lead = orig.match(/^\s*/)[0];
          const tail = orig.match(/\s*$/)[0];
          node.nodeValue = lead + val + tail;
        }
      } else {
        node.nodeValue = orig;
      }
    });
    document.title = lang === "en"
      ? "RECFrame · Light, fast, refined screen recorder"
      : TITLE_ZH;
  }
  const saveLang = (next) => {
    lang = next;
    root.lang = next === "en" ? "en" : "zh-CN";
    const langBtn = $("#lang-toggle");
    if (langBtn) {
      langBtn.textContent = next === "en" ? "中文" : "EN";
      langBtn.title = next === "en" ? "切换到中文" : "Switch to English";
      langBtn.setAttribute("aria-label", next === "en" ? "切换到中文" : "Switch language");
    }
    const dict = I18N[next] || I18N.zh;
    $$("[data-i18n]").forEach((el) => {
      const v = dict[el.dataset.i18n];
      if (typeof v === "string") el.textContent = v;
    });
    $$("[data-i18n-html]").forEach((el) => {
      const v = dict[el.dataset.i18nHtml];
      if (typeof v === "string") el.innerHTML = v;
    });
    applyStaticText();
    const ghEl = $("#nav-github");
    if (ghEl) { ghEl.title = dict.repo; ghEl.setAttribute("aria-label", dict.repo); }
    fillStyleSelects();
    if (typeof applyTheme === "function" && typeof mode === "string") applyTheme(mode, false);
    paintHero();
    paintGuide();
    paintLogMore();
    try { localStorage.setItem("recframe-lang", next); } catch (e) {}
  };

  function paintHero() {
    if (!win) return;
    const busy = demoState !== "idle";
    win.classList.toggle("is-recording", demoState === "recording");
    win.classList.toggle("is-paused", demoState === "paused");
    win.classList.toggle("is-idle", demoState === "idle");
    if (recBtn) {
      recBtn.textContent = busy ? L("结束演示", "Stop demo") : L("开始演示", "Start demo");
      recBtn.setAttribute("aria-pressed", String(busy));
    }
    if (pauseBtn) {
      pauseBtn.textContent = demoState === "paused" ? L("继续", "Resume") : L("暂停", "Pause");
      pauseBtn.disabled = !busy;
    }
    if (tallyLabel) tallyLabel.textContent = demoState === "idle" ? "STBY" : demoState === "paused" ? "PAUSED" : "REC";
    if (tallyTime) tallyTime.textContent = demoState === "idle" ? "--:--" : `${pad(Math.floor(demoSecs / 60))}:${pad(demoSecs % 60)}`;
    if (winTitle) winTitle.textContent = L(SCENE_TITLES[SCENE_ORDER[sceneIdx]] || "代码录屏", SCENE_TITLES_EN[SCENE_ORDER[sceneIdx]] || "Code");
  }
  function showHeroScene(idx) {
    sceneIdx = (idx + SCENE_ORDER.length) % SCENE_ORDER.length;
    const next = SCENE_ORDER[sceneIdx];
    heroScenes.forEach((el) => el.classList.toggle("is-active", el.dataset.scene === next));
    paintHero();
  }
  setInterval(() => {
    if (demoState === "recording") demoSecs += 1;
    paintHero();
  }, 1000);
  if (recBtn) recBtn.addEventListener("click", () => {
    const starting = demoState === "idle";
    demoState = starting ? "recording" : "idle";
    demoSecs = 0;
    paintHero();
    playCue(starting ? "start" : "stop");
  });
  if (pauseBtn) pauseBtn.addEventListener("click", () => {
    let cue = "";
    if (demoState === "recording") {
      demoState = "paused";
      cue = "pause";
    } else if (demoState === "paused") {
      demoState = "recording";
      cue = "resume";
    }
    paintHero();
    if (cue) playCue(cue);
  });
  if (sceneBtn) sceneBtn.addEventListener("click", () => showHeroScene(sceneIdx + 1));
  showHeroScene(0);

  // ---------- 快速入门：三步引导 ----------
  const guideSteps = $$(".guide-step");
  const guideItems = $$(".guide-item");
  const guidePanes = $$(".guide-pane");
  const guideCount = $("#guide-count");
  const guidePrev = $("#guide-prev");
  const guideNext = $("#guide-next");
  let guideIdx = 0;
  function paintGuide() {
    if (!guideSteps.length) return;
    guideSteps.forEach((btn, i) => {
      const on = i === guideIdx;
      btn.classList.toggle("is-active", on);
      btn.setAttribute("aria-selected", String(on));
      const item = btn.closest(".guide-item");
      if (item) item.classList.toggle("is-active", on);
    });
    guidePanes.forEach((pane, i) => pane.classList.toggle("is-active", i === guideIdx));
    if (guideCount) guideCount.textContent = L(`第 ${guideIdx + 1} 页 / 共 ${guideSteps.length} 页`, `Step ${guideIdx + 1} of ${guideSteps.length}`);
    if (guidePrev) guidePrev.disabled = guideIdx === 0;
    if (guideNext) guideNext.disabled = guideIdx === guideSteps.length - 1;
    const gw = $(".g-rec-window");
    if (gw) {
      gw.classList.remove("is-recording");
      if (guideIdx === 1) { void gw.offsetWidth; gw.classList.add("is-recording"); }
    }
  }
  function goGuide(i) {
    guideIdx = Math.max(0, Math.min(guideSteps.length - 1, i));
    paintGuide();
  }
  guideSteps.forEach((btn, i) => btn.addEventListener("click", () => goGuide(i)));
  if (guidePrev) guidePrev.addEventListener("click", () => goGuide(guideIdx - 1));
  if (guideNext) guideNext.addEventListener("click", () => goGuide(guideIdx + 1));
  paintGuide();

  // ---------- 更新日志：默认只展开最近 5 个版本 ----------
  const logMoreBtn = $("#log-more");
  const logExtraItems = $$(".log-item[data-extra]");
  let logExpanded = false;
  function paintLogMore() {
    if (!logMoreBtn) return;
    logExtraItems.forEach((el) => { el.hidden = !logExpanded; });
    logMoreBtn.textContent = logExpanded ? L("收起", "Show less") : L("查看更多", "Show more");
    logMoreBtn.setAttribute("aria-expanded", String(logExpanded));
  }
  if (logMoreBtn) logMoreBtn.addEventListener("click", () => {
    logExpanded = !logExpanded;
    paintLogMore();
  });
  paintLogMore();

  // 提示音风格下拉：首屏与「录制提示」演示各一个，选中即试听 start，两处同步。
  function fillStyleSelects() {
    $$("select.style-select").forEach((sel) => {
      const prev = sel.value;
      sel.innerHTML = "";
      STYLE_OPTS.forEach(([k, zh, en]) => {
        const o = document.createElement("option");
        o.value = k;
        o.textContent = lang === "en" ? en : zh;
        sel.appendChild(o);
      });
      sel.value = prev && CUES[prev] ? prev : soundStyle;
      soundStyle = sel.value;
    });
  }
  function bindStyleSelect(sel) {
    if (!sel || sel.dataset.bound === "1") return;
    sel.dataset.bound = "1";
    sel.addEventListener("change", () => {
      soundStyle = sel.value;
      $$("select.style-select").forEach((s) => { if (s !== sel) s.value = soundStyle; });
      playCue("start", soundStyle);
    });
  }
  $$("select.style-select").forEach(bindStyleSelect);

  // ---------- 特性：五项统一结构，右侧全是可操作演示 ----------
  const FEATURES = {
    frame: {
      index: "01 / 05",
      title: "四边红框，开录一眼就知道",
      desc: "录制时屏幕四边亮起红框，右上角显示计时，暂停变成琥珀色，结束时向中间收拢。红框和时间码默认只给你看，不写进成片。",
      link: "https://github.com/sysyqy/recframe#readme",
      actions: [],
    },
    quality: {
      index: "02 / 05",
      title: "默认组合已经够用，想改也能细调",
      desc: "默认 1080p、H.264、智能画质。也能换 HEVC、4K、8K、更高帧率或固定码率；上限跟显示器刷新率和编码器能力走。",
      link: "https://github.com/sysyqy/recframe/blob/main/README.zh-CN.md",
      actions: [{ label: "恢复默认组合", act: "qualityReset" }],
    },
    memory: {
      index: "03 / 05",
      title: "停录就回收，空闲也不留着",
      desc: "固定纹理池，录制时内存不随时间长上去；停录就释放编码器并回收内存，设置窗口关掉也不留着。",
      link: "https://github.com/sysyqy/recframe#readme",
      actions: [{ label: "试一次内存演示", act: "memoryRun" }],
    },
    ui: {
      index: "04 / 05",
      title: "误触停止这件事，可以按住再确认",
      desc: "启停和暂停能改成任意单键或组合键，保存前检查冲突。怕打游戏误触，就把停止键改成按住 0.5 到 2.0 秒。",
      link: "https://github.com/sysyqy/recframe/blob/main/README.zh-CN.md",
      actions: [{ label: "换一组快捷键", act: "hotkeyCycle" }],
    },
    quiet: {
      index: "05 / 05",
      title: "更新能关，录像只写本机",
      desc: "普通更新可关掉自动安装，紧急更新会提示立即更新或稍后，录制中不弹更新窗。没有账号和统计 SDK，联网只会访问 GitHub 更新清单。",
      link: "https://github.com/sysyqy/recframe/blob/main/PRIVACY.md",
      actions: [{ label: "试一次检查更新", act: "updateCheck" }],
    },
  };

  const MOCK_HTML = {
    frame: `
      <div class="f-stage">
        <div class="f-screen" id="f-screen">
          <i class="f-edge t"></i><i class="f-edge r"></i><i class="f-edge b"></i><i class="f-edge l"></i>
          <div class="f-scene">
            <div class="f-scene-bar"><i></i><i></i><i></i></div>
            <div class="f-scene-body">
              <div class="f-scene-side"><i></i><i></i><i></i><i></i></div>
              <div class="f-scene-main"><i class="w70"></i><i class="w90"></i><i class="w50"></i><i class="w80"></i><i class="w35"></i></div>
            </div>
          </div>
          <div class="f-tally" id="f-tally"><b></b><span id="f-tally-label">STBY</span><em id="f-tally-time">--:--</em></div>
        </div>
        <p class="f-note" id="f-note">点「开始」看红框展开；红框和时间码只显示，不写进成片。</p>
      </div>
      <div class="f-controls">
        <button type="button" class="mock-btn is-red" data-f="start">开始</button>
        <button type="button" class="mock-btn" data-f="pause">暂停</button>
        <button type="button" class="mock-btn" data-f="stop">结束</button>
        <span class="f-opts">
          <button type="button" class="opt-chip is-on" data-opt="border">红框</button>
          <button type="button" class="opt-chip is-on" data-opt="bar">时间码</button>
          <button type="button" class="opt-chip" data-opt="burn">录入成片</button>
        </span>
      </div>
      <div class="f-sound-row">
        <label for="feature-style-select">提示音风格</label>
        <select class="style-select" id="feature-style-select" aria-label="提示音风格"></select>
      </div>`,

    quality: `
      <div class="q-panel">
        <div class="q-row"><span>帧率</span><div class="seg" data-seg="fps">
          <button type="button" data-v="30">30</button><button type="button" class="on" data-v="60">60</button><button type="button" data-v="120">120</button><button type="button" data-v="240">240</button><button type="button" data-v="跟随屏幕">跟随屏幕</button>
        </div></div>
        <div class="q-row"><span>分辨率</span><div class="seg" data-seg="res">
          <button type="button" data-v="原生">原生</button><button type="button" class="on" data-v="1080p">1080p</button><button type="button" data-v="1440p">1440p</button><button type="button" data-v="4K">4K</button><button type="button" data-v="8K">8K</button>
        </div></div>
        <div class="q-row"><span>编码</span><div class="seg" data-seg="codec">
          <button type="button" class="on" data-v="H.264">H.264</button><button type="button" data-v="HEVC">HEVC</button>
        </div></div>
        <div class="q-row"><span>码率</span><div class="seg" data-seg="rate">
          <button type="button" class="on" data-v="智能画质">智能画质</button><button type="button" data-v="固定码率">固定码率</button>
        </div></div>
      </div>
      <div class="q-summary">
        <span>当前组合</span>
        <strong id="q-summary-text">1080p · 60 FPS · H.264 · 智能画质</strong>
        <p id="q-summary-note">智能画质按画面内容分配码率，文字和细线优先保住，不写死每分钟体积。</p>
        <p class="meas-note" id="meas-note">实测环境：Windows 11 x64，1920×1080@60，H.264 智能画质。空闲启动工作集约 10.6 MB（私有约 4.3 MB），打开设置时约 17.8 MB（私有约 4.9 MB）；1080p60 录制峰值工作集约 78.8 MB（私有约 64.5 MB）；停录后工作集回收至 0.4 MB。4K / 8K 未实测。</p>
      </div>`,

    memory: `
      <div class="m-card">
        <div class="m-head"><span>内存状态</span><em id="m-phase">空闲</em></div>
        <div class="m-state"><strong id="m-title">停在托盘，不占着内存</strong><span id="m-sub">点开始，模拟一次录制</span></div>
        <div class="m-meter"><i id="m-bar"></i></div>
        <p class="meas-note" id="mem-measured">实测：空闲启动 10.6 MB（私有 4.3 MB）· 打开设置 17.8 MB（私有 4.9 MB）· 1080p60 录制峰值 78.8 MB · 停录回收后 0.4 MB</p>
        <div class="m-controls">
          <button type="button" class="mock-btn is-red" id="m-start">开始</button>
          <button type="button" class="mock-btn" id="m-pause" disabled>暂停</button>
          <button type="button" class="mock-btn" id="m-stop" disabled>结束</button>
        </div>
      </div>
      <p class="f-note" id="m-note">点开始进入录制，点暂停保持当前占用，点结束释放编码器并回收内存。</p>`,

    ui: `
      <div class="k-card">
        <div class="k-line"><span>开始 / 结束</span><div class="k-keys" id="k-start"><kbd>F9</kbd></div></div>
        <div class="k-line"><span>暂停 / 继续</span><div class="k-keys"><kbd>Shift</kbd><i>+</i><kbd>F9</kbd></div></div>
        <div class="k-row"><span>停止键</span><div class="seg" data-seg="hold">
          <button type="button" class="on" data-v="0">按一下</button><button type="button" data-v="500">0.5 秒</button><button type="button" data-v="800">0.8 秒</button><button type="button" data-v="1000">1.0 秒</button><button type="button" data-v="1200">1.2 秒</button><button type="button" data-v="1500">1.5 秒</button><button type="button" data-v="2000">2.0 秒</button>
        </div></div>
        <div class="k-test">
          <button type="button" class="hold-btn" id="hold-btn"><i id="hold-fill"></i><span id="hold-label">按住试一下</span></button>
          <p id="hold-note">选「按一下」时点一下就会停止；选了长按，要按住到进度走满才算。</p>
        </div>
      </div>`,

    quiet: `
      <div class="p-card">
        <div class="p-row">
          <div><strong>普通更新</strong><span id="p-auto-text">自动安装，也可以关掉</span></div>
          <button type="button" class="switch is-on" id="p-switch" aria-pressed="true" aria-label="切换普通更新自动安装"><i></i></button>
        </div>
        <div class="p-row">
          <div><strong>紧急更新</strong><span>立即更新或稍后，录制中不弹窗</span></div>
          <span class="p-pill">强制提示</span>
        </div>
        <div class="p-check" id="p-check"><span class="p-dot"></span><span id="p-check-text">点左边或下面按钮，试一次检查更新</span></div>
        <div class="p-list">
          <span><b>0</b> 个账号与统计 SDK</span>
          <span><b>1</b> 个联网地址：GitHub 更新清单</span>
          <span><b>SHA-256</b> 下载后校验再替换</span>
        </div>
      </div>`,
  };

  const FEATURES_EN = {
    frame: {
      index: "01 / 05",
      title: "A red frame tells you it is recording",
      desc: "When recording starts, the screen edges turn red and a timer sits top-right. Pause turns amber; ending collapses the frame inward. The frame and timer stay out of the final video by default.",
      link: "https://github.com/sysyqy/recframe#readme",
      actions: [],
    },
    quality: {
      index: "02 / 05",
      title: "Sensible defaults, still yours to tune",
      desc: "1080p, H.264 and smart quality by default. Switch to HEVC, 4K, 8K, higher frame rates or a fixed bitrate; the limit follows your display and encoder.",
      link: "https://github.com/sysyqy/recframe/blob/main/README.zh-CN.md",
      actions: [{ label: "Reset defaults", act: "qualityReset" }],
    },
    memory: {
      index: "03 / 05",
      title: "Memory goes back when recording ends",
      desc: "A fixed texture pool keeps memory flat while recording. Stopping releases the encoder and working set; closing Settings releases UI resources too.",
      link: "https://github.com/sysyqy/recframe#readme",
      actions: [{ label: "Try the memory demo", act: "memoryRun" }],
    },
    ui: {
      index: "04 / 05",
      title: "Hold to stop, so a stray press does not",
      desc: "Start, pause and stop accept any key combination. Hold the stop key for 0.5 to 2.0 seconds; repeat presses are debounced so holding or mashing the key fires once.",
      link: "https://github.com/sysyqy/recframe/blob/main/README.zh-CN.md",
      actions: [{ label: "Try another hotkey", act: "hotkeyCycle" }],
    },
    quiet: {
      index: "05 / 05",
      title: "Updates optional, recordings stay local",
      desc: "Automatic install can be turned off. Urgent updates ask first and never interrupt a recording. No account, no analytics; the only outbound request is the GitHub release feed.",
      link: "https://github.com/sysyqy/recframe/blob/main/PRIVACY.md",
      actions: [{ label: "Check for updates", act: "updateCheck" }],
    },
  };

  // 英文模式下，演示控件里写死的中文短语按文本节点替换成英文。
  const MOCK_EN = {
    "点「开始」看红框展开；红框和时间码只显示，不写进成片。": "Press Start to unfold the red frame. Frame and timer are display-only unless burned in.",
    "开始": "Start", "暂停": "Pause", "继续": "Resume", "结束": "Stop", "红框": "Frame", "时间码": "Timer", "录入成片": "Burn in",
    "红框和时间码都关了，只剩计时在后台走。": "Frame and timer are both off; the timer still runs in the background.",
    "红框和时间码会写进视频；采集就绪的一刻重播展开动画，开头录得到。": "Frame and timer are burned into the video; the unfold animation replays once capture is ready.",
    "帧率": "Frame rate", "分辨率": "Resolution", "编码": "Codec", "码率": "Bitrate", "原生": "Native", "跟随屏幕": "Display rate",
    "保持当前占用": "Holding current usage", "已暂停": "Paused", "停在托盘，不占着内存": "Parked in the tray",
    "智能画质": "Smart", "固定码率": "Fixed", "当前组合": "Current setup",
    "智能画质按画面内容分配码率，文字和细线优先保住，不写死每分钟体积。": "Smart quality spends bits where the picture needs them and protects text edges.",
    "固定码率可手动填，数值越高文件越大。": "Fixed bitrate is yours to enter; higher values make larger files.",
    "内存状态": "Memory state", "空闲": "Idle", "录制中": "Recording", "已释放": "Released",
    "开始 / 结束": "Start / Stop", "暂停 / 继续": "Pause / Resume", "停止键": "Stop key",
    "按一下": "Tap", "按住试一下": "Hold to test",
    "选「按一下」时点一下就会停止；选了长按，要按住到进度走满才算。": "Tap mode stops on one press. Hold mode stops only after the bar fills.",
    "普通更新": "Regular updates", "自动安装，也可以关掉": "Auto-install, can be turned off", "只提示，不自动装": "Notify only, no auto-install",
    "紧急更新": "Urgent updates", "立即更新或稍后，录制中不弹窗": "Update now or later; never pops up while recording",
    "强制提示": "Always prompt", "点左边或下面按钮，试一次检查更新": "Press here to run a demo update check",
    "正在检查更新…（演示，不联网）": "Checking… (demo, offline)",
    "已是最新版本": "Up to date",
    "个账号与统计 SDK": " accounts or analytics SDKs", "个联网地址：GitHub 更新清单": " outbound URL: GitHub release feed", "下载后校验再替换": "SHA-256 verified before replacing",
    "已停止录制": "Recording stopped", "松早了，再按住": "Released early, hold again", "继续按住…": "Keep holding…",
    "进度走满，触发停止并播放结束提示音。再按一次可以重试。": "Threshold reached, stop fires and plays the stop cue. Press again to retry.",
    "实测：空闲启动 10.6 MB（私有 4.3 MB）· 打开设置 17.8 MB（私有 4.9 MB）· 1080p60 录制峰值 78.8 MB · 停录回收后 0.4 MB": "Measured: startup 10.6 MB (private 4.3 MB) · Settings open 17.8 MB (private 4.9 MB) · 1080p60 peak 78.8 MB · trimmed to 0.4 MB after stop",
    "实测环境：Windows 11 x64，1920×1080@60，H.264 智能画质。空闲启动工作集约 10.6 MB（私有约 4.3 MB），打开设置时约 17.8 MB（私有约 4.9 MB）；1080p60 录制峰值工作集约 78.8 MB（私有约 64.5 MB）；停录后工作集回收至 0.4 MB。4K / 8K 未实测。": "Measured on Windows 11 x64, 1920×1080@60, H.264 smart quality: startup working set ~10.6 MB (private ~4.3 MB); Settings open ~17.8 MB (private ~4.9 MB); 1080p60 recording peak working set ~78.8 MB (private ~64.5 MB); after stop, working set trims to 0.4 MB. 4K / 8K not measured.",
    "点开始进入录制，点暂停保持当前占用，点结束释放编码器并回收内存。": "Press Start to record, Pause to hold usage, Stop to release the encoder and memory.",
  };
  function localizeMock(stage) {
    if (lang !== "en" || !stage) return;
    const walker = document.createTreeWalker(stage, NodeFilter.SHOW_TEXT);
    const nodes = [];
    while (walker.nextNode()) nodes.push(walker.currentNode);
    nodes.forEach((node) => {
      const raw = node.nodeValue;
      const key = raw.trim();
      const val = MOCK_EN[key] || TEXT_EN[key];
      if (val) {
        const lead = raw.match(/^\s*/)[0];
        const tail = raw.match(/\s*$/)[0];
        node.nodeValue = lead + val + tail;
      }
    });
  }
  const I18N = {
    zh: {
      heroTitle: 'RECFrame<span class="h1-accent-dot" aria-hidden="true"></span><br><span class="h1-soft">轻·快·好·省</span><br><span class="h1-soft">录屏软件</span>',
      heroLead: "开录有红框，结束就是 MP4。<br>没有场景和轨道，打开就能录。",
      downloadFree: "免费下载", viewSource: "看源码", demoStop: "结束演示", demoPause: "暂停", demoResume: "继续", demoScene: "换个画面",
      styleLabel: "提示音风格",
      demoHint: "这里可以直接点：开始、暂停、继续、结束都会响提示音，红框和计时跟着变。",
      featTitle: "点一下，直接看它怎么工作", featLead: "五种常用能力，点开哪一项就能直接试。",
      tabFrame: "录制提示", tabQuality: "画质编码", tabMemory: "内存占用", tabKeys: "热键与防误触", tabPrivacy: "更新与隐私",
      featLink: "看实现说明 →", cmpTitle: "放在一起看",
      cmpNote: "数据核对日期 2026-12-19。“—”表示未查到可靠公开资料，不代表对方一定做不到。",
      dlBtn: "下载", dlExe: "只要 exe", sizeNote: '单文件 exe：约 492 KB（503,296 字节，v0.5.9 本机构建实测）',
      thanksTitle: "谢谢提意见的人", footerTag: "轻·快·好·省 录屏软件。",
      navFeat: "特性", navQuick: "快速入门", navCmp: "对比", navDl: "下载", navLog: "更新", navFaq: "问答", navAbout: "关于",
      kickQuick: "快速入门", quickTitle: "三步开始录制", quickLead: "下载即用，不需要安装，也不用注册账号。",
      quick1T: "下载并运行", quick1D: '下载压缩包并解压，双击 <code>RECFrame.exe</code>。程序会常驻系统托盘。',
      quick2T: "按热键录制", quick2D: '按 <kbd>PrtSc</kbd> 开始录制，屏幕上会出现红框和计时；再按一次结束，按 <kbd>Shift</kbd> + <kbd>PrtSc</kbd> 暂停或继续。',
      quick3T: "保存并发送", quick3D: '录制结束后生成 MP4，并把视频文件复制到剪贴板；在聊天窗口按 <kbd>Ctrl</kbd> + <kbd>V</kbd> 即可发送。',
      guidePrev: "上一步", guideNext: "下一步",
      guideS1Run: "双击运行，不用安装", guideS1ToastT: "已启动", guideS1ToastD: '按 <kbd>PrtSc</kbd> 开始或结束录制', guideS1Tray: "系统托盘",
      sceneCode: "代码录屏", gCodeComment: "// 红框和计时只提示，不进成片",
      guideS3Saved: "MP4 已保存", guideS3File: "录制结束自动生成", guideS3Copy: "视频文件已复制", guideS3Paste: '聊天窗口 <kbd>Ctrl</kbd> + <kbd>V</kbd> 发送',
      kickFeat: "功能演示", kickCmp: "对比", kickDl: "下载", kickLog: "更新", hLog: "最近更新", kickRoad: "路线图", hRoad: "接下来做什么",
      kickFaq: "问答", hFaq: "你可能想问", kickAbout: "关于", hAbout: "谁做的，怎么联系",
      repo: "GitHub 仓库", dlCount: "已下载", siteUv: "本站访问", times: "次",
    },
    en: {
      heroTitle: 'RECFrame<span class="h1-accent-dot" aria-hidden="true"></span><br><span class="h1-soft">Light · Fast</span><br><span class="h1-soft">Good · Lean</span><br><span class="h1-soft">Screen recorder</span>',
      heroLead: "Red frame when it starts, MP4 when it stops.<br>No scenes, no tracks. Open and record.",
      downloadFree: "Download free", viewSource: "Source code", demoStop: "Stop demo", demoPause: "Pause", demoResume: "Resume", demoScene: "Switch scene",
      styleLabel: "Cue style",
      demoHint: "This block is live: start, pause, resume and stop play a cue, and the frame and timer react.",
      featTitle: "Tap a tab and try it", featLead: "Five everyday capabilities. Pick one and try it right there.",
      tabFrame: "Frame & cue", tabQuality: "Quality", tabMemory: "Memory", tabKeys: "Hotkeys", tabPrivacy: "Updates",
      featLink: "How it works →", cmpTitle: "Side by side",
      cmpNote: "Data checked 2026-12-19. A dash means no reliable public data was found, not that it is impossible.",
      dlBtn: "Download", dlExe: "EXE only", sizeNote: 'Single exe: ~492 KB (503,296 bytes, measured on the local v0.5.9 build)',
      thanksTitle: "Thanks to everyone who spoke up", footerTag: "Light, fast, refined screen recorder.",
      navFeat: "Features", navQuick: "Quick start", navCmp: "Compare", navDl: "Download", navLog: "Changelog", navFaq: "FAQ", navAbout: "About",
      kickQuick: "Quick start", quickTitle: "Start recording in three steps", quickLead: "Download and run. No installer, no account.",
      quick1T: "Download and run", quick1D: 'Download the ZIP and extract it, then double-click <code>RECFrame.exe</code>. It stays in the system tray.',
      quick2T: "Press the hotkey", quick2D: 'Press <kbd>PrtSc</kbd> to start recording; a red frame and timer appear. Press again to stop, or <kbd>Shift</kbd> + <kbd>PrtSc</kbd> to pause and resume.',
      quick3T: "Save and send", quick3D: 'A MP4 is saved when recording ends and the video file is copied to the clipboard. Press <kbd>Ctrl</kbd> + <kbd>V</kbd> in a chat window to send it.',
      guidePrev: "Previous", guideNext: "Next",
      guideS1Run: "Run the exe, no installer", guideS1ToastT: "Started", guideS1ToastD: 'Press <kbd>PrtSc</kbd> to start or stop', guideS1Tray: "System tray",
      sceneCode: "Code capture", gCodeComment: "// Frame and timer are display-only",
      guideS3Saved: "MP4 saved", guideS3File: "Created when recording stops", guideS3Copy: "Video file copied", guideS3Paste: '<kbd>Ctrl</kbd> + <kbd>V</kbd> in chat to send',
      kickFeat: "Live demo", kickCmp: "Compare", kickDl: "Download", kickLog: "Changelog", hLog: "Recent changes", kickRoad: "Roadmap", hRoad: "What comes next",
      kickFaq: "FAQ", hFaq: "Questions you may have", kickAbout: "About", hAbout: "Who made this",
      repo: "GitHub repository", dlCount: "Downloads", siteUv: "Visits", times: "",
    },
  };

  let activeTab = "frame";
  let cleanups = [];
  let mockHooks = {};
  const tabs = $$(".ftab");
  const featureCard = $("#feature-card");
  const featureMock = $("#feature-mock");
  const featureTitle = $("#feature-title");
  const featureDesc = $("#feature-desc");
  const featureIndex = $("#feature-index");
  const featureActions = $("#feature-actions");
  const featureLink = $(".feature-link");

  function cleanupFeature() {
    cleanups.forEach((fn) => { try { fn(); } catch (e) {} });
    cleanups = [];
    mockHooks = {};
  }

  function renderFeature(tab) {
    cleanupFeature();
    activeTab = tab;
    const f = (lang === "en" ? FEATURES_EN : FEATURES)[tab] || FEATURES[tab];
    if (!f) return;
    if (featureCard) featureCard.dataset.mode = tab;
    if (featureIndex) featureIndex.textContent = f.index;
    if (featureTitle) featureTitle.textContent = f.title;
    if (featureDesc) featureDesc.textContent = f.desc;
    if (featureLink) featureLink.href = f.link;
    if (featureActions) {
      featureActions.innerHTML = "";
      featureActions.style.display = f.actions.length ? "" : "none";
      f.actions.forEach((a) => {
        const b = document.createElement("button");
        b.type = "button";
        b.className = "action-chip";
        b.textContent = a.label;
        b.addEventListener("click", () => {
          if (mockHooks[a.act]) mockHooks[a.act]();
        });
        featureActions.appendChild(b);
      });
    }
    if (featureMock) {
      featureMock.innerHTML = MOCK_HTML[tab] || "";
      initFeatureMock(tab);
      localizeMock(featureMock);
    }
  }

  function initFeatureMock(tab) {
    const stage = featureMock;
    if (!stage) return;

    if (tab === "frame") {
      const fStyle = $("#feature-style-select", stage);
      if (fStyle) {
        fillStyleSelects();
        bindStyleSelect(fStyle);
      }
      const screen = $("#f-screen", stage);
      const label = $("#f-tally-label", stage);
      const time = $("#f-tally-time", stage);
      const note = $("#f-note", stage);
      const pauseBtnMock = $('[data-f="pause"]', stage);
      let state = "idle";
      let secs = 0;
      const paint = () => {
        screen.classList.toggle("is-live", state === "recording");
        screen.classList.toggle("is-paused", state === "paused");
        label.textContent = state === "idle" ? "STBY" : state === "paused" ? "PAUSED" : "REC";
        time.textContent = state === "idle" ? "--:--" : `${pad(Math.floor(secs / 60))}:${pad(secs % 60)}`;
        if (pauseBtnMock) {
          pauseBtnMock.textContent = state === "paused" ? L("继续", "Resume") : L("暂停", "Pause");
          pauseBtnMock.disabled = state === "idle";
        }
      };
      const timer = setInterval(() => { if (state === "recording") secs += 1; paint(); }, 1000);
      cleanups.push(() => clearInterval(timer));
      $$("[data-f]", stage).forEach((b) => b.addEventListener("click", () => {
        const act = b.dataset.f;
        if (act === "start" && state === "idle") { state = "recording"; secs = 0; playCue("start"); }
        else if (act === "pause") {
          if (state === "recording") { state = "paused"; playCue("pause"); }
          else if (state === "paused") { state = "recording"; playCue("resume"); }
        } else if (act === "stop" && state !== "idle") { state = "idle"; secs = 0; playCue("stop"); }
        paint();
      }));
      const updateOpts = () => {
        const burn = $('[data-opt="burn"]', stage).classList.contains("is-on");
        const hasBorder = $('[data-opt="border"]', stage).classList.contains("is-on");
        const hasBar = $('[data-opt="bar"]', stage).classList.contains("is-on");
        screen.classList.toggle("no-border", !hasBorder);
        screen.classList.toggle("no-bar", !hasBar);
        screen.classList.toggle("is-burn", burn);
        if (!hasBorder && !hasBar) note.textContent = L("红框和时间码都关了，只剩计时在后台走。", "Frame and timer are both off; the timer still runs in the background.");
        else if (burn) note.textContent = L("红框和时间码会写进视频；采集首帧到达后重播展开动画，开头录得到。", "Frame and timer are burned into the video; the unfold animation replays once the first captured frames arrive.");
        else note.textContent = L("点「开始」看红框展开；红框和时间码只显示，不写进成片。", "Press Start to unfold the red frame. Frame and timer are display-only unless burned in.");
      };
      $$(".opt-chip", stage).forEach((chip) => chip.addEventListener("click", () => {
        chip.classList.toggle("is-on");
        updateOpts();
      }));
      paint();
      updateOpts();
    }

    if (tab === "quality") {
      const state = { fps: "60", res: "1080p", codec: "H.264", rate: "智能画质" };
      const summary = $("#q-summary-text", stage);
      const note = $("#q-summary-note", stage);
      const paint = () => {
        summary.textContent = `${state.res} · ${state.fps === "跟随屏幕" ? L("跟随屏幕", "Display rate") : state.fps + " FPS"} · ${state.codec} · ${state.rate === "智能画质" ? L("智能画质", "Smart") : L("固定码率", "Fixed")}`;
        if (lang === "en") {
          note.textContent = state.rate === "智能画质"
            ? "Smart quality spends bits where the picture needs them and protects text edges."
            : "Fixed bitrate is yours to enter; higher values make larger files.";
        } else {
          note.textContent = state.rate === "智能画质"
            ? "智能画质按画面内容分配码率，文字和细线优先保住，不写死每分钟体积。"
            : "固定码率可手动填，数值越高文件越大。";
        }
      };
      $$(".seg", stage).forEach((seg) => {
        const key = seg.dataset.seg;
        seg.addEventListener("click", (e) => {
          const btn = e.target.closest("button");
          if (!btn) return;
          $$("button", seg).forEach((b) => b.classList.toggle("on", b === btn));
          state[key] = btn.dataset.v;
          paint();
        });
      });
      mockHooks.qualityReset = () => {
        const defaults = { fps: "60", res: "1080p", codec: "H.264", rate: "智能画质" };
        Object.keys(defaults).forEach((key) => {
          state[key] = defaults[key];
          const seg = $(`.seg[data-seg="${key}"]`, stage);
          if (!seg) return;
          $$("button", seg).forEach((b) => b.classList.toggle("on", b.dataset.v === defaults[key]));
        });
        paint();
      };
      paint();
    }

    if (tab === "memory") {
      const valEl = $("#m-title", stage);
      const subEl = $("#m-sub", stage);
      const barEl = $("#m-bar", stage);
      const phaseEl = $("#m-phase", stage);
      const startBtn = $("#m-start", stage);
      const pauseBtnMem = $("#m-pause", stage);
      const stopBtn = $("#m-stop", stage);
      let state = "idle";
      let width = 12;
      let target = 12;
      let raf = 0;
      let last = 0;
      const COPY = {
        idle: ["空闲", "停在托盘，不占着内存", "点开始，模拟一次录制", "Idle", "Parked in the tray", "Press Start to simulate a recording"],
        recording: ["录制中", "固定纹理池在跑", "占用不随录制时长越堆越高", "Recording", "Fixed texture pool at work", "Usage does not grow with duration"],
        paused: ["已暂停", "暂停中，保持当前占用", "继续或结束都行", "Paused", "Holding current usage", "Resume or stop"],
        stopped: ["已释放", "已结束，内存还回去了", "编码器关闭，工作集回收", "Released", "Stopped, memory handed back", "Encoder closed, working set released"],
      };
      const paint = () => {
        const c = COPY[state];
        phaseEl.textContent = L(c[0], c[3]);
        valEl.textContent = L(c[1], c[4]);
        subEl.textContent = L(c[2], c[5]);
        barEl.style.width = width.toFixed(1) + "%";
        startBtn.disabled = state === "recording" || state === "paused";
        pauseBtnMem.disabled = !(state === "recording" || state === "paused");
        pauseBtnMem.textContent = state === "paused" ? L("继续", "Resume") : L("暂停", "Pause");
        stopBtn.disabled = !(state === "recording" || state === "paused");
      };
      const step = (now) => {
        if (state !== "recording" && state !== "stopped") { raf = 0; return; }
        const dt = Math.min(0.05, (now - (last || now)) / 1000);
        last = now;
        if (state === "recording") target = Math.min(74, target + dt * 9.5);
        else target = 14;
        width += (target - width) * Math.min(1, dt * 4.2);
        if (state === "stopped" && Math.abs(width - 14) < 0.2) { width = 14; paint(); raf = 0; return; }
        paint();
        raf = requestAnimationFrame(step);
      };
      const ensureAnim = () => { if (!raf) { last = 0; raf = requestAnimationFrame(step); } };
      startBtn.addEventListener("click", () => {
        if (state === "recording" || state === "paused") return;
        state = "recording"; target = 62; playCue("start"); paint(); ensureAnim();
      });
      pauseBtnMem.addEventListener("click", () => {
        if (state === "recording") { state = "paused"; playCue("pause"); paint(); }
        else if (state === "paused") { state = "recording"; playCue("resume"); paint(); ensureAnim(); }
      });
      stopBtn.addEventListener("click", () => {
        if (state !== "recording" && state !== "paused") return;
        state = "stopped"; target = 14; playCue("stop"); paint(); ensureAnim();
      });
      mockHooks.memoryRun = () => startBtn.click();
      cleanups.push(() => cancelAnimationFrame(raf));
      paint();
    }

    if (tab === "ui") {
      const combos = [["F9"], ["PrtSc"], ["Ctrl", "F9"], ["Alt", "R"]];
      const pauseCombos = [["Shift", "F9"], ["Shift", "PrtSc"], ["Ctrl", "F9"], ["Alt", "P"]];
      let comboTab = 0;
      const startKeys = $("#k-start", stage);
      const paintCombo = () => {
        startKeys.innerHTML = combos[comboTab].map((k) => `<kbd>${k}</kbd>`).join('<i>+</i>');
        const pauseKeys = $(".k-keys", $(".k-line:nth-child(2)", stage));
        pauseKeys.innerHTML = pauseCombos[comboTab].map((k) => `<kbd>${k}</kbd>`).join('<i>+</i>');
      };
      mockHooks.hotkeyCycle = () => { comboTab = (comboTab + 1) % combos.length; paintCombo(); };
      paintCombo();

      let holdMs = 0;
      const holdBtn = $("#hold-btn", stage);
      const holdFill = $("#hold-fill", stage);
      const holdLabel = $("#hold-label", stage);
      const holdNote = $("#hold-note", stage);
      let pressing = false;
      let raf = 0;
      let startedAt = 0;
      let done = false;
      const resetHold = (text) => {
        cancelAnimationFrame(raf);
        pressing = false;
        holdFill.style.width = "0%";
        holdLabel.textContent = text || (holdMs === 0 ? L("点一下试停止", "Tap to test stop") : L(`按住 ${holdMs / 1000} 秒`, `Hold ${holdMs / 1000}s`));
      };
      $$('.seg[data-seg="hold"] button', stage).forEach((b) => b.addEventListener("click", () => {
        $$('.seg[data-seg="hold"] button', stage).forEach((x) => x.classList.toggle("on", x === b));
        holdMs = Number(b.dataset.v);
        done = false;
        resetHold();
        holdNote.textContent = holdMs === 0 ? L("现在是按一下停止：点一下按钮就会触发。", "Tap mode: one press stops recording.") : L(`现在要按住 ${holdMs / 1000} 秒才停止；提前松手不会中断录制。`, `Hold for ${holdMs / 1000}s to stop; releasing early does nothing.`);
      }));
      const succeed = () => {
        if (done) return;
        done = true;
        pressing = false;
        holdFill.style.width = "100%";
        holdLabel.textContent = L("已停止录制", "Recording stopped");
        holdNote.textContent = L("进度走满，触发停止并播放结束提示音。再按一次可以重试。", "Threshold reached, stop fires and plays the stop cue. Press again to retry.");
        playCue("stop");
        setTimeout(() => { if (holdBtn.isConnected) { done = false; resetHold(); } }, 1400);
      };
      const step = (now) => {
        if (!pressing) return;
        const pct = holdMs === 0 ? 100 : Math.min(100, ((now - startedAt) / holdMs) * 100);
        holdFill.style.width = pct + "%";
        if (pct >= 100) { succeed(); return; }
        raf = requestAnimationFrame(step);
      };
      holdBtn.addEventListener("pointerdown", (e) => {
        e.preventDefault();
        if (done) { done = false; resetHold(); return; }
        if (holdMs === 0) { succeed(); return; }
        pressing = true;
        startedAt = performance.now();
        holdLabel.textContent = L("继续按住…", "Keep holding…");
        holdBtn.setPointerCapture(e.pointerId);
        raf = requestAnimationFrame(step);
      });
      const release = () => {
        if (!pressing) return;
        pressing = false;
        cancelAnimationFrame(raf);
        holdFill.style.width = "0%";
        holdLabel.textContent = L("松早了，再按住", "Released early, hold again");
        holdNote.textContent = L(`还没到 ${holdMs / 1000} 秒就松手了，不会停止录制。再试一次。`, `Released before ${holdMs / 1000}s, nothing stopped. Try again.`);
        setTimeout(() => { if (!pressing && !done) resetHold(); }, 900);
      };
      holdBtn.addEventListener("pointerup", release);
      holdBtn.addEventListener("pointercancel", release);
      cleanups.push(() => cancelAnimationFrame(raf));
      resetHold();
    }

    if (tab === "quiet") {
      const sw = $("#p-switch", stage);
      const autoText = $("#p-auto-text", stage);
      const checkText = $("#p-check-text", stage);
      const checkBox = $("#p-check", stage);
      let checkedAuto = true;
      sw.addEventListener("click", () => {
        checkedAuto = !checkedAuto;
        sw.classList.toggle("is-on", checkedAuto);
        sw.setAttribute("aria-pressed", checkedAuto ? "true" : "false");
        autoText.textContent = checkedAuto ? L("自动安装，也可以关掉", "Auto-install, can be turned off") : L("只提示，不自动装", "Notify only, no auto-install");
      });
      let checkTimer = 0;
      mockHooks.updateCheck = () => {
        clearTimeout(checkTimer);
        checkBox.classList.add("is-busy");
        checkText.textContent = L("正在检查更新…（演示，不联网）", "Checking… (demo, offline)");
        checkTimer = setTimeout(() => {
          checkBox.classList.remove("is-busy");
          checkBox.classList.add("is-ok");
          checkText.textContent = L(`已是最新版本 v${APP_VERSION}（演示，不联网）`, `Up to date — v${APP_VERSION} (demo, offline)`);
        }, 750);
      };
      cleanups.push(() => clearTimeout(checkTimer));
      $("#p-check", stage).addEventListener("click", () => mockHooks.updateCheck());
    }
  }

  // 切页演示区高度固定：测量五个 mock 的自然高度，取最大值作为容器最小高度。
  const mockHeights = {};
  function equalizeMockHeights() {
    if (!featureMock) return;
    const prev = activeTab;
    Object.keys(MOCK_HTML).forEach((tab) => {
      renderFeature(tab);
      mockHeights[tab] = featureMock.scrollHeight;
    });
    const max = Math.max(...Object.values(mockHeights), 0);
    featureMock.style.minHeight = innerWidth <= 860 ? "" : max + "px";
    renderFeature(prev);
  }

  tabs.forEach((tab) => tab.addEventListener("click", () => {
    const next = tab.dataset.tab || "frame";
    tabs.forEach((t) => {
      const on = t === tab;
      t.classList.toggle("is-active", on);
      t.setAttribute("aria-selected", on ? "true" : "false");
    });
    renderFeature(next);
  }));

  // ---------- 对比区 ----------
  const RANK = { yes: 3, partial: 2, no: 1, dash: 0 };
  const TOOLS = [
    { key: "rec", hl: true },
    { key: "wing" },
    { key: "wcap" },
    { key: "obs" },
    { key: "qq" },
  ];
  const TOOLS_LABEL = {
    wing: "Windows 录制（Win+G）",
    wcap: "WCap",
    obs: "OBS Studio",
    qq: "QQ 录屏",
  };
  const CMP_ROWS = [
    {
      dim: "安装方式",
      cells: {
        rec:  { st: "yes", note: "Rust 原生单文件" },
        wing: { st: "yes", note: "系统自带（Xbox Game Bar）" },
        wcap: { st: "yes", note: "单文件 exe，免安装" },
        obs:  { st: "partial", note: "安装包；首次需建场景、选来源" },
        qq:   { st: "partial", note: "内置在 QQ 中，需登录后使用" },
      },
      src: {
        wing: "https://support.microsoft.com/zh-CN/accessibility/windows/use-a-screen-reader-to-record-your-screen-with-xbox-game-bar",
        wcap: "https://github.com/mmozeiko/wcap",
        obs: "https://obsproject.com/help",
        qq: "https://im.qq.com/",
      },
    },
    {
      dim: "开录提示",
      cells: {
        rec:  { st: "yes", note: "四边红框 + 右上计时，默认不进成片" },
        wing: { st: "partial", note: "录制控件条与计时器，无画面红框" },
        wcap: { st: "partial", note: "录制指示边框，可在设置中关闭" },
        obs:  { st: "dash", note: "—" },
        qq:   { st: "dash", note: "—" },
      },
      src: {
        wing: "https://support.microsoft.com/zh-CN/accessibility/windows/use-a-screen-reader-to-record-your-screen-with-xbox-game-bar",
        wcap: "https://github.com/mmozeiko/wcap",
      },
    },
    {
      dim: "启停方式",
      cells: {
        rec:  { st: "yes", note: "任意单键或组合键启停，保存前查冲突" },
        wing: { st: "partial", note: "Win+Alt+R 快捷键，或 Win+G 面板点录制" },
        wcap: { st: "yes", note: "Ctrl+PrintScreen 等组合键启停" },
        obs:  { st: "partial", note: "先建场景、选来源，再开始录制" },
        qq:   { st: "dash", note: "—" },
      },
      src: {
        wing: "https://support.microsoft.com/zh-CN/accessibility/windows/use-a-screen-reader-to-record-your-screen-with-xbox-game-bar",
        wcap: "https://github.com/mmozeiko/wcap",
        obs: "https://obsproject.com/uk/wiki/obs-studio-overview",
      },
    },
    {
      dim: "防误触停止",
      cells: {
        rec:  { st: "yes", note: "可选长按确认（0.5–2.0 秒）" },
        wing: { st: "dash", note: "—" },
        wcap: { st: "dash", note: "—" },
        obs:  { st: "dash", note: "—" },
        qq:   { st: "dash", note: "—" },
      },
      src: { rec: "https://github.com/sysyqy/recframe/blob/main/README.zh-CN.md" },
    },
    {
      dim: "录完释放内存",
      cells: {
        rec:  { st: "yes", note: "默认开启，停录回收工作集" },
        wing: { st: "dash", note: "—" },
        wcap: { st: "dash", note: "—" },
        obs:  { st: "dash", note: "—" },
        qq:   { st: "dash", note: "—" },
      },
      src: { rec: "https://github.com/sysyqy/recframe/blob/main/README.zh-CN.md" },
    },
    {
      dim: "画质细节",
      cells: {
        rec:  { st: "yes", note: "H.264 / HEVC，BT.709 色彩" },
        wing: { st: "partial", note: "提供画质与帧率预设，自定义空间有限" },
        wcap: { st: "partial", note: "H.264 / HEVC / AV1，可限分辨率与帧率" },
        obs:  { st: "partial", note: "需手动设码率、编码器与输出" },
        qq:   { st: "dash", note: "—" },
      },
      src: {
        wcap: "https://github.com/mmozeiko/wcap",
        obs: "https://obsproject.com/uk/wiki/obs-studio-overview",
        wing: "https://support.microsoft.com/zh-CN/accessibility/windows/use-a-screen-reader-to-record-your-screen-with-xbox-game-bar",
      },
    },
    {
      dim: "保存后",
      cells: {
        rec:  { st: "yes", note: "可通知、可复制视频，通知默认关闭" },
        wing: { st: "partial", note: "保存到 视频\\Captures 的 MP4" },
        wcap: { st: "dash", note: "—" },
        obs:  { st: "partial", note: "在设定的输出目录生成文件" },
        qq:   { st: "dash", note: "—" },
      },
      src: {
        wing: "https://support.microsoft.com/zh-CN/accessibility/windows/use-a-screen-reader-to-record-your-screen-with-xbox-game-bar",
        obs: "https://obsproject.com/uk/wiki/obs-studio-overview",
      },
    },
    {
      dim: "更新方式",
      cells: {
        rec:  { st: "yes", note: "启动检查，紧急更新强制提示，录制中不弹" },
        wing: { st: "yes", note: "随 Windows 与 Microsoft Store 更新" },
        wcap: { st: "partial", note: "在 GitHub 发布页获取新版，手动替换 exe" },
        obs:  { st: "partial", note: "软件内检查更新" },
        qq:   { st: "dash", note: "—" },
      },
      src: {
        wing: "https://support.microsoft.com/zh-CN/accessibility/windows/use-a-screen-reader-to-record-your-screen-with-xbox-game-bar",
        wcap: "https://github.com/mmozeiko/wcap",
        obs: "https://obsproject.com/help",
      },
    },
    {
      dim: "协议",
      cells: {
        rec:  { st: "yes", note: "Apache-2.0" },
        wing: { st: "no", note: "闭源（系统组件）" },
        wcap: { st: "yes", note: "公共领域（Unlicense 式声明）" },
        obs:  { st: "yes", note: "GPL-2.0" },
        qq:   { st: "dash", note: "—" },
      },
      src: {
        wcap: "https://github.com/mmozeiko/wcap",
        obs: "https://obsproject.com/help",
      },
    },
  ];
  const tr = (zh) => (lang === "en" && TEXT_EN[zh]) ? TEXT_EN[zh] : zh;

  function cmpCellHtml(cell, hl) {
    if (!cell) return "<td></td>";
    const note = tr(cell.note);
    if (cell.st === "dash") return `<td><span class="cmp-st st-dash">—</span></td>`;
    const marker = cell.st === "yes" ? "●" : cell.st === "partial" ? "◐" : "○";
    const cls = cell.st === "yes" ? "st-yes" : cell.st === "partial" ? "st-partial" : "st-no";
    const inner = hl ? `<span class="yes">${note}</span>` : `<span class="cmp-st ${cls}" aria-hidden="true">${marker}</span><span class="cmp-note">${note}</span>`;
    return `<td${hl ? ' class="hl"' : ""}>${inner}</td>`;
  }

  function renderCompare() {
    const table = $("#cmp-table");
    const cards = $("#cmp-cards");
    if (!table || !cards) return;

    let head = "<thead><tr><th>" + tr("项目") + "</th>";
    TOOLS.forEach((t) => {
      const label = t.hl ? "RECFrame" : tr(TOOLS_LABEL[t.key]);
      head += `<th${t.hl ? ' class="hl"' : ' class="tool-head"'}>${label}</th>`;
    });
    head += "</tr></thead>";

    let body = "<tbody>";
    CMP_ROWS.forEach((row) => {
      body += `<tr data-dim="${row.dim}"><td>${tr(row.dim)}</td>`;
      TOOLS.forEach((t) => { body += cmpCellHtml(row.cells[t.key], t.hl); });
      body += "</tr>";
    });
    body += "</tbody>";
    table.innerHTML = head + body;

    let cardHtml = "";
    CMP_ROWS.forEach((row) => {
      const rec = row.cells.rec;
      cardHtml += `<article class="cmp-card"><h3>${tr(row.dim)}</h3><div class="cmp-card-row cmp-rec">${cmpCellHtml(rec, true)}</div>`;
      TOOLS.forEach((t) => {
        if (t.hl) return;
        cardHtml += `<div class="cmp-card-row"><span class="cmp-card-tool">${tr(TOOLS_LABEL[t.key])}</span>${cmpCellHtml(row.cells[t.key], false)}</div>`;
      });
      cardHtml += "</article>";
    });
    cards.innerHTML = cardHtml;
  }

  // ---------- 版本与下载链接：集中用 APP_VERSION ----------
  function applyVersion() {
    $$(".js-download").forEach((a) => { a.href = ZIP_URL; });
    const exe = $("#download-exe");
    if (exe) exe.href = EXE_URL;
    const v = $("#release-version");
    if (v) v.textContent = "v" + APP_VERSION;
    $$(".release-chip .num").forEach((el) => { el.textContent = "v" + APP_VERSION; });
  }

  // ---------- 下载数：GitHub Releases 全部 .exe / .zip 的 download_count 之和 ----------
  function loadDownloadCount() {
    const el = $("#dl-count");
    const footer = $("#footer-dl-count");
    if (!el && !footer) return;
    const setCount = (v) => { if (el) el.textContent = v; if (footer) footer.textContent = v; };
    const sum = (rels) => (rels || []).flatMap((r) => r.assets || [])
      .filter((a) => /\.(exe|zip)$/i.test(a.name) && !/\.(sig|txt|json|md)$/i.test(a.name))
      .reduce((s, a) => s + (a.download_count || 0), 0);
    const once = () => fetch("https://api.github.com/repos/" + REPO + "/releases?per_page=100", {
      cache: "no-store", headers: { Accept: "application/vnd.github+json" },
    }).then((r) => (r.ok ? r.json() : Promise.reject(new Error(String(r.status)))));
    const ok = (rels) => setCount(Array.isArray(rels) ? sum(rels).toLocaleString() : "—");
    let busy = false;
    const refresh = () => {
      if (busy) return;
      busy = true;
      once().then(ok).catch(() => once().then(ok).catch(() => {})).finally(() => { busy = false; });
    };
    refresh();
    setInterval(() => { if (!document.hidden) refresh(); }, 60000);
    document.addEventListener("visibilitychange", () => { if (!document.hidden) { refresh(); loadSiteUv(); } });
  }

  // ---------- 访问数：Busuanzi；3 秒内没值就保留占位 "—"，不删元素不抛错 ----------
  function loadSiteUv() {
    const el = $("#site-uv");
    if (!el) return;
    const start = Date.now();
    (function poll() {
      const src = document.getElementById("busuanzi_value_site_uv");
      const v = src && src.textContent ? src.textContent.trim() : "";
      if (v) { el.textContent = v; return; }
      if (Date.now() - start < 3000) setTimeout(poll, 200);
      else el.textContent = "—";
    })();
  }

  // ---------- 下载前提示 ----------
  const dlg = $("#dl-dialog");
  const dlgGo = $("#dl-dialog-go");
  let pendingHref = "";
  $$(".js-download").forEach((a) => {
    a.addEventListener("click", (e) => {
      if (!dlg || typeof dlg.showModal !== "function") return;
      e.preventDefault();
      pendingHref = a.href;
      dlg.showModal();
    });
  });
  if (dlgGo) dlgGo.addEventListener("click", () => {
    if (pendingHref) window.open(pendingHref, "_blank", "noopener");
    if (dlg) dlg.close();
  });

  // ---------- 初始化 ----------
  try {
    const savedLang = localStorage.getItem("recframe-lang");
    if (savedLang === "en") lang = "en";
  } catch (e) {}
  saveLang(lang);
  applyVersion();
  renderCompare();
  equalizeMockHeights();
  loadDownloadCount();
  loadSiteUv();

  const langBtn = $("#lang-toggle");
  if (langBtn) langBtn.addEventListener("click", () => {
    saveLang(lang === "en" ? "zh" : "en");
    renderFeature(activeTab);
    paintHero();
    paintGuide();
    paintLogMore();
    renderCompare();
    equalizeMockHeights();
  });

  let resizeTimer = 0;
  addEventListener("resize", () => {
    clearTimeout(resizeTimer);
    resizeTimer = setTimeout(() => equalizeMockHeights(), 160);
  });
})();
