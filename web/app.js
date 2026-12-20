(() => {
  const root = document.documentElement;
  // 版本号集中在这里一处；HTML 里的下载链接是未加载 JS 前的兜底，同一版本。
  const APP_VERSION = "0.5.9";
  const REPO = "sysyqy/recframe";
  const ZIP_NAME = `RECFrame-v${APP_VERSION}-windows-x64.zip`;
  const EXE_NAME = `RECFrame-v${APP_VERSION}.exe`;
  const ZIP_URL = `https://github.com/${REPO}/releases/download/v${APP_VERSION}/${ZIP_NAME}`;
  const EXE_URL = `https://github.com/${REPO}/releases/download/v${APP_VERSION}/${EXE_NAME}`;

  // 内存实测数字集中在这一处；客户端拿到最终实测后只改这段。
  const MEMORY = {
    idle: { value: "10.6", private: "4.3", settingsOpen: "17.8", settingsPrivate: "4.9" },
    peak: { value: "78.8", private: "64.5", profile: "1080p60", codecZh: "H.264 智能画质", codecEn: "H.264 smart quality" },
    stopped: { value: "0.4" },
    conditionZh: "RECFrame 内存为 v0.5.9 本机实测：Windows 11 x64，Ryzen 9 5900HX / RTX 3060 Laptop，1920×1080@240Hz，125% 缩放；录制目标显示器 1，1080p60、H.264 智能画质；4K / 8K 未实测。竞品未公布公开运行内存实测数据。",
    conditionEn: "RECFrame memory is a local v0.5.9 measurement on Windows 11 x64 (Ryzen 9 5900HX / RTX 3060 Laptop, 1920×1080@240Hz, 125% scaling), monitor 1, 1080p60, H.264 smart quality; 4K / 8K were not measured. Competitors publish no public runtime working-set measurement.",
  };
  const MEM_DETAIL = {
    idle: {
      zh: `私有内存 ${MEMORY.idle.private} MB · 打开设置时工作集 ${MEMORY.idle.settingsOpen} MB（私有 ${MEMORY.idle.settingsPrivate} MB）`,
      en: `Private ${MEMORY.idle.private} MB · Settings open working set ${MEMORY.idle.settingsOpen} MB (private ${MEMORY.idle.settingsPrivate} MB)`,
    },
    peak: {
      zh: `${MEMORY.peak.profile} · 私有内存 ${MEMORY.peak.private} MB · ${MEMORY.peak.codecZh}`,
      en: `${MEMORY.peak.profile} · Private ${MEMORY.peak.private} MB · ${MEMORY.peak.codecEn}`,
    },
    stopped: {
      zh: `编码器已释放，工作集从 ${MEMORY.peak.value} MB 降到 ${MEMORY.stopped.value} MB`,
      en: `Encoder released; working set dropped from ${MEMORY.peak.value} MB to ${MEMORY.stopped.value} MB`,
    },
  };
  const MEM_NOTE = {
    zh: `空闲工作集 ${MEMORY.idle.value} MB（私有 ${MEMORY.idle.private} MB）；录制峰值 ${MEMORY.peak.value} MB（私有 ${MEMORY.peak.private} MB）；停录后 ${MEMORY.stopped.value} MB`,
    en: `Idle working set ${MEMORY.idle.value} MB (private ${MEMORY.idle.private} MB); recording peak ${MEMORY.peak.value} MB (private ${MEMORY.peak.private} MB); ${MEMORY.stopped.value} MB after stop`,
  };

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
      desc: "录制时屏幕四边亮起红框，右上角显示计时，暂停变成琥珀色，结束时向中间收拢。红框和时间码默认只给你看，不写进成片。",
      actions: [],
    },
    quality: {
      title: "默认组合已经够用，<br>想改也能细调",
      desc: "默认 H.264、智能画质。也能换 HEVC、4K、8K、更高帧率或固定码率；上限跟显示器刷新率和编码器能力走。",
      actions: [{ label: "恢复默认组合", act: "qualityReset" }],
    },
    memory: {
      title: "停录就回收，<br>空闲也不留着",
      desc: "固定纹理池，录制时内存不随时间长上去；停录就释放编码器并回收内存，设置窗口关掉也不留着。",
      actions: [],
    },
    size: {
      title: "整个软件，<br>只有一个 exe",
      desc: "用 Rust 编写，直接调用 Windows 原生接口，不打包浏览器内核，也不带运行库。单文件约 492 KB，解压双击就能用。",
      actions: [{ label: "看看怎么做到的", act: "rustInfo" }],
    },
    ui: {
      title: "误触停止，<br>按住再确认",
      desc: "启停和暂停能改成任意单键或组合键，保存前检查冲突。怕打游戏误触，就把停止键改成按住 0.5 到 2.0 秒。",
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
        <span class="f-opts">
          <button type="button" class="opt-chip is-on" data-opt="border">红框</button>
          <button type="button" class="opt-chip is-on" data-opt="bar">时间码</button>
          <button type="button" class="opt-chip" data-opt="burn">录入成片</button>
        </span>
      </div>
      <div class="f-sound-row">
        <span>提示音风格</span>
        <div class="style-picker is-up" data-style-picker>
          <button type="button" class="style-picker-btn" aria-haspopup="listbox" aria-expanded="false"><span class="style-picker-value">柔和</span><svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m6 9 6 6 6-6"/></svg></button>
          <div class="style-picker-menu" role="listbox" hidden></div>
        </div>
      </div>`,

    quality: `
      <div class="q-panel">
        <div class="q-row"><span>帧率</span><div class="seg" data-seg="fps">
          <button type="button" data-v="30">30</button><button type="button" class="on" data-v="60">60</button><button type="button" data-v="120">120</button><button type="button" data-v="240">240</button><button type="button" data-v="跟随屏幕">跟随屏幕</button>
        </div></div>
        <div class="q-row"><span>分辨率</span><div class="seg" data-seg="res">
          <button type="button" class="on" data-v="原生">原生</button><button type="button" data-v="1440p">1440p</button><button type="button" data-v="4K">4K</button><button type="button" data-v="8K">8K</button>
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
        <strong id="q-summary-text">原生 · 60 FPS · H.264 · 智能画质</strong>
      </div>`,

    memory: `
      <div class="m-card">
        <div class="m-head"><span>内存占用</span><em id="m-phase">空闲</em></div>
        <div class="m-reading"><strong id="m-value"></strong><span>MB</span><small id="m-kind">工作集 · 空闲启动</small></div>
        <div class="m-steps">
          <div class="m-step is-on" data-step="idle"><span>空闲启动</span><strong data-m-value><i>MB</i></strong></div>
          <div class="m-step" data-step="rec"><span>录制峰值</span><strong data-m-value><i>MB</i></strong></div>
          <div class="m-step" data-step="stop"><span>停录后</span><strong data-m-value><i>MB</i></strong></div>
        </div>
        <p class="m-detail" id="m-detail"></p>
        <div class="m-controls">
          <button type="button" class="tool-pill is-primary" id="m-toggle" aria-pressed="false">开始演示</button>
        </div>
      </div>`,

    ui: `
      <div class="k-card">
        <div class="k-line"><span>开始 / 结束</span><div class="k-keys" id="k-start"><kbd>F9</kbd></div></div>
        <div class="k-line"><span>暂停 / 继续</span><div class="k-keys"><kbd>Shift</kbd><i>+</i><kbd>F9</kbd></div></div>
        <div class="k-row"><span>停止键</span><div class="seg" data-seg="hold">
          <button type="button" class="on" data-v="0">按一下</button><button type="button" data-v="500">0.5 秒</button><button type="button" data-v="800">0.8 秒</button><button type="button" data-v="1000">1.0 秒</button><button type="button" data-v="1200">1.2 秒</button><button type="button" data-v="1500">1.5 秒</button><button type="button" data-v="2000">2.0 秒</button>
        </div></div>
        <div class="k-test">
          <button type="button" class="hold-btn" id="hold-btn"><i id="hold-fill"></i><span id="hold-label">按住试一下</span></button>
          <p id="hold-note"></p>
        </div>
      </div>`,

    size: `
      <div class="s-card">
        <div class="s-file">
          <span class="s-icon" aria-hidden="true"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8Z"/><path d="M14 2v6h6M9 15l-2 2 2 2M15 15l2 2-2 2M13 13l-2 6"/></svg></span>
          <div class="s-meta"><strong>RECFrame.exe</strong><span>Windows 10 / 11 x64</span></div>
          <em>492 KB</em>
        </div>
        <div class="s-facts">
          <div><span>开发语言</span><b>Rust</b></div>
          <div><span>界面与采集</span><b>Windows 原生接口</b></div>
          <div><span>安装与运行库</span><b>不需要</b></div>
        </div>
        <div class="s-foot">503,296 字节 · Apache-2.0</div>
      </div>`,
  };

  const FEATURES_EN = {
    frame: {
      title: "A red frame tells you<br>it is recording",
      desc: "When recording starts, the screen edges turn red and a timer sits top-right. Pause turns amber; ending collapses the frame inward. The frame and timer stay out of the final video by default.",
      actions: [],
    },
    quality: {
      title: "Sensible defaults,<br>still yours to tune",
      desc: "H.264 and smart quality by default. Switch to HEVC, 4K, 8K, higher frame rates or a fixed bitrate; the limit follows your display and encoder.",
      actions: [{ label: "Reset defaults", act: "qualityReset" }],
    },
    memory: {
      title: "Freed on stop,<br>not held while idle",
      desc: "A fixed texture pool keeps memory flat while recording. Stopping releases the encoder and working set; closing Settings releases UI resources too.",
      actions: [],
    },
    size: {
      title: "The whole app,<br>in one tiny exe",
      desc: "Written in Rust and calling native Windows APIs directly. No embedded browser, no runtime. A single 492 KB file that runs on double-click.",
      actions: [{ label: "See how it is built", act: "rustInfo" }],
    },
    ui: {
      title: "Guard against stray stops<br>with a hold to confirm",
      desc: "Start, pause and stop accept any key combination. Hold the stop key for 0.5 to 2.0 seconds; repeat presses are debounced so holding or mashing the key fires once.",
      actions: [{ label: "Try another hotkey", act: "hotkeyCycle" }],
    },
  };

  // 英文模式下，演示控件里写死的中文短语按文本节点替换成英文。
  const MOCK_EN = {
    "开始": "Start", "暂停": "Pause", "继续": "Resume", "结束": "Stop", "红框": "Frame", "时间码": "Timer", "录入成片": "Burn in",
    "红框和时间码都关了，只剩计时在后台走。": "Frame and timer are both off; the timer still runs in the background.",
    "红框和时间码会写进视频；采集就绪的一刻重播展开动画，开头录得到。": "Frame and timer are burned into the video; the unfold animation replays once capture is ready.",
    "帧率": "Frame rate", "分辨率": "Resolution", "编码": "Codec", "码率": "Bitrate", "原生": "Native", "跟随屏幕": "Display rate",
    "保持当前占用": "Holding current usage", "已暂停": "Paused", "停在托盘，不占着内存": "Parked in the tray",
    "智能画质": "Smart", "固定码率": "Fixed", "当前组合": "Current setup",
    "智能画质按画面内容分配码率，文字和细线优先保住，不写死每分钟体积。": "Smart quality spends bits where the picture needs them and protects text edges.",
    "固定码率可手动填，数值越高文件越大。": "Fixed bitrate is yours to enter; higher values make larger files.",
    "内存占用": "Memory", "内存状态": "Memory state", "空闲": "Idle", "空闲启动": "Idle", "录制中": "Recording", "停录后": "After stop",
    "工作集 · 空闲启动": "Working set · idle", "录制峰值": "Peak", "停录后": "After stop",
    "工作集 · 录制峰值": "Working set · peak",
    "工作集 · 停录后剩余": "Working set · remaining after stop", "已回收": "After stop",
    "开始演示": "Start demo", "结束演示": "Stop demo",
    "Windows 10 / 11 x64": "Windows 10 / 11 x64", "开发语言": "Language", "界面与采集": "UI & capture",
    "Windows 原生接口": "Native Windows APIs", "安装与运行库": "Installer / runtime", "不需要": "None needed",
    "503,296 字节 · Apache-2.0": "503,296 bytes · Apache-2.0",
    "开始 / 结束": "Start / Stop", "暂停 / 继续": "Pause / Resume", "停止键": "Stop key",
    "按一下": "Tap", "按住试一下": "Hold to test",
    "已停止录制": "Recording stopped", "松早了，再按住": "Released early, hold again", "继续按住…": "Keep holding…",
    "进度走满，触发停止并播放结束提示音。再按一次可以重试。": "Threshold reached, stop fires and plays the stop cue. Press again to retry.",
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
      brandSub: "录屏软件",
      heroTitle: 'RECFrame<span class="h1-accent-dot" aria-hidden="true"></span><br><span class="h1-soft">轻·快·好·省</span>',
      heroLead: "简单的录屏软件",
      downloadFree: "免费下载", viewSource: "看源码", demoStop: "结束演示", demoPause: "暂停", demoResume: "继续", demoScene: "换个画面",
      styleLabel: "提示音风格",
      featTitle: "功能演示",
      tabFrame: "录制提示", tabQuality: "画质编码", tabMemory: "内存占用", tabSize: "小体积与 Rust", tabKeys: "热键与防误触",
      cmpTitle: "放在一起看",
      fnDate: "数据核对日期 2026-12-21。",
      fnDash: "“—”表示未查到可靠公开资料，不代表对方一定做不到。",
      fnMem: MEMORY.conditionZh,
      visitUv: "访客", visitPv: "访问",
      statsSrc: "下载次数来自 GitHub Releases 公开接口；访问量来自 Busuanzi 统计。",
      sourcesTitle: "数据来源",
      dlBtn: "下载", dlExe: "只要 exe", sizeNote: '单文件 exe：约 492 KB（503,296 字节，v0.5.9 本机构建实测）',
      thanksTitle: "谢谢提意见的人", footerTag: "轻·快·好·省 录屏软件。",
      navFeat: "特性", navQuick: "快速入门", navCmp: "对比", navDl: "下载", navLog: "更新", navFaq: "问答",
      kickQuick: "快速入门", quickTitle: "三步开始录制", quickLead: "下载即用，不需要安装，也不用注册账号。",
      quick1T: "下载并运行", quick1D: '下载压缩包并解压，双击 <code>RECFrame.exe</code>。程序会常驻系统托盘。',
      quick2T: "按热键录制", quick2D: '按 <kbd>PrtSc</kbd> 开始录制，屏幕上会出现红框和计时；再按一次结束，按 <kbd>Shift</kbd> + <kbd>PrtSc</kbd> 暂停或继续。',
      quick3T: "保存并发送", quick3D: '录制结束后保存视频，并把视频文件复制到剪贴板；在聊天窗口按 <kbd>Ctrl</kbd> + <kbd>V</kbd> 即可发送。',
      guidePrev: "上一步", guideNext: "下一步",
      guideS1ToastT: "已启动", guideS1ToastD: '按 <kbd>PrtSc</kbd> 开始或结束录制', guideS1Tray: "系统托盘",
      sceneCode: "代码录屏", gCodeComment: "// 红框和计时只提示，不进成片",
      guideS3Saved: "视频已保存", guideS3File: "录制结束自动保存", guideS3Copy: "视频文件已复制", guideS3Paste: '聊天窗口 <kbd>Ctrl</kbd> + <kbd>V</kbd> 发送',
      kickFeat: "功能演示", kickCmp: "对比", kickDl: "下载", kickLog: "更新", hLog: "最近更新", kickRoad: "路线图", hRoad: "接下来做什么",
      kickFaq: "问答", hFaq: "你可能想问",
      repo: "GitHub 仓库", dlCount: "已下载", times: "次",
      rustBadge: "Rust 原生单文件", ossBadge: "Apache-2.0 开源", rustTitle: "Rust 原生单文件",
      rustDesc: "整个录屏软件就是一个 RECFrame.exe，双击运行，不需要安装器和额外运行库。",
      rustPoint1: "单文件约 492 KB，Apache-2.0 开源", rustPoint2: "停录后释放编码器并回收内存",
      footerFeedback: "反馈", footerPrivacy: "隐私", footerTag: "轻·快·好·省 录屏软件",
      dlLead: 'Windows 10 / 11 x64，下载后双击 <code>RECFrame.exe</code> 即可使用。macOS 与 Linux 正在开发中。',
      dlMeta: "免费，无广告，无需账号 · exe 约 492 KB · Apache-2.0",
    },
    en: {
      brandSub: "Screen recorder",
      heroTitle: 'RECFrame<span class="h1-accent-dot" aria-hidden="true"></span><br><span class="h1-soft">Light · Fast</span><br><span class="h1-soft">Good · Lean</span>',
      heroLead: "A simple screen recorder.",
      downloadFree: "Download free", viewSource: "Source code", demoStop: "Stop demo", demoPause: "Pause", demoResume: "Resume", demoScene: "Switch scene",
      styleLabel: "Cue style",
      featTitle: "Live demo",
      tabFrame: "Frame & cue", tabQuality: "Quality", tabMemory: "Memory", tabSize: "Size & Rust", tabKeys: "Hotkeys",
      cmpTitle: "Side by side",
      fnDate: "Data checked 2026-12-21.",
      fnDash: "A dash means no reliable public data was found, not that it is impossible.",
      fnMem: MEMORY.conditionEn,
      visitUv: "Visitors", visitPv: "Views",
      statsSrc: "Downloads come from the public GitHub Releases API; visits are counted by Busuanzi.",
      sourcesTitle: "Data sources",
      dlBtn: "Download", dlExe: "EXE only", sizeNote: 'Single exe: ~492 KB (503,296 bytes, measured on the local v0.5.9 build)',
      thanksTitle: "Thanks to everyone who spoke up", footerTag: "Light, fast, refined screen recorder.",
      navFeat: "Features", navQuick: "Quick start", navCmp: "Compare", navDl: "Download", navLog: "Changelog", navFaq: "FAQ",
      kickQuick: "Quick start", quickTitle: "Start recording in three steps", quickLead: "Download and run. No installer, no account.",
      quick1T: "Download and run", quick1D: 'Download the ZIP and extract it, then double-click <code>RECFrame.exe</code>. It stays in the system tray.',
      quick2T: "Press the hotkey", quick2D: 'Press <kbd>PrtSc</kbd> to start recording; a red frame and timer appear. Press again to stop, or <kbd>Shift</kbd> + <kbd>PrtSc</kbd> to pause and resume.',
      quick3T: "Save and send", quick3D: 'The video is saved when recording ends and the video file is copied to the clipboard. Press <kbd>Ctrl</kbd> + <kbd>V</kbd> in a chat window to send it.',
      guidePrev: "Previous", guideNext: "Next",
      guideS1ToastT: "Started", guideS1ToastD: 'Press <kbd>PrtSc</kbd> to start or stop', guideS1Tray: "System tray",
      sceneCode: "Code capture", gCodeComment: "// Frame and timer are display-only",
      guideS3Saved: "Video saved", guideS3File: "Saved when recording stops", guideS3Copy: "Video file copied", guideS3Paste: '<kbd>Ctrl</kbd> + <kbd>V</kbd> in chat to send',
      kickFeat: "Live demo", kickCmp: "Compare", kickDl: "Download", kickLog: "Changelog", hLog: "Recent changes", kickRoad: "Roadmap", hRoad: "What comes next",
      kickFaq: "FAQ", hFaq: "Questions you may have",
      repo: "GitHub repository", dlCount: "Downloads", times: "",
      rustBadge: "Native Rust, single file", ossBadge: "Apache-2.0 open source", rustTitle: "Native Rust, single file",
      rustDesc: "The whole recorder is one RECFrame.exe. Double-click to run, with no installer and no extra runtime.",
      rustPoint1: "About 492 KB in one file, Apache-2.0", rustPoint2: "Encoder released and memory trimmed after recording",
      footerFeedback: "Feedback", footerPrivacy: "Privacy", footerTag: "Light, fast, refined screen recorder",
      dlLead: 'Windows 10 / 11 x64. Download and double-click <code>RECFrame.exe</code> to run. macOS and Linux are in development.',
      dlMeta: "Free, no ads, no account · ~492 KB exe · Apache-2.0",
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

  function renderFeature(tab) {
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
      let state = "idle";
      let secs = 0;
      const paint = () => {
        const live = state === "recording";
        screen.classList.toggle("is-live", live);
        screen.classList.remove("is-paused");
        label.textContent = live ? "REC" : "STBY";
        time.textContent = live ? `${pad(Math.floor(secs / 60))}:${pad(secs % 60)}` : "--:--";
        if (toggleBtn) {
          toggleBtn.textContent = live ? L("结束演示", "Stop demo") : L("开始演示", "Start demo");
          toggleBtn.setAttribute("aria-pressed", String(live));
        }
      };
      const timer = setInterval(() => { if (state === "recording") { secs += 1; paint(); } }, 1000);
      cleanups.push(() => clearInterval(timer));
      if (toggleBtn) toggleBtn.addEventListener("click", () => {
        if (state === "recording") { state = "idle"; secs = 0; playCue("stop"); }
        else { state = "recording"; secs = 0; playCue("start"); }
        paint();
      });
      const updateOpts = () => {
        const burn = $('[data-opt="burn"]', stage).classList.contains("is-on");
        const hasBorder = $('[data-opt="border"]', stage).classList.contains("is-on");
        const hasBar = $('[data-opt="bar"]', stage).classList.contains("is-on");
        screen.classList.toggle("no-border", !hasBorder);
        screen.classList.toggle("no-bar", !hasBar);
        screen.classList.toggle("is-burn", burn);
      };
      $$(".opt-chip", stage).forEach((chip) => chip.addEventListener("click", () => {
        chip.classList.toggle("is-on");
        updateOpts();
      }));
      paint();
      updateOpts();
    }

    if (tab === "quality") {
      const state = { fps: "60", res: "原生", codec: "H.264", rate: "智能画质" };
      const summary = $("#q-summary-text", stage);
      const paint = () => {
        summary.textContent = `${state.res} · ${state.fps === "跟随屏幕" ? L("跟随屏幕", "Display rate") : state.fps + " FPS"} · ${state.codec} · ${state.rate === "智能画质" ? L("智能画质", "Smart") : L("固定码率", "Fixed")}`;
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
        const defaults = { fps: "60", res: "原生", codec: "H.264", rate: "智能画质" };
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
      const phaseEl = $("#m-phase", stage);
      const valueEl = $("#m-value", stage);
      const kindEl = $("#m-kind", stage);
      const detailEl = $("#m-detail", stage);
      const toggleBtn = $("#m-toggle", stage);
      const steps = $$(".m-step", stage);
      let state = "idle";
      const COPY = {
        idle: {
          phase: ["空闲", "Idle"], value: MEMORY.idle.value,
          kind: ["工作集 · 空闲启动", "Working set · idle"],
          detail: [MEM_DETAIL.idle.zh, MEM_DETAIL.idle.en],
          step: "idle",
        },
        recording: {
          phase: ["录制中", "Recording"], value: MEMORY.peak.value,
          kind: ["工作集 · 录制峰值", "Working set · peak"],
          detail: [MEM_DETAIL.peak.zh, MEM_DETAIL.peak.en],
          step: "rec",
        },
        stopped: {
          phase: ["停录后", "After stop"], value: MEMORY.stopped.value,
          kind: ["工作集 · 停录后剩余", "Working set · remaining after stop"],
          detail: [MEM_DETAIL.stopped.zh, MEM_DETAIL.stopped.en],
          step: "stop",
        },
      };
      const paint = () => {
        const c = COPY[state];
        const live = state === "recording";
        phaseEl.textContent = L(c.phase[0], c.phase[1]);
        valueEl.textContent = c.value;
        kindEl.textContent = L(c.kind[0], c.kind[1]);
        detailEl.textContent = L(c.detail[0], c.detail[1]);
        const memByStep = { idle: MEMORY.idle, rec: MEMORY.peak, stop: MEMORY.stopped };
        steps.forEach((el) => {
          const m = memByStep[el.dataset.step];
          const strong = $("strong", el);
          if (m && strong) strong.innerHTML = `${m.value} <i>MB</i>`;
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

    if (tab === "size") {
      mockHooks.rustInfo = () => {
        const d = $("#rust-dialog");
        if (d && typeof d.showModal === "function" && !d.open) d.showModal();
      };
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
  const TOOLS = [
    { key: "rec", hl: true },
    { key: "wing" },
    { key: "wcap" },
    { key: "obs" },
  ];
  const TOOLS_LABEL = {
    wing: "Windows 录制",
    wcap: "WCap",
    obs: "OBS Studio",
  };
  const CMP_ROWS = [
    {
      dim: "安装包大小",
      cells: {
        rec:  { st: "yes", note: "exe 503,296 字节（约 492 KB）；zip 292,581 字节（约 286 KB），v0.5.9 Windows x64" },
        wing: { st: "partial", note: "Windows 内置组件，无独立安装包" },
        wcap: { st: "dash", note: "—" },
        obs:  { st: "partial", note: "安装包 193,809,816 字节（约 184.9 MiB），v33.0.3 Windows x64" },
      },
    },
    {
      dim: "运行内存", ref: 3,
      cells: {
        rec:  { st: "yes", note: MEM_NOTE.zh, noteEn: MEM_NOTE.en },
        wing: { st: "dash", note: "—" },
        wcap: { st: "dash", note: "—" },
        obs:  { st: "dash", note: "—" },
      },
    },
    {
      dim: "开录提示",
      cells: {
        rec:  { st: "yes", note: "四边红框 + 右上计时，默认不进成片" },
        wing: { st: "partial", note: "Win+G 控件条与计时器显示录制状态" },
        wcap: { st: "partial", note: "录制指示边框，可在设置中关闭" },
        obs:  { st: "dash", note: "—" },
      },
    },
    {
      dim: "启停方式",
      cells: {
        rec:  { st: "yes", note: "任意单键或组合键启停，保存前查冲突" },
        wing: { st: "partial", note: "Win+Alt+R 快捷键，或 Win+G 面板点录制" },
        wcap: { st: "yes", note: "Ctrl+PrintScreen 等组合键启停，同组合键停止" },
        obs:  { st: "partial", note: "先建场景、选来源，再开始录制；热键可在设置中配置" },
      },
    },
    {
      dim: "画质细节",
      cells: {
        rec:  { st: "yes", note: "预设最高 4320p（8K）；H.264 / HEVC；智能画质或固定码率（4K / 8K 未实测）" },
        wing: { st: "partial", note: "MP4 输出；官方文档未列编码器与码率选项" },
        wcap: { st: "partial", note: "H.264 / HEVC / AV1（HEVC / AV1 可 10-bit），AAC / FLAC；可限分辨率与帧率" },
        obs:  { st: "partial", note: "编码器与码率手动配置；可选 x264 / Quick Sync / NVENC / AMD VCE" },
      },
    },
    {
      dim: "保存后",
      cells: {
        rec:  { st: "yes", note: "可通知、可复制视频，通知默认关闭" },
        wing: { st: "partial", note: "MP4 保存到 视频\\Captures 文件夹" },
        wcap: { st: "partial", note: "MP4 保存到可选输出目录；可设置录制后打开视频文件夹" },
        obs:  { st: "partial", note: "文件保存到设定的录制路径；文件名格式可配置" },
      },
    },
    {
      dim: "协议",
      cells: {
        rec:  { st: "yes", note: "Apache-2.0" },
        wing: { st: "no", note: "闭源（Windows 系统组件）" },
        wcap: { st: "yes", note: "Unlicense（公有领域贡献）" },
        obs:  { st: "yes", note: "GPL-2.0" },
      },
    },
  ];
  const CMP_SOURCES = {
    rec: [
      { label: "README.zh-CN.md（体积、内存实测与测试条件）", url: "https://github.com/sysyqy/recframe/blob/main/README.zh-CN.md" },
      { label: "Releases 资产（exe / zip 字节数）", url: "https://api.github.com/repos/sysyqy/recframe/releases/latest" },
      { label: "LICENSE（Apache-2.0）", url: "https://github.com/sysyqy/recframe/blob/main/LICENSE" },
    ],
    wing: [
      { label: "Microsoft Support：Xbox Game Bar 录制", url: "https://support.microsoft.com/zh-CN/accessibility/windows/use-a-screen-reader-to-record-your-screen-with-xbox-game-bar" },
    ],
    wcap: [
      { label: "LICENSE（Unlicense 原文）", url: "https://raw.githubusercontent.com/mmozeiko/wcap/master/LICENSE" },
      { label: "README.md（快捷键、编码、指示边框、输出目录）", url: "https://raw.githubusercontent.com/mmozeiko/wcap/master/README.md" },
    ],
    obs: [
      { label: "Releases 资产（Windows 安装包字节数）", url: "https://api.github.com/repos/obsproject/obs-studio/releases/latest" },
      { label: "仓库 LICENSE（GPL-2.0）", url: "https://api.github.com/repos/obsproject/obs-studio" },
      { label: "OBS Studio Overview（场景、来源、输出、编码器、热键）", url: "https://obsproject.com/uk/wiki/obs-studio-overview" },
    ],
  };
  const tr = (zh) => (lang === "en" && TEXT_EN[zh]) ? TEXT_EN[zh] : zh;

  function cmpCellHtml(cell, hl) {
    if (!cell) return "<td></td>";
    const note = lang === "en" ? (cell.noteEn || tr(cell.note)) : cell.note;
    if (cell.st === "dash") return `<td class="cmp-empty"><a class="cmp-empty-ref" href="#cmp-fn-2">—</a></td>`;
    if (hl) return `<td class="hl"><span class="yes">${note}</span></td>`;
    const cls = cell.st === "no" ? ' class="cmp-lose"' : ' class="cmp-note"';
    return `<td><span${cls}>${note}</span></td>`;
  }

  function renderCompare() {
    const table = $("#cmp-table");
    if (!table) return;

    let head = "<thead><tr><th>" + tr("项目") + "</th>";
    TOOLS.forEach((t) => {
      const label = t.hl ? "RECFrame" : tr(TOOLS_LABEL[t.key]);
      head += `<th${t.hl ? ' class="hl"' : ' class="tool-head"'}>${label}</th>`;
    });
    head += "</tr></thead>";

    let body = "<tbody>";
    CMP_ROWS.forEach((row) => {
      const ref = row.ref ? `<sup class="cmp-ref"><a href="#cmp-fn-${row.ref}">${row.ref}</a></sup>` : "";
      body += `<tr data-dim="${row.dim}"><td>${tr(row.dim)}${ref}</td>`;
      TOOLS.forEach((t) => { body += cmpCellHtml(row.cells[t.key], t.hl); });
      body += "</tr>";
    });
    body += "</tbody>";
    table.innerHTML = head + body;

    const cmpH2 = $("#compare h2");
    if (cmpH2) cmpH2.innerHTML = `${tr("放在一起看")}<sup class="cmp-refs"><a href="#cmp-fn-1">1</a><a href="#cmp-fn-2">2</a><a href="#cmp-fn-3">3</a></sup>`;

    const sourceList = $("#cmp-source-list");
    if (sourceList) {
      sourceList.innerHTML = "";
      Object.keys(CMP_SOURCES).forEach((key) => {
        const group = document.createElement("div");
        group.className = "cmp-source-group";
        const label = document.createElement("strong");
        label.textContent = key === "rec" ? "RECFrame" : tr(TOOLS_LABEL[key]);
        const ul = document.createElement("ul");
        CMP_SOURCES[key].forEach((s) => {
          const li = document.createElement("li");
          const a = document.createElement("a");
          a.href = s.url;
          a.target = "_blank";
          a.rel = "noopener";
          a.textContent = s.label;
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
    $$(".js-download").forEach((a) => { a.href = ZIP_URL; });
    const exe = $("#download-exe");
    if (exe) exe.href = EXE_URL;
    const v = $("#release-version");
    if (v) v.textContent = "v" + APP_VERSION;
    $$(".release-chip .num").forEach((el) => { el.textContent = "v" + APP_VERSION; });
  }

  // ---------- 下载数：页面加载取一次；sessionStorage 缓存 10 分钟，失败保留旧值 ----------
  function loadDownloadCount() {
    const el = $("#dl-count");
    const footer = $("#footer-dl-count");
    if (!el && !footer) return;
    const KEY = "recframe-dl-count";
    const TTL = 10 * 60 * 1000;
    const readCache = () => {
      try {
        const raw = sessionStorage.getItem(KEY);
        if (!raw) return null;
        const j = JSON.parse(raw);
        return Date.now() - Number(j.ts || 0) < TTL ? j : null;
      } catch (e) { return null; }
    };
    const writeCache = (v, failed = false) => {
      try { sessionStorage.setItem(KEY, JSON.stringify({ ts: Date.now(), value: v, failed })); } catch (e) {}
    };
    const setCount = (v) => { if (el) el.textContent = v; if (footer) footer.textContent = v; };
    const cached = readCache();
    if (cached) { if (cached.value) setCount(cached.value); return; }
    const sum = (rels) => (rels || []).flatMap((r) => r.assets || [])
      .filter((a) => /\.(exe|zip)$/i.test(a.name) && !/\.(sig|txt|json|md)$/i.test(a.name))
      .reduce((s, a) => s + (a.download_count || 0), 0);
    fetch("https://api.github.com/repos/" + REPO + "/releases?per_page=100", {
      cache: "no-store", headers: { Accept: "application/vnd.github+json" },
    }).then((r) => (r.ok ? r.json() : Promise.reject(new Error(String(r.status)))))
      .then((rels) => {
        if (!Array.isArray(rels)) throw new Error("bad response");
        const v = sum(rels).toLocaleString();
        setCount(v);
        writeCache(v, false);
      })
      .catch(() => {
        if (cached && cached.value) setCount(cached.value);
        writeCache(cached && cached.value ? cached.value : null, true);
      });
  }

  // ---------- Rust 原生单文件：点击展开详情 ----------
  const rustBadge = $("#rust-badge");
  const rustDialog = $("#rust-dialog");
  if (rustBadge && rustDialog && typeof rustDialog.showModal === "function") {
    rustBadge.addEventListener("click", () => rustDialog.showModal());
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
  initCompareDrag();
  equalizeMockHeights();
  fitGuideStage();
  syncHeaderOffset();
  loadDownloadCount();
  if (document.fonts && document.fonts.ready) document.fonts.ready.then(() => { fitGuideStage(); syncHeaderOffset(); });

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
    fitGuideStage();
    syncHeaderOffset();
  });

  let resizeTimer = 0;
  addEventListener("resize", () => {
    clearTimeout(resizeTimer);
    resizeTimer = setTimeout(() => { equalizeMockHeights(); fitGuideStage(); syncHeaderOffset(); }, 160);
  });
})();
