(() => {
  const root = document.documentElement;
  // 版本号集中在这里一处；HTML 里的下载链接是未加载 JS 前的兜底，同一版本。
  const APP_VERSION = "0.6.6";
  const REPO = "sysyqy/recframe";
  const ZIP_NAME = `RECFrame-v${APP_VERSION}-windows-x64.zip`;
  const EXE_NAME = `RECFrame-v${APP_VERSION}.exe`;
  const ZIP_URL = `https://github.com/${REPO}/releases/download/v${APP_VERSION}/${ZIP_NAME}`;
  const EXE_URL = `https://github.com/${REPO}/releases/download/v${APP_VERSION}/${EXE_NAME}`;

  // 内存实测数字集中在这一处；客户端拿到最终实测后只改这段。
  const MEMORY = {
  idle: { private: "3.43", ws: "10.20", settingsPrivate: "10.49", settingsWs: "31.29" },
  peak: { private: "32.55", ws: "48.7", profile: "录制峰值 · 1080p60 · 智能画质", codecZh: "H.264 硬编", codecEn: "H.264 hardware encoder" },
  stopped: { private: "3.43", ws: "0.2", settingsOpenPrivate: "10.05", settingsOpenWs: "0.2" },
  conditionZh: "实测于 Windows 11 x64、Ryzen 9 5900HX / RTX 3060 Laptop、1920×1080@240Hz、125% 缩放、v0.6.1。",
  conditionEn: "Measured on Windows 11 x64, Ryzen 9 5900HX / RTX 3060 Laptop, 1920×1080@240Hz, 125% scaling, v0.6.1."
};
const MEM_DETAIL = {
  idle: {
    zh: `私有内存 ${MEMORY.idle.private} MB；工作集（参考）${MEMORY.idle.ws} MB。打开设置时私有 ${MEMORY.idle.settingsPrivate} MB、工作集 ${MEMORY.idle.settingsWs} MB。`,
    en: `Private memory ${MEMORY.idle.private} MB; working set (reference) ${MEMORY.idle.ws} MB. With Settings open: private ${MEMORY.idle.settingsPrivate} MB, working set ${MEMORY.idle.settingsWs} MB.`
  },
  peak: {
    zh: `${MEMORY.peak.profile} · 工作集 ${MEMORY.peak.ws} MB · ${MEMORY.peak.codecZh}`,
    en: `${MEMORY.peak.profile} · working set ${MEMORY.peak.ws} MB · ${MEMORY.peak.codecEn}`
  },
  stopped: {
    zh: `停录后设置窗关闭：私有 ${MEMORY.stopped.private} MB、工作集 ${MEMORY.stopped.ws} MB。`,
    en: `After stop with Settings closed: private ${MEMORY.stopped.private} MB, working set ${MEMORY.stopped.ws} MB.`
  }
};

  let lang = "zh";
  const TITLE_ZH = document.title;
  const TEXT_EN = window.RECFRAME_TEXT_EN || {};
  const textOriginals = new WeakMap();
  const $ = (sel, el = document) => el.querySelector(sel);
  const $$ = (sel, el = document) => Array.from(el.querySelectorAll(sel));

  // 鼠标点顶部导航不要留下焦点框；键盘 Tab 仍保留可见焦点。
  $$(".nav-links a").forEach((a) => a.addEventListener("mousedown", (e) => e.preventDefault()));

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

  function syncHeaderOffset() {
    if (!topNav) return;
    root.style.setProperty("--header-h", topNav.offsetHeight + "px");
  }
  if (topNav) {
    const onScroll = () => topNav.classList.toggle("is-scrolled", scrollY > 8);
    addEventListener("scroll", onScroll, { passive: true });
    onScroll();
  }

  // ---------- 首屏演示：空闲 / 录制 / 暂停 ----------
  const win = $("#demo-window");
  const recBtn = $("#demo-rec-btn");
  const pauseBtn = $("#demo-pause-btn");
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
    if (typeof applyTheme === "function" && typeof mode === "string") applyTheme(mode, false);
    paintHero();
    paintGuide();
    paintLogMore();
    paintStylePickers();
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
    if (demoState === "recording") {
      demoSecs += 1;
      paintHero();
    }
  }, 1000);
  setInterval(() => showHeroScene(sceneIdx + 1), 5000);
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
  function fitGuideStage() {
    const stage = $(".guide-stage");
    if (!stage || !guidePanes.length) return;
    stage.classList.remove("stage-locked");
    stage.style.height = "";
    const prev = guideIdx;
    let max = 0;
    guidePanes.forEach((pane, i) => {
      guideIdx = i;
      guidePanes.forEach((p, j) => p.classList.toggle("is-active", j === i));
      max = Math.max(max, pane.offsetHeight);
    });
    guideIdx = prev;
    guidePanes.forEach((pane, i) => pane.classList.toggle("is-active", i === prev));
    if (max) stage.style.height = max + "px";
    stage.classList.add("stage-locked");
  }
  function goGuide(i) {
    const prev = guideIdx;
    guideIdx = Math.max(0, Math.min(guideSteps.length - 1, i));
    const stage = $(".guide-stage");
    if (stage && guideIdx !== prev) {
      stage.dataset.dir = guideIdx > prev ? "next" : "prev";
    }
    paintGuide();
  }
  guideSteps.forEach((btn, i) => btn.addEventListener("click", () => goGuide(i)));
  if (guidePrev) guidePrev.addEventListener("click", () => goGuide(guideIdx - 1));
  if (guideNext) guideNext.addEventListener("click", () => goGuide(guideIdx + 1));
  paintGuide();

  // ---------- 更新日志：默认只展开最近 3 个版本 ----------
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

  // 提示音风格：自定义网格菜单，首屏与「录制提示」演示共用，不会溢出卡片。
  function styleLabelOf(key) {
    const item = STYLE_OPTS.find(([k]) => k === key) || STYLE_OPTS[0];
    return lang === "en" ? item[2] : item[1];
  }
  function paintStylePickers() {
    $$(".style-picker").forEach((picker) => {
      const val = $(".style-picker-value", picker);
      if (val) val.textContent = styleLabelOf(soundStyle);
      $$(".style-picker-opt", picker).forEach((b) => {
        const on = b.dataset.value === soundStyle;
        b.textContent = styleLabelOf(b.dataset.value);
        b.classList.toggle("is-active", on);
        b.setAttribute("aria-selected", on ? "true" : "false");
      });
    });
  }
  function closeStylePickers(except) {
    $$(".style-picker").forEach((picker) => {
      if (picker === except) return;
      picker.classList.remove("is-open");
      const btn = $(".style-picker-btn", picker);
      const menu = $(".style-picker-menu", picker);
      if (btn) btn.setAttribute("aria-expanded", "false");
      if (menu) menu.hidden = true;
    });
  }
  function buildStylePicker(picker) {
    if (!picker || picker.dataset.bound === "1") return;
    const btn = $(".style-picker-btn", picker);
    const menu = $(".style-picker-menu", picker);
    if (!btn || !menu) return;
    picker.dataset.bound = "1";
    menu.innerHTML = "";
    STYLE_OPTS.forEach(([k]) => {
      const b = document.createElement("button");
      b.type = "button";
      b.className = "style-picker-opt";
      b.dataset.value = k;
      b.setAttribute("role", "option");
      b.addEventListener("click", () => {
        soundStyle = k;
        closeStylePickers();
        paintStylePickers();
        playCue("start", soundStyle);
      });
      menu.appendChild(b);
    });
    btn.addEventListener("click", (e) => {
      e.stopPropagation();
      const open = menu.hidden;
      closeStylePickers(picker);
      menu.hidden = !open;
      picker.classList.toggle("is-open", open);
      btn.setAttribute("aria-expanded", open ? "true" : "false");
    });
  }
  function initStylePickers(root = document) {
    $$(".style-picker", root).forEach(buildStylePicker);
    paintStylePickers();
  }
  document.addEventListener("click", (e) => {
    if (!e.target.closest(".style-picker")) closeStylePickers();
  });
  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape") closeStylePickers();
  });
  initStylePickers();

  // ---------- 特性：五项统一结构，右侧全是可操作演示 ----------
  const FEATURES = {
    frame: {
      title: "四边红框，<br>开录一眼就知道",
      desc: "录制时屏幕四边亮起红框，右上角显示计时，暂停变成琥珀色，结束时向中间收拢。默认不录入成片，也可在设置里按需开启。",
      actions: [],
    },
    quality: {
      title: "画质和编码，<br>选项都摆在明面上",
      desc: "H.264 / HEVC，最高 8K / 360 FPS 预设，智能画质或固定码率；240 Hz 高刷屏实测定帧 30.2 / 60.2 FPS，0 丢帧。",
      actions: [],
    },
    memory: {
      title: "内存占用小，<br>停录后会回落",
      desc: "闲置私有内存约 3.43\u00A0MB，1080p60 录制工作集约 48.7\u00A0MB，停录后自动回落至约 0.2\u00A0MB 工作集。",
      actions: [],
    },
    size: {
      title: "Rust 架构，<br>直接调用 Windows 原生接口",
      desc: "用 Rust 编写，直接调用 Windows 原生接口，不打包浏览器内核，也不需要额外运行库。",
      actions: [{ label: "看看怎么做到的", act: "rustInfo" }],
    },
    ui: {
      title: "误触停止，<br>按住再确认",
      desc: "启停和暂停能改成任意单键或组合键，保存前检查冲突。怕打游戏误触，停止键只保留按一下、0.5、1、1.5 秒四档。",
      actions: [{ label: "换一组快捷键", act: "hotkeyCycle" }],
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
      </div>
      <div class="f-controls">
        <button type="button" class="tool-pill is-primary" data-f="toggle" aria-pressed="false">开始演示</button>
        <button type="button" class="tool-pill" data-f="pause" disabled>暂停</button>
        <span class="f-opts">
          <button type="button" class="opt-chip is-on" data-opt="border">红框</button>
          <button type="button" class="opt-chip is-on" data-opt="bar">时间码</button>
        </span>
      </div>`,

    quality: `
      <div class="q-panel">
        <div class="q-row"><span>帧率</span><div class="seg" data-seg="fps">
          <button type="button" data-v="跟随屏幕">跟随屏幕</button><button type="button" data-v="30">30</button><button type="button" class="on" data-v="60">60</button><button type="button" data-v="120">120</button><button type="button" data-v="240">240</button><button type="button" data-v="360">360</button>
        </div></div>
        <div class="q-row"><span>分辨率</span><div class="seg" data-seg="res">
          <button type="button" class="on" data-v="原生分辨率">原生分辨率</button><button type="button" data-v="720p">720p</button><button type="button" data-v="1080p">1080p</button><button type="button" data-v="1440p">1440p</button><button type="button" data-v="4K">4K</button><button type="button" data-v="8K">8K</button>
        </div></div>
        <div class="q-row"><span>编码</span><div class="seg" data-seg="codec">
          <button type="button" class="on" data-v="H.264">H.264</button><button type="button" data-v="HEVC">HEVC</button>
        </div></div>
        <div class="q-row"><span>码率</span><div class="seg" data-seg="rate">
          <button type="button" class="on" data-v="智能画质">智能画质</button><button type="button" data-v="固定码率">固定码率</button>
        </div></div>
      </div>
      <div class="q-summary">
        <span>当前设置</span>
        <strong id="q-summary-text">原生分辨率 · 60 FPS · H.264 · 智能画质</strong>
      </div>`,

    memory: `
      <div class="m-card">
        <div class="m-head"><span>内存占用</span><em id="m-phase">未录制</em></div>
        <div class="m-reading"><strong id="m-value"></strong><span>MB</span></div>
        <div class="m-steps">
          <div class="m-step is-on" data-step="idle"><span>空闲私有</span><strong data-m-value><i>MB</i></strong></div>
          <div class="m-step" data-step="rec"><span>录制工作集</span><strong data-m-value><i>MB</i></strong></div>
          <div class="m-step" data-step="stop"><span>停录工作集</span><strong data-m-value><i>MB</i></strong></div>
        </div>
        <div class="m-controls">
          <button type="button" class="tool-pill is-primary" id="m-toggle" aria-pressed="false">开始演示</button>
          <span class="m-note">1080p60 H.264 实测</span>
        </div>
      </div>`,

    ui: `
      <div class="k-card">
        <div class="k-top">
          <div class="k-line">
            <div class="k-label"><span>开始 / 结束</span><small>按一下开始或结束</small></div>
            <div class="k-keys" id="k-start"><kbd>F9</kbd></div>
          </div>
          <div class="k-line">
            <div class="k-label"><span>暂停 / 继续</span><small>录制中随时暂停</small></div>
            <div class="k-keys" id="k-pause"><kbd>Shift</kbd><i>+</i><kbd>F9</kbd></div>
          </div>
        </div>
        <div class="k-block">
          <div class="k-block-head"><span>停止键防误触</span><small>避免游戏中误触结束录制</small></div>
          <div class="seg k-seg" data-seg="hold">
            <button type="button" class="on" data-v="0">按一下</button><button type="button" data-v="500">0.5 秒</button><button type="button" data-v="1000">1 秒</button><button type="button" data-v="1500">1.5 秒</button>
          </div>
        </div>
        <div class="k-test">
          <button type="button" class="hold-btn" id="hold-btn"><i id="hold-fill"></i><span class="hold-dot" aria-hidden="true"></span><span id="hold-label">按住试一下</span></button>
          <p id="hold-note">选好时长后按住下方按钮试一下。</p>
        </div>
      </div>`,

    size: `
      <div class="s-card">
        <div class="s-file">
          <span class="s-icon" aria-hidden="true"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8Z"/><path d="M14 2v6h6M9 15l-2 2 2 2M15 15l2 2-2 2M13 13l-2 6"/></svg></span>
          <div class="s-meta"><strong>Rust 架构</strong><span>RECFrame.exe · Windows 10 / 11 x64 · 428.0 KB</span></div>
        </div>
        <div class="s-facts">
          <div><span>开发语言</span><b>Rust</b></div>
          <div><span>界面与采集</span><b>Windows 原生接口</b></div>
          <div><span>安装与运行库</span><b>不需要</b></div>
        </div>
        <div class="s-foot">无浏览器内核 · 无额外运行库 · Apache-2.0</div>
      </div>`,
  };

  const FEATURES_EN = {
    frame: {
      title: "A red frame tells you<br>it is recording",
      desc: "When recording starts, the screen edges turn red and a timer sits top-right. Pause turns amber; ending collapses the frame inward. Excluded from the video by default, optional in settings.",
      actions: [],
    },
    quality: {
      title: "Quality and codecs,<br>all in plain sight",
      desc: "H.264 / HEVC, up to 8K / 360 FPS presets, smart quality or fixed bitrate; tested 30.2 / 60.2 FPS with 0 dropped frames on a 240 Hz screen.",
      actions: [],
    },
    memory: {
      title: "Low memory use,<br>drops after recording stops",
      desc: "About 3.43\u00A0MB idle private memory, ~48.7\u00A0MB working set while recording 1080p60, automatically trimmed to ~0.2\u00A0MB after stop.",
      actions: [],
    },
    size: {
      title: "Rust architecture,<br>native Windows APIs",
      desc: "Written in Rust and calls native Windows APIs directly, with no embedded browser and no extra runtime.",
      actions: [{ label: "See how it is built", act: "rustInfo" }],
    },
    ui: {
      title: "Guard against stray stops<br>with a hold to confirm",
      desc: "Start, pause and stop accept any key combination. To avoid accidental stops while gaming, the stop key has only Tap, 0.5s, 1s and 1.5s hold modes.",
      actions: [{ label: "Try another hotkey", act: "hotkeyCycle" }],
    },
  };

  // 英文模式下，演示控件里写死的中文短语按文本节点替换成英文。
  const MOCK_EN = {
    "开始": "Start", "暂停": "Pause", "继续": "Resume", "结束": "Stop", "红框": "Frame", "时间码": "Timer",
    "帧率": "Frame rate", "分辨率": "Resolution", "编码": "Codec", "码率": "Bitrate", "原生分辨率": "Native resolution", "跟随屏幕": "Display refresh",
    "720p": "720p", "1080p": "1080p", "1440p": "1440p", "4K": "4K", "8K": "8K", "30": "30", "120": "120", "240": "240", "360": "360",
    "保持当前占用": "Holding current usage", "已暂停": "Paused", "停在托盘，不占着内存": "Parked in the tray",
    "智能画质": "Smart", "固定码率": "Fixed", "当前设置": "Current settings",
    "智能画质按画面内容分配码率，文字和细线优先保住，不写死每分钟体积。": "Smart quality spends bits where the picture needs them and protects text edges.",
    "固定码率可手动填，数值越高文件越大。": "Fixed bitrate is yours to enter; higher values make larger files.",
    "内存占用": "Memory usage", "未录制": "Not recording", "录制中": "Recording", "停录后": "After stop", "录制最高": "Peak",
    "空闲私有": "Idle private", "录制工作集": "Rec. WS", "停录工作集": "Post-stop WS",
    "1080p60 H.264 实测": "Measured at 1080p60 H.264",
    "开始演示": "Start demo", "结束演示": "Stop demo",
    "Windows 10 / 11 x64": "Windows 10 / 11 x64", "开发语言": "Language", "界面与采集": "UI & capture",
    "Windows 原生接口": "Native Windows APIs", "安装与运行库": "Installer / runtime", "不需要": "None needed",
    "Rust 架构": "Rust architecture",
    "RECFrame.exe · Windows 10 / 11 x64 · 428.0 KB": "RECFrame.exe · Windows 10 / 11 x64 · 428.0 KB",
    "无浏览器内核 · 无额外运行库 · Apache-2.0": "No browser engine · no extra runtime · Apache-2.0",
    "开始 / 结束": "Start / Stop", "暂停 / 继续": "Pause / Resume",
    "按一下开始或结束": "Press once to start or stop", "录制中随时暂停": "Pause or resume anytime",
    "停止键防误触": "Hold-to-stop guard", "避免游戏中误触结束录制": "Avoid accidental stops while gaming",
    "选好时长后按住下方按钮试一下。": "Pick a duration, then hold the button below.",
    "按一下": "Tap", "0.5 秒": "0.5s", "1 秒": "1s", "1.5 秒": "1.5s", "按住试一下": "Hold to test",
    "已停止录制": "Recording stopped", "松早了，再按住": "Released early, hold again", "继续按住…": "Keep holding…",
    "进度走满，触发停止并播放结束提示音。再按一次可以重试。": "Threshold reached, stop fires and plays the stop cue. Press again to retry.",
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
      brandSub: "录屏软件",
      heroTitle: 'RECFrame<span class="h1-accent-dot" aria-hidden="true"></span><br><span class="h1-soft">轻·快·好·省</span>',
      heroLead: "简单的录屏软件",
      downloadFree: "免费下载", viewSource: "看源码", demoStop: "结束演示", demoPause: "暂停", demoResume: "继续", demoScene: "换个画面",
      styleLabel: "提示音风格",
      featTitle: "功能演示",
      tabFrame: "录制提示", tabQuality: "画质编码", tabMemory: "内存占用", tabSize: "架构", tabKeys: "热键与防误触",
      cmpTitle: "对比",
      fnDate: "数据核对日期 2026-12-22。",
      fnDash: "“—”表示未查到公开数据。",
      fnMemory: "运行内存：RECFrame 与 WCap 为 2026-12-22 同一台 Windows 11 x64 机器、1080p60 H.264、Get-Process 私有内存（PrivateUsage）实测；Windows、OBS、NVIDIA 为第三方公开测试或后台读数（OBS 为 2 路 1080p60 采集、任务管理器显示值），口径不同，仅作参考。NVIDIA 未公开录制峰值。",
      visitPv: "访问量",
      macosSoon: "macOS · 开发中", linuxSoon: "Linux · 开发中",
      specMemIdle: "空闲内存 3.43 MB", specMemFree: "自动释放闲置内存", specSize: "单文件 428.0 KB",
      specPresets: "最高 8K / 360 FPS 预设", specCodec: "H.264 / HEVC 硬编优先", specArch: "Rust 原生架构",
      footerLegal: "© 2026 SYSYQY · Apache-2.0 · Windows 10 / 11 x64 · macOS / Linux 开发中",
      statsSrc: "下载次数来自 GitHub Releases 公开接口。",
      sourcesTitle: "数据来源与校对",
      closeLabel: "关闭",
      dlBtn: "下载", dlExe: "下载 RECFrame.exe",
      thanksTitle: "谢谢提意见的人", footerTag: "轻·快·好·省 录屏软件。",
      navFeat: "特性", navQuick: "快速入门", navCmp: "对比", navDl: "下载", navLog: "更新", navFaq: "问答",
      kickQuick: "快速入门", quickTitle: "三步开始录制", quickLead: "下载即用，不需要安装，也不用注册账号。",
      quick1T: "下载并运行", quick1D: '下载 <code>RECFrame.exe</code>，双击运行。程序会常驻系统托盘。',
      quick2T: "按热键录制", quick2D: '按 <kbd>PrtSc</kbd> 开始录制，屏幕上会出现红框和计时；再按一次结束，按 <kbd>Shift</kbd> + <kbd>PrtSc</kbd> 暂停或继续。',
      quick3T: "保存并发送", quick3D: '录制结束后保存视频，并把视频文件复制到剪贴板；在聊天窗口按 <kbd>Ctrl</kbd> + <kbd>V</kbd> 即可发送。',
      guidePrev: "上一步", guideNext: "下一步",
      guideS1ToastT: "已启动", guideS1ToastD: '按 <kbd>PrtSc</kbd> 开始或结束录制', guideS1Tray: "系统托盘",
      sceneCode: "代码录屏", gCodeComment: "// 红框和计时默认不录入成片",
      guideS3Saved: "视频已保存", guideS3File: "录制结束自动保存", guideS3Copy: "视频文件已复制", guideS3Paste: '聊天窗口 <kbd>Ctrl</kbd> + <kbd>V</kbd> 发送',
      kickFeat: "功能演示", kickCmp: "对比", kickDl: "下载", kickLog: "更新", hLog: "最近更新", kickRoad: "路线图", hRoad: "接下来做什么",
      kickFaq: "问答", hFaq: "你可能想问",
      repo: "GitHub 仓库", dlCount: "已下载", times: "次",
      rustBadge: "Rust 原生", ossBadge: "Apache-2.0 开源", rustTitle: "Rust 原生",
      rustDesc: "用 Rust 编写，直接调用 Windows 原生接口，不需要安装器和额外运行库。",
      rustPoint1: "Apache-2.0 开源", rustPoint2: "停录后释放编码器与纹理池",
      footerFeedback: "反馈", footerPrivacy: "隐私", footerTag: "轻·快·好·省 录屏软件",
      dlLead: 'Windows 10 / 11 x64。macOS 与 Linux 正在开发中。',
      dlMeta: "免费，无广告，无需账号 · Apache-2.0 · 428.0 KB（438,272 B）",
    },
    en: {
      brandSub: "Screen recorder",
      heroTitle: 'RECFrame<span class="h1-accent-dot" aria-hidden="true"></span><br><span class="h1-soft">Light · Fast</span><br><span class="h1-soft">Good · Lean</span>',
      heroLead: "A simple screen recorder.",
      downloadFree: "Download free", viewSource: "Source code", demoStop: "Stop demo", demoPause: "Pause", demoResume: "Resume", demoScene: "Switch scene",
      styleLabel: "Cue style",
      featTitle: "Live demo",
      tabFrame: "Frame & cue", tabQuality: "Quality", tabMemory: "Memory", tabSize: "Architecture", tabKeys: "Hotkeys",
      cmpTitle: "Compare",
      fnDate: "Data checked 2026-12-22.",
      fnDash: "“—” means no public data was found.",
      fnMemory: "Runtime memory: RECFrame and WCap were measured locally on the same Windows 11 x64 machine on 2026-12-22 at 1080p60 H.264 using Get-Process private memory (PrivateUsage). Windows, OBS and NVIDIA numbers come from third-party tests or background readings (OBS is 2x 1080p60 capture sources, Task Manager value); definitions differ, compare with care. NVIDIA does not publish a recording peak.",
      visitPv: "Views",
      macosSoon: "macOS · Dev", linuxSoon: "Linux · Dev",
      specMemIdle: "3.43 MB idle memory", specMemFree: "Releases idle memory automatically", specSize: "428.0 KB single exe",
      specPresets: "Up to 8K / 360 FPS presets", specCodec: "H.264 / HEVC, hardware first", specArch: "Native Rust architecture",
      footerLegal: "© 2026 SYSYQY · Apache-2.0 · Windows 10 / 11 x64 · macOS / Linux in development",
      statsSrc: "Downloads come from the public GitHub Releases API.",
      sourcesTitle: "Data sources and proofreading",
      closeLabel: "Close",
      dlBtn: "Download", dlExe: "Download RECFrame.exe",
      thanksTitle: "Thanks to everyone who spoke up", footerTag: "Light, fast, refined screen recorder.",
      navFeat: "Features", navQuick: "Quick start", navCmp: "Compare", navDl: "Download", navLog: "Changelog", navFaq: "FAQ",
      kickQuick: "Quick start", quickTitle: "Start recording in three steps", quickLead: "Download and run. No installer, no account.",
      quick1T: "Download and run", quick1D: 'Download <code>RECFrame.exe</code> and double-click to run. It stays in the system tray.',
      quick2T: "Press the hotkey", quick2D: 'Press <kbd>PrtSc</kbd> to start recording; a red frame and timer appear. Press again to stop, or <kbd>Shift</kbd> + <kbd>PrtSc</kbd> to pause and resume.',
      quick3T: "Save and send", quick3D: 'The video is saved when recording ends and the video file is copied to the clipboard. Press <kbd>Ctrl</kbd> + <kbd>V</kbd> in a chat window to send it.',
      guidePrev: "Previous", guideNext: "Next",
      guideS1ToastT: "Started", guideS1ToastD: 'Press <kbd>PrtSc</kbd> to start or stop', guideS1Tray: "System tray",
      sceneCode: "Code capture", gCodeComment: "// Frame and timer stay out of the video",
      guideS3Saved: "Video saved", guideS3File: "Saved when recording stops", guideS3Copy: "Video file copied", guideS3Paste: '<kbd>Ctrl</kbd> + <kbd>V</kbd> in chat to send',
      kickFeat: "Live demo", kickCmp: "Compare", kickDl: "Download", kickLog: "Changelog", hLog: "Recent changes", kickRoad: "Roadmap", hRoad: "What comes next",
      kickFaq: "FAQ", hFaq: "Questions you may have",
      repo: "GitHub repository", dlCount: "Downloads", times: "",
      rustBadge: "Rust", ossBadge: "Apache-2.0", rustTitle: "Native Rust",
      rustDesc: "Written in Rust and calls native Windows APIs directly. No installer and no extra runtime.",
      rustPoint1: "Apache-2.0 open source", rustPoint2: "Encoder and texture pool released after stop",
      footerFeedback: "Feedback", footerPrivacy: "Privacy", footerTag: "Light, fast, refined screen recorder",
      dlLead: 'Windows 10 / 11 x64. macOS and Linux are in development.',
      dlMeta: "Free, no ads, no account · Apache-2.0 · 428.0 KB (438,272 B)",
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
  const featureActions = $("#feature-actions");

  function cleanupFeature() {
    cleanups.forEach((fn) => { try { fn(); } catch (e) {} });
    cleanups = [];
    mockHooks = {};
  }

  function renderFeature(tab, animate = false) {
    cleanupFeature();
    activeTab = tab;
    const f = (lang === "en" ? FEATURES_EN : FEATURES)[tab] || FEATURES[tab];
    if (!f) return;
    if (featureCard) featureCard.dataset.mode = tab;
    if (featureTitle) featureTitle.innerHTML = f.title;
    if (featureDesc) featureDesc.textContent = f.desc;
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
      initStylePickers(featureMock);
      initFeatureMock(tab);
      localizeMock(featureMock);
      if (animate && !prefersReducedMotion()) {
        featureMock.classList.remove("feature-stage-enter");
        void featureMock.offsetWidth;
        featureMock.classList.add("feature-stage-enter");
        if (featureTitle) {
          featureTitle.classList.remove("feature-stage-enter");
          void featureTitle.offsetWidth;
          featureTitle.classList.add("feature-stage-enter");
        }
      }
    }
  }

  function initFeatureMock(tab) {
    const stage = featureMock;
    if (!stage) return;

    if (tab === "frame") {
      const screen = $("#f-screen", stage);
      const label = $("#f-tally-label", stage);
      const time = $("#f-tally-time", stage);
      const toggleBtn = $('[data-f="toggle"]', stage);
      const pauseBtn = $('[data-f="pause"]', stage);
      let state = "idle";
      let secs = 0;
      const paint = () => {
        const busy = state !== "idle";
        const live = state === "recording";
        const paused = state === "paused";
        screen.classList.toggle("is-live", live);
        screen.classList.toggle("is-paused", paused);
        screen.classList.toggle("is-idle", state === "idle");
        label.textContent = state === "idle" ? "STBY" : paused ? "PAUSED" : "REC";
        time.textContent = state === "idle" ? "--:--" : `${pad(Math.floor(secs / 60))}:${pad(secs % 60)}`;
        if (toggleBtn) {
          toggleBtn.textContent = busy ? L("结束演示", "Stop demo") : L("开始演示", "Start demo");
          toggleBtn.setAttribute("aria-pressed", String(busy));
        }
        if (pauseBtn) {
          pauseBtn.disabled = !busy;
          pauseBtn.textContent = paused ? L("继续", "Resume") : L("暂停", "Pause");
        }
      };
      const timer = setInterval(() => { if (state === "recording") { secs += 1; paint(); } }, 1000);
      cleanups.push(() => clearInterval(timer));
      if (toggleBtn) toggleBtn.addEventListener("click", () => {
        if (state !== "idle") { state = "idle"; secs = 0; playCue("stop"); }
        else { state = "recording"; secs = 0; playCue("start"); }
        paint();
      });
      if (pauseBtn) pauseBtn.addEventListener("click", () => {
        if (state === "idle") return;
        if (state === "recording") { state = "paused"; playCue("pause"); }
        else { state = "recording"; playCue("resume"); }
        paint();
      });
      const updateOpts = () => {
        const hasBorder = $('[data-opt="border"]', stage).classList.contains("is-on");
        const hasBar = $('[data-opt="bar"]', stage).classList.contains("is-on");
        screen.classList.toggle("no-border", !hasBorder);
        screen.classList.toggle("no-bar", !hasBar);
      };
      $$(".opt-chip", stage).forEach((chip) => chip.addEventListener("click", () => {
        chip.classList.toggle("is-on");
        updateOpts();
      }));
      paint();
      updateOpts();
    }

    if (tab === "quality") {
      const state = { fps: "60", res: "原生分辨率", codec: "H.264", rate: "智能画质" };
      const summary = $("#q-summary-text", stage);
      const paint = () => {
        const fpsText = state.fps === "跟随屏幕" ? L("跟随屏幕", "Display refresh") : state.fps + " FPS";
        summary.textContent = `${state.res} · ${fpsText} · ${state.codec} · ${state.rate === "智能画质" ? L("智能画质", "Smart") : L("固定码率", "Fixed")}`;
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
      paint();
    }

    if (tab === "memory") {
      const phaseEl = $("#m-phase", stage);
      const valueEl = $("#m-value", stage);
      const toggleBtn = $("#m-toggle", stage);
      const steps = $$(".m-step", stage);
      let state = "idle";
      const COPY = {
        idle: { phase: ["空闲私有内存", "Idle private memory"], value: MEMORY.idle.private, step: "idle" },
        recording: { phase: ["1080p60 录制工作集", "1080p60 working set"], value: MEMORY.peak.ws, step: "rec" },
        stopped: { phase: ["停录后工作集", "Working set after stop"], value: MEMORY.stopped.ws, step: "stop" },
      };
      const paint = () => {
        const c = COPY[state];
        const live = state === "recording";
        phaseEl.textContent = L(c.phase[0], c.phase[1]);
        valueEl.textContent = c.value;
        const valByStep = { idle: MEMORY.idle.private, rec: MEMORY.peak.ws, stop: MEMORY.stopped.ws };
        steps.forEach((el) => {
          const v = valByStep[el.dataset.step];
          const strong = $("strong", el);
          if (v && strong) strong.innerHTML = `${v} <i>MB</i>`;
        });
        steps.forEach((el) => el.classList.toggle("is-on", el.dataset.step === c.step));
        if (toggleBtn) {
          toggleBtn.textContent = live ? L("结束演示", "Stop demo") : L("开始演示", "Start demo");
          toggleBtn.setAttribute("aria-pressed", String(live));
        }
      };
      if (toggleBtn) toggleBtn.addEventListener("click", () => {
        if (state === "recording") { state = "stopped"; playCue("stop"); }
        else { state = "recording"; playCue("start"); }
        paint();
      });
      paint();
    }

    if (tab === "ui") {
      const combos = [["F9"], ["PrtSc"], ["Ctrl", "F9"], ["Alt", "R"]];
      const pauseCombos = [["Shift", "F9"], ["Shift", "PrtSc"], ["Ctrl", "F9"], ["Alt", "P"]];
      let comboTab = 0;
      const startKeys = $("#k-start", stage);
      const pauseKeys = $("#k-pause", stage);
      const paintCombo = () => {
        startKeys.innerHTML = combos[comboTab].map((k) => `<kbd>${k}</kbd>`).join('<i>+</i>');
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

    if (tab === "size") {
      mockHooks.rustInfo = () => {
        openModal($("#rust-dialog"));
      };
    }
  }

  // ---------- 通用动效辅助：减弱动态偏好、共享滑动指示器、可打断手风琴、景深弹窗 ----------
  const prefersReducedMotion = () =>
    Boolean(window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches);

  let featureIndicator = null;
  function initFeatureIndicator() {
    const bar = $(".feature-tabs");
    if (!bar) return;
    featureIndicator = $(".ftab-indicator", bar);
    if (!featureIndicator) {
      featureIndicator = document.createElement("span");
      featureIndicator.className = "ftab-indicator";
      featureIndicator.setAttribute("aria-hidden", "true");
      bar.prepend(featureIndicator);
    }
    bar.classList.add("has-indicator");
    moveFeatureIndicator(false);
  }

  function moveFeatureIndicator(animate = true) {
    const bar = $(".feature-tabs");
    const active = $(".ftab.is-active", bar || document);
    if (!bar || !featureIndicator || !active) return;
    const prevTransition = featureIndicator.style.transition;
    if (!animate || prefersReducedMotion()) {
      featureIndicator.style.transition = "none";
    }
    featureIndicator.style.width = active.offsetWidth + "px";
    featureIndicator.style.height = active.offsetHeight + "px";
    featureIndicator.style.transform = `translate3d(${active.offsetLeft}px, ${active.offsetTop}px, 0)`;
    if (!animate || prefersReducedMotion()) {
      void featureIndicator.offsetWidth;
      featureIndicator.style.transition = prevTransition;
    }
  }

  function initSmoothAccordions() {
    const states = new WeakMap();
    $$("details.faq-item, details.log-item").forEach((details) => {
      const summary = $("summary", details);
      const body = $(".faq-body, .log-body", details);
      if (!summary || !body) return;
      summary.addEventListener("click", (e) => {
        if (prefersReducedMotion() || typeof details.animate !== "function") return;
        e.preventDefault();
        const prev = states.get(details);
        const isCurrentlyClosing = prev ? prev.closing : false;
        const startH = details.getBoundingClientRect().height;
        if (prev) {
          prev.token += 1;
          try { prev.anim.cancel(); } catch (_) {}
          try { if (prev.bodyAnim) prev.bodyAnim.cancel(); } catch (_) {}
        }
        const shouldOpen = isCurrentlyClosing || !details.open;
        const token = (prev ? prev.token : 0) + 1;
        details.style.overflow = "hidden";
        if (shouldOpen) {
          details.open = true;
          const endH = details.scrollHeight;
          const anim = details.animate(
            [{ height: `${startH}px` }, { height: `${endH}px` }],
            { duration: 240, easing: "cubic-bezier(0.22, 1, 0.36, 1)" }
          );
          const bodyAnim = body.animate(
            [
              { opacity: 0, filter: "blur(4px)", transform: "translateY(-4px)" },
              { opacity: 1, filter: "blur(0px)", transform: "translateY(0)" },
            ],
            { duration: 220, easing: "cubic-bezier(0.22, 1, 0.36, 1)" }
          );
          states.set(details, { anim, bodyAnim, closing: false, token });
          anim.onfinish = () => {
            const cur = states.get(details);
            if (!cur || cur.token !== token) return;
            details.style.height = "";
            details.style.overflow = "";
            states.delete(details);
          };
        } else {
          const endH = summary.getBoundingClientRect().height;
          const anim = details.animate(
            [{ height: `${startH}px` }, { height: `${endH}px` }],
            { duration: 190, easing: "cubic-bezier(0.22, 1, 0.36, 1)" }
          );
          const bodyAnim = body.animate(
            [
              { opacity: 1, filter: "blur(0px)" },
              { opacity: 0, filter: "blur(3px)" },
            ],
            { duration: 150, easing: "cubic-bezier(0.22, 1, 0.36, 1)" }
          );
          states.set(details, { anim, bodyAnim, closing: true, token });
          anim.onfinish = () => {
            const cur = states.get(details);
            if (!cur || cur.token !== token) return;
            details.open = false;
            details.style.height = "";
            details.style.overflow = "";
            states.delete(details);
          };
        }
      });
    });
  }

  const syncModalBodyState = () => {
    const anyOpen = $$("dialog").some((d) => d.open && !d.classList.contains("is-closing"));
    document.body.classList.toggle("has-modal", anyOpen);
  };

  function openModal(d) {
    if (!d || typeof d.showModal !== "function" || d.open) return;
    d.classList.remove("is-closing");
    d.showModal();
    document.body.classList.add("has-modal");
  }

  function closeModal(d) {
    if (!d || !d.open || d.classList.contains("is-closing")) return;
    if (prefersReducedMotion()) {
      d.close();
      syncModalBodyState();
      return;
    }
    d.classList.add("is-closing");
    document.body.classList.remove("has-modal");
    setTimeout(() => {
      if (d.open) d.close();
      d.classList.remove("is-closing");
      syncModalBodyState();
    }, 180);
  }

  function bindModalEnhancements(d) {
    if (!d) return;
    d.addEventListener("cancel", (e) => {
      e.preventDefault();
      closeModal(d);
    });
    d.addEventListener("click", (e) => {
      if (e.target === d) closeModal(d);
    });
    const form = $('form[method="dialog"]', d);
    if (form) {
      form.addEventListener("submit", (e) => {
        if (prefersReducedMotion()) return;
        e.preventDefault();
        closeModal(d);
      });
    }
    d.addEventListener("close", syncModalBodyState);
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
    moveFeatureIndicator(true);
    renderFeature(next, true);
  }));

  // ---------- 对比区 ----------
  const TOOLS = [
    { key: "rec", hl: true },
    { key: "wing" },
    { key: "wcap" },
    { key: "obs" },
    { key: "nvidia" },
  ];
  const TOOLS_LABEL = {
    wing: ["Windows 录制", "Windows recording"],
    wcap: ["WCap", "WCap"],
    obs: ["OBS Studio", "OBS Studio"],
    nvidia: ["NVIDIA 录制", "NVIDIA recording"],
  };
  const CMP_ROWS = [
    {
      dim: "安装与形态",
      cells: {
        rec: { note: "免安装单文件 · 双击即用", noteEn: "Single portable exe" },
        wing: { note: "系统自带", noteEn: "Built into Windows" },
        wcap: { note: "免安装单文件", noteEn: "Single portable exe" },
        obs: { note: "需安装 · 体积较大", noteEn: "Installer · larger footprint" },
        nvidia: { note: "绑定显卡套件", noteEn: "Bundled with GPU suite" },
      },
    },
    {
      dim: "开录提醒",
      cells: {
        rec: { note: "四边红框 + 迷你时间码<br>默认不录入成片", noteEn: "Red frame + mini tally<br>excluded by default" },
        wing: { note: "Win + G 控制条", noteEn: "Win + G bar" },
        wcap: { note: "录制指示边框", noteEn: "Recording indicator border" },
        obs: { note: "主界面录制按钮", noteEn: "Main window button" },
        nvidia: { note: "Alt + Z 浮窗", noteEn: "Alt + Z overlay" },
      },
    },
    {
      dim: "录完即发",
      cells: {
        rec: { note: "视频文件直粘剪贴板", noteEn: "MP4 file copied to clipboard" },
        wing: { note: "手动打开目录", noteEn: "Open folder manually" },
        wcap: { note: "手动打开目录", noteEn: "Open folder manually" },
        obs: { note: "手动打开目录", noteEn: "Open folder manually" },
        nvidia: { note: "手动去图库找", noteEn: "Open gallery manually" },
      },
    },
    {
      dim: "防误触与音效",
      cells: {
        rec: { note: "长按停止确认 + 6 套提示音", noteEn: "Hold-to-stop + 6 cues" },
        wing: { note: "无", noteEn: "None" },
        wcap: { note: "无", noteEn: "None" },
        obs: { note: "需插件配置", noteEn: "Plugin required" },
        nvidia: { note: "无", noteEn: "None" },
      },
    },
    {
      dim: "画质与编码",
      cells: {
        rec: { note: "H.264 / HEVC · 最高 8K / 360 FPS", noteEn: "H.264 / HEVC · up to 8K / 360 FPS" },
        wing: { note: "H.264 MP4 · 最高 1080p60", noteEn: "H.264 · up to 1080p60" },
        wcap: { note: "H.264 / HEVC / AV1", noteEn: "H.264 / HEVC / AV1" },
        obs: { note: "x264 / NVENC / QSV / AMD", noteEn: "x264 / NVENC / QSV / AMD" },
        nvidia: { note: "H.264 / HEVC / AV1 · 最高 8K", noteEn: "H.264 / HEVC / AV1 · up to 8K" },
      },
    },
    {
      dim: "闲置内存",
      cells: {
        rec: { note: "3.43 MB 私有<br>停录工作集 0.2 MB", noteEn: "3.43 MB private<br>0.2 MB WS after stop" },
        wing: { note: "~30–80 MB", noteEn: "~30–80 MB" },
        wcap: { note: "~4 MB", noteEn: "~4 MB" },
        obs: { note: "~49 MB+", noteEn: "~49 MB+" },
        nvidia: { note: "~210 MB+", noteEn: "~210 MB+" },
      },
    },
    {
      dim: "起录响应",
      cells: {
        rec: { note: "秒亮红框 · 约 0.3s 就绪", noteEn: "Instant red frame · ~0.3s ready" },
        wing: { note: "需唤起 Game Bar", noteEn: "Opens Game Bar" },
        wcap: { note: "即时", noteEn: "Instant" },
        obs: { note: "冷启动数秒", noteEn: "Cold start takes seconds" },
        nvidia: { note: "依赖后台显卡套件", noteEn: "Requires GPU suite" },
      },
    },
    {
      dim: "停录资源回收",
      cells: {
        rec: { note: "自动回收工作集 + 清理缓存", noteEn: "Auto WS trim + cache clean" },
        wing: { note: "无自动回收", noteEn: "No auto cleanup" },
        wcap: { note: "无自动回收", noteEn: "No auto cleanup" },
        obs: { note: "无自动回收", noteEn: "No auto cleanup" },
        nvidia: { note: "无自动回收", noteEn: "No auto cleanup" },
      },
    },
    {
      dim: "开源与隐私",
      cells: {
        rec: { note: "Apache-2.0 · 无遥测无账号", noteEn: "Apache-2.0 · no telemetry" },
        wing: { note: "随 Windows 许可", noteEn: "Windows license" },
        wcap: { note: "Unlicense 开源", noteEn: "Unlicense" },
        obs: { note: "GPL-2.0 开源", noteEn: "GPL-2.0" },
        nvidia: { note: "闭源免费", noteEn: "Closed, free" },
      },
    },
  ];
  const CMP_SOURCES = {
    rec: [
      { labelZh: "Releases 资产", labelEn: "Releases assets", url: "https://api.github.com/repos/sysyqy/recframe/releases/latest" },
      { labelZh: "README", labelEn: "README", url: "https://github.com/sysyqy/recframe/blob/main/README.zh-CN.md" },
      { labelZh: "LICENSE", labelEn: "LICENSE", url: "https://github.com/sysyqy/recframe/blob/main/LICENSE" },
    ],
    wing: [
      { labelZh: "Microsoft Support：Xbox Game Bar 录制", labelEn: "Microsoft Support: Xbox Game Bar recording", url: "https://support.microsoft.com/zh-CN/accessibility/windows/use-a-screen-reader-to-record-your-screen-with-xbox-game-bar" },
      { labelZh: "Microsoft Store：Xbox Game Bar 为 Windows 系统组件", labelEn: "Microsoft Store: Xbox Game Bar is a Windows system component", url: "https://apps.microsoft.com/detail/9nzkpstsnw4p?hl=zh-CN&gl=SI" },
      { labelZh: "Microsoft Services Agreement：随 Windows 附带软件的许可条款", labelEn: "Microsoft Services Agreement: license terms for software included with Windows", url: "https://www.microsoft.com/en-us/servicesagreement/upcoming" },
      { labelZh: "IQON：Game Bar 与 Game DVR 内存占用（30–80 MB / 200–600 MB）", labelEn: "IQON: Game Bar and Game DVR memory use (30–80 MB / 200–600 MB)", url: "https://iqondigital.com/learn/pc-optimization/game-bar-dvr" },
      { labelZh: "techshali：Game Bar / OBS 录制内存对比（第三方测试）", labelEn: "techshali: Game Bar / OBS recording memory comparison (third-party test)", url: "https://techshali.com/best-screen-recording-software/" },
    ],
    wcap: [
      { labelZh: "wcap-x64.exe", labelEn: "wcap-x64.exe", url: "https://raw.githubusercontent.com/wiki/mmozeiko/wcap/wcap-x64.exe" },
      { labelZh: "wcap-arm64.exe", labelEn: "wcap-arm64.exe", url: "https://raw.githubusercontent.com/wiki/mmozeiko/wcap/wcap-arm64.exe" },
      { labelZh: "GitHub 仓库", labelEn: "GitHub repository", url: "https://api.github.com/repos/mmozeiko/wcap" },
      { labelZh: "README", labelEn: "README", url: "https://raw.githubusercontent.com/mmozeiko/wcap/master/README.md" },
      { labelZh: "LICENSE", labelEn: "LICENSE", url: "https://raw.githubusercontent.com/mmozeiko/wcap/master/LICENSE" },
      { labelZh: "wcap_config.h", labelEn: "wcap_config.h", url: "https://raw.githubusercontent.com/mmozeiko/wcap/master/wcap_config.h" },
      { labelZh: "wcap.c", labelEn: "wcap.c", url: "https://raw.githubusercontent.com/mmozeiko/wcap/master/wcap.c" },
      { labelZh: "CHANGELOG", labelEn: "CHANGELOG", url: "https://raw.githubusercontent.com/mmozeiko/wcap/master/CHANGELOG.md" },
    ],
    obs: [
      { labelZh: "Releases 资产（v33.0.3 Windows 安装包字节数）", labelEn: "Releases asset (v33.0.3 Windows installer bytes)", url: "https://api.github.com/repos/obsproject/obs-studio/releases/latest" },
      { labelZh: "GitHub 仓库（GPL-2.0 元数据）", labelEn: "GitHub repository (GPL-2.0 metadata)", url: "https://api.github.com/repos/obsproject/obs-studio" },
      { labelZh: "GitHub Languages（C / C++ 占比）", labelEn: "GitHub Languages (C / C++ share)", url: "https://api.github.com/repos/obsproject/obs-studio/languages" },
      { labelZh: "OBS Studio Overview（录制路径、文件名格式、编码器）", labelEn: "OBS Studio Overview (recording path, file-name format, encoder)", url: "https://obsproject.com/wiki/OBS-Studio-Overview" },
      { labelZh: "OBS 开发指南（C/C++ 与 GPLv2）", labelEn: "OBS development guide (C/C++ and GPLv2)", url: "https://obsproject.com/wiki/Getting-Started-With-OBS-Studio-Development" },
      { labelZh: "OBS 官方论坛（托盘红点与计时为论坛二级说明）", labelEn: "OBS official forum (tray dot and timer are secondary forum notes)", url: "https://obsproject.com/forum/threads/111369/" },
      { labelZh: "OBS 官方论坛：32.0.4 内存读数（空场景 48.9 MB、2 路 1080p60 源 290.7 MB）", labelEn: "OBS forum: 32.0.4 memory readings (empty scene 48.9 MB, two 1080p60 sources 290.7 MB)", url: "https://obsproject.com/forum/threads/obs-is-taking-up-most-of-my-computer-memory-lagging-on-startup-and-while-streaming.193077/" },
    ],
    nvidia: [
      { labelZh: "NVIDIA ShadowPlay 官方页（8K HDR30 / 4K HDR120、AV1）", labelEn: "NVIDIA ShadowPlay official page (8K HDR30 / 4K HDR120, AV1)", url: "https://www.nvidia.com/en-us/geforce/geforce-experience/shadowplay/" },
      { labelZh: "NVIDIA FAQ（600 MB 磁盘、2 GB 系统内存、驱动要求）", labelEn: "NVIDIA FAQ (600 MB disk, 2 GB system memory, driver requirement)", url: "https://www.nvidia.com/en-us/geforce/geforce-experience/faq/" },
      { labelZh: "NVIDIA App Release Highlights（240 FPS、保存目录可配置、Gallery）", labelEn: "NVIDIA App Release Highlights (240 FPS, configurable save folder, Gallery)", url: "https://www.nvidia.com/en-me/software/nvidia-app/release-highlights/" },
      { labelZh: "NVIDIA App 功能页（Alt+Z / Alt+F9、保存位置与 Gallery）", labelEn: "NVIDIA App features page (Alt+Z / Alt+F9, save location and Gallery)", url: "https://www.nvidia.cn/geforce/news/gfecnt/202411/nvidia-app-download-and-features/" },
      { labelZh: "TechSpot：NVIDIA App 11.0.9 安装包 176 MB", labelEn: "TechSpot: NVIDIA App 11.0.9 installer 176 MB", url: "https://www.techspot.com/downloads/7608-nvidia-app.html" },
      { labelZh: "Techdows：NVIDIA App 11.0.9.251 安装包 174.8 MB", labelEn: "Techdows: NVIDIA App 11.0.9.251 installer 174.8 MB", url: "https://techdows.com/download-nvidia-app-for-pc-windows-11-10-mac.html" },
      { labelZh: "HardForum：NVIDIA App 后台内存实测（5 进程约 150 MB + nvcontainer 60 MB）", labelEn: "HardForum: NVIDIA App background memory (5 processes ~150 MB + nvcontainer 60 MB)", url: "https://hardforum.com/threads/nvidia-app-v1-0-review.2037871/" },
    ],
  };
  const tr = (zh) => (lang === "en" && TEXT_EN[zh]) ? TEXT_EN[zh] : zh;

  function cmpCellHtml(cell, hl) {
    if (!cell) return "<td></td>";
    const note = lang === "en" ? (cell.noteEn || tr(cell.note)) : cell.note;
    if (hl) return `<td class="hl"><span class="cmp-cell-text">${note}</span></td>`;
    return `<td><span class="cmp-cell-text">${note}</span></td>`;
  }

  function renderCompare() {
    const table = $("#cmp-table");
    if (!table) return;

    let head = "<thead><tr><th>" + tr("项目") + "</th>";
    TOOLS.forEach((t) => {
      const labels = t.hl ? ["RECFrame", "RECFrame"] : TOOLS_LABEL[t.key];
      const label = lang === "en" ? labels[1] : labels[0];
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

    const sourceList = $("#cmp-source-list");
    if (sourceList) {
      sourceList.innerHTML = "";
      Object.keys(CMP_SOURCES).forEach((key) => {
        const group = document.createElement("div");
        group.className = "cmp-source-group";
        const label = document.createElement("strong");
        const labels = key === "rec" ? ["RECFrame", "RECFrame"] : TOOLS_LABEL[key];
        label.textContent = lang === "en" ? labels[1] : labels[0];
        const ul = document.createElement("ul");
        CMP_SOURCES[key].forEach((s) => {
          const li = document.createElement("li");
          const a = document.createElement("a");
          a.href = s.url;
          a.target = "_blank";
          a.rel = "noopener";
          a.textContent = lang === "en" ? (s.labelEn || s.labelZh) : s.labelZh;
          li.appendChild(a);
          ul.appendChild(li);
        });
        group.append(label, ul);
        sourceList.appendChild(group);
      });
    }
    updateCompareScroll();
  }

  function updateCompareScroll() {
    const wrap = $("#compare .table-wrap");
    if (!wrap) return;
    const canScroll = wrap.scrollWidth - wrap.clientWidth > 2;
    wrap.classList.toggle("is-scrollable", canScroll);
    wrap.classList.toggle("at-end", !canScroll || wrap.scrollLeft >= wrap.scrollWidth - wrap.clientWidth - 2);
    wrap.classList.toggle("at-start", wrap.scrollLeft <= 2);
  }

  function initCompareDrag() {
    const wrap = $("#compare .table-wrap");
    if (!wrap) return;
    let down = false, dragged = false, startX = 0, startLeft = 0;
    wrap.addEventListener("pointerdown", (e) => {
      if (e.pointerType === "mouse" && e.button !== 0) return;
      if (wrap.scrollWidth <= wrap.clientWidth) return;
      down = true; dragged = false;
      startX = e.clientX; startLeft = wrap.scrollLeft;
    });
    window.addEventListener("pointermove", (e) => {
      if (!down) return;
      const dx = e.clientX - startX;
      if (!dragged && Math.abs(dx) < 5) return;
      dragged = true;
      wrap.classList.add("is-dragging");
      wrap.scrollLeft = startLeft - dx;
      e.preventDefault();
    }, { passive: false });
    const endDrag = () => {
      if (!down) return;
      down = false;
      wrap.classList.remove("is-dragging");
      updateCompareScroll();
    };
    window.addEventListener("pointerup", endDrag);
    window.addEventListener("pointercancel", endDrag);
    wrap.addEventListener("scroll", updateCompareScroll, { passive: true });
    window.addEventListener("resize", updateCompareScroll);
    updateCompareScroll();
  }

  // ---------- 版本与下载链接：集中用 APP_VERSION ----------
  function applyVersion() {
    $$(".js-download").forEach((a) => { a.href = EXE_URL; });
    const go = $("#dl-dialog-go");
    if (go) go.href = EXE_URL;
    const v = $("#release-version");
    if (v) v.textContent = "v" + APP_VERSION;
    $$(".release-chip .num").forEach((el) => { el.textContent = "v" + APP_VERSION; });
  }

  // ---------- 下载数：始终显示真实基线 + localStorage 缓存，避免 API 限流变空或 — ----------
  const DL_BASELINE = 75;
  const DL_CACHE_KEY = "recframe-dl-total-v2";

  function readDlCache() {
    try {
      const n = Number(localStorage.getItem(DL_CACHE_KEY));
      return Number.isFinite(n) && n >= DL_BASELINE ? n : DL_BASELINE;
    } catch (e) { return DL_BASELINE; }
  }

  function setDlText(n) {
    const text = n.toLocaleString("en-US");
    ["#dl-count", "#download-dl-count"].forEach((sel) => {
      const el = $(sel);
      if (el) el.textContent = text;
    });
  }

  function loadDownloadCount() {
    const base = readDlCache();
    setDlText(base);
    const sum = (rels) => (rels || []).flatMap((r) => r.assets || [])
      .filter((a) => /\.(exe|zip)$/i.test(a.name) && !/\.(sig|txt|json|md)$/i.test(a.name))
      .reduce((acc, a) => acc + (a.download_count || 0), 0);
    fetch("https://api.github.com/repos/" + REPO + "/releases?per_page=100", {
      cache: "no-store", headers: { Accept: "application/vnd.github+json" },
    }).then((r) => (r.ok ? r.json() : Promise.reject(new Error(String(r.status)))))
      .then((rels) => {
        if (!Array.isArray(rels)) return;
        const total = Math.max(sum(rels), base, DL_BASELINE);
        setDlText(total);
        try { localStorage.setItem(DL_CACHE_KEY, String(total)); } catch (e) {}
      })
      .catch(() => setDlText(base));
  }

  // 一键复制官方 SHA-256
  const copyHashBtn = $("#copy-hash");
  if (copyHashBtn) {
    copyHashBtn.addEventListener("click", async () => {
      const hash = copyHashBtn.dataset.hash || "";
      if (!hash) return;
      try {
        await navigator.clipboard.writeText(hash);
        const prev = copyHashBtn.textContent;
        copyHashBtn.textContent = lang === "en" ? "Copied" : "已复制";
        setTimeout(() => { copyHashBtn.textContent = prev; }, 1400);
      } catch (e) {}
    });
  }

  const rustBadge = $("#rust-badge");
  const rustDialog = $("#rust-dialog");
  bindModalEnhancements(rustDialog);
  if (rustBadge && rustDialog && typeof rustDialog.showModal === "function") {
    rustBadge.addEventListener("click", () => openModal(rustDialog));
  }

  // ---------- 下载后提示：不阻断浏览器直接下载 ----------
  const dlg = $("#dl-dialog");
  bindModalEnhancements(dlg);
  $$(".js-download").forEach((a) => {
    a.addEventListener("click", () => {
      if (!dlg || typeof dlg.showModal !== "function") return;
      setTimeout(() => openModal(dlg), 180);
    });
  });

  // ---------- 初始化 ----------
  try {
    const savedLang = localStorage.getItem("recframe-lang");
    if (savedLang === "en") lang = "en";
  } catch (e) {}
  saveLang(lang);
  applyVersion();
  renderCompare();
  initCompareDrag();
  equalizeMockHeights();
  initFeatureIndicator();
  initSmoothAccordions();
  fitGuideStage();
  syncHeaderOffset();
  loadDownloadCount();
  if (document.fonts && document.fonts.ready) {
    document.fonts.ready.then(() => {
      fitGuideStage();
      syncHeaderOffset();
      moveFeatureIndicator(false);
    });
  }

  const langBtn = $("#lang-toggle");
  if (langBtn) langBtn.addEventListener("click", () => {
    saveLang(lang === "en" ? "zh" : "en");
    renderFeature(activeTab);
    paintHero();
    paintGuide();
    paintLogMore();
    paintStylePickers();
    renderCompare();
    updateCompareScroll();
    equalizeMockHeights();
    moveFeatureIndicator(false);
    fitGuideStage();
    syncHeaderOffset();
  });

  let resizeTimer = 0;
  addEventListener("resize", () => {
    clearTimeout(resizeTimer);
    resizeTimer = setTimeout(() => {
      equalizeMockHeights();
      moveFeatureIndicator(false);
      fitGuideStage();
      syncHeaderOffset();
    }, 160);
  });
})();
