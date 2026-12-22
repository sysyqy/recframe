(() => {
  const root = document.documentElement;
  // 版本号集中在这里一处；HTML 里的下载链接是未加载 JS 前的兜底，同一版本。
  const APP_VERSION = "0.5.11";
  const REPO = "sysyqy/recframe";
  const ZIP_NAME = `RECFrame-v${APP_VERSION}-windows-x64.zip`;
  const EXE_NAME = `RECFrame-v${APP_VERSION}.exe`;
  const ZIP_URL = `https://github.com/${REPO}/releases/download/v${APP_VERSION}/${ZIP_NAME}`;
  const EXE_URL = `https://github.com/${REPO}/releases/download/v${APP_VERSION}/${EXE_NAME}`;

  // 内存实测数字集中在这一处；客户端拿到最终实测后只改这段。
  const MEMORY = {
  idle: { private: "4.34", ws: "19.76", settingsPrivate: "10.49", settingsWs: "31.29" },
  peak: { private: "81.52", ws: "104.20", profile: "录制峰值 · 1080p60 · 智能画质", codecZh: "H.264 硬编", codecEn: "H.264 hardware encoder" },
  stopped: { private: "10.05", ws: "6.38", settingsOpenPrivate: "17.51", settingsOpenWs: "57.32" },
  conditionZh: "RECFrame 内存主口径为私有内存（PrivateUsage / PrivateMemorySize64），2026-12-22 本机 Get-Process 实测，trim_memory=false：Windows 11 x64、Ryzen 9 5900HX / RTX 3060 Laptop、1920×1080@240Hz、125% 缩放、1080p60 H.264；4K / 8K 未实测。工作集（WorkingSet64）仅作参考；修剪会短暂降低工作集，不代表私有内存释放。停录 30 秒且设置窗关闭时私有 10.05 MB，未回落到空闲 4.34 MB；设置窗仍开时私有 17.51 MB。三次连续录制句柄 625→600→605，未随录制次数线性增长；关闭设置窗后私有内存仍高 5,709,824 B、句柄多 213 个（其中 151 个为一次性 EtwRegistration），该残留未解决，如实记录。",
  conditionEn: "RECFrame memory uses private memory (PrivateUsage / PrivateMemorySize64) as the primary metric, measured locally on 2026-12-22 with Get-Process and trim_memory=false: Windows 11 x64, Ryzen 9 5900HX / RTX 3060 Laptop, 1920×1080@240Hz, 125% scaling, 1080p60 H.264; 4K / 8K were not measured. Working set (WorkingSet64) is reference only; trimming can briefly lower it without releasing private memory. Thirty seconds after stop with Settings closed, private memory was 10.05 MB and had not returned to the idle 4.34 MB; with Settings still open it was 17.51 MB. Handles after three consecutive recordings were 625 → 600 → 605 and did not grow linearly. With Settings closed, private memory is still 5,709,824 B above baseline and handles are 213 higher (151 are one-time EtwRegistration handles); this retention is unresolved and reported as measured."
};
const MEM_DETAIL = {
  idle: {
    zh: `私有内存 ${MEMORY.idle.private} MB；工作集（参考）${MEMORY.idle.ws} MB。打开设置时私有 ${MEMORY.idle.settingsPrivate} MB、工作集 ${MEMORY.idle.settingsWs} MB。`,
    en: `Private memory ${MEMORY.idle.private} MB; working set (reference) ${MEMORY.idle.ws} MB. With Settings open: private ${MEMORY.idle.settingsPrivate} MB, working set ${MEMORY.idle.settingsWs} MB.`
  },
  peak: {
    zh: `${MEMORY.peak.profile} · 私有内存 ${MEMORY.peak.private} MB · ${MEMORY.peak.codecZh}；工作集 ${MEMORY.peak.ws} MB（参考）`,
    en: `${MEMORY.peak.profile} · private memory ${MEMORY.peak.private} MB · ${MEMORY.peak.codecEn}; working set ${MEMORY.peak.ws} MB (reference)`
  },
  stopped: {
    zh: `停录 30 秒且设置窗关闭：私有 ${MEMORY.stopped.private} MB、工作集 ${MEMORY.stopped.ws} MB（参考）；设置窗仍开：私有 ${MEMORY.stopped.settingsOpenPrivate} MB、工作集 ${MEMORY.stopped.settingsOpenWs} MB。私有内存未回落到空闲 ${MEMORY.idle.private} MB。`,
    en: `Thirty seconds after stop with Settings closed: private ${MEMORY.stopped.private} MB, working set ${MEMORY.stopped.ws} MB (reference); with Settings still open: private ${MEMORY.stopped.settingsOpenPrivate} MB, working set ${MEMORY.stopped.settingsOpenWs} MB. Private memory had not returned to the idle ${MEMORY.idle.private} MB.`
  }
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
      desc: "录制时屏幕四边亮起红框，右上角显示计时，暂停变成琥珀色，结束时向中间收拢。红框和时间码默认只给你看，不写进成片。",
      actions: [],
    },
    quality: {
      title: "默认组合已经够用，<br>想改也能细调",
      desc: "默认 H.264、智能画质。也能换 HEVC、720p 到 8K 预设、30 到 360 FPS 或固定码率；上限跟显示器刷新率和编码器能力走。",
      actions: [],
    },
    memory: {
      title: "私有内存为主口径，<br>停录后未全部归还",
      desc: "主口径取私有内存（PrivateUsage）；工作集只作参考。停录后修剪工作集会让工作集短暂更低，这不代表私有内存已经释放。",
      actions: [],
    },
    size: {
      title: "整个软件，<br>只有一个 exe",
      desc: "整个软件只有一个 RECFrame.exe，约 429 KB；用 Rust 编写，直接调用 Windows 原生接口，不打包浏览器内核，也不带运行库。",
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
          <button type="button" class="opt-chip" data-opt="burn">录入成片</button>
        </span>
      </div>
      <div class="f-sound-row">
        <div class="style-picker is-up" data-style-picker>
          <button type="button" class="style-picker-btn" aria-haspopup="listbox" aria-expanded="false"><span class="style-picker-value">柔和</span><svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m6 9 6 6 6-6"/></svg></button>
          <div class="style-picker-menu" role="listbox" hidden></div>
        </div>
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
        <span>当前组合</span>
        <strong id="q-summary-text">原生分辨率 · 60 FPS · H.264 · 智能画质</strong>
      </div>`,

    memory: `
      <div class="m-card">
        <div class="m-head"><span>内存占用</span><em id="m-phase">空闲</em></div>
        <div class="m-reading"><strong id="m-value"></strong><span>MB</span><small id="m-kind">私有内存 · 空闲启动</small></div>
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
          <button type="button" class="on" data-v="0">按一下</button><button type="button" data-v="500">0.5 秒</button><button type="button" data-v="1000">1 秒</button><button type="button" data-v="1500">1.5 秒</button>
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
          <em>429 KB</em>
        </div>
        <div class="s-facts">
          <div><span>开发语言</span><b>Rust</b></div>
          <div><span>界面与采集</span><b>Windows 原生接口</b></div>
          <div><span>安装与运行库</span><b>不需要</b></div>
        </div>
        <div class="s-foot">整个软件只有一个 RECFrame.exe，439,296 字节 · Apache-2.0</div>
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
      desc: "H.264 and smart quality by default. Switch to HEVC, 720p to 8K presets, 30 to 360 FPS, or a fixed bitrate; the limit follows your display and encoder.",
      actions: [],
    },
    memory: {
      title: "Private memory is the primary metric;<br>private memory is still returning",
      desc: "PrivateUsage is the primary memory metric; working set is reference only. After stop, trimming the working set can briefly lower it; that does not mean private memory has been released.",
      actions: [],
    },
    size: {
      title: "The whole app,<br>in one tiny exe",
      desc: "The whole app is one RECFrame.exe, about 429 KB. It is written in Rust and calls native Windows APIs directly, with no embedded browser or runtime.",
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
    "开始": "Start", "暂停": "Pause", "继续": "Resume", "结束": "Stop", "红框": "Frame", "时间码": "Timer", "录入成片": "Burn in",
    "帧率": "Frame rate", "分辨率": "Resolution", "编码": "Codec", "码率": "Bitrate", "原生分辨率": "Native resolution", "跟随屏幕": "Display refresh",
    "720p": "720p", "1080p": "1080p", "1440p": "1440p", "4K": "4K", "8K": "8K", "30": "30", "120": "120", "240": "240", "360": "360",
    "保持当前占用": "Holding current usage", "已暂停": "Paused", "停在托盘，不占着内存": "Parked in the tray",
    "智能画质": "Smart", "固定码率": "Fixed", "当前组合": "Current setup",
    "智能画质按画面内容分配码率，文字和细线优先保住，不写死每分钟体积。": "Smart quality spends bits where the picture needs them and protects text edges.",
    "固定码率可手动填，数值越高文件越大。": "Fixed bitrate is yours to enter; higher values make larger files.",
    "内存占用": "Memory", "内存状态": "Memory state", "空闲": "Idle", "空闲启动": "Idle", "录制中": "Recording", "停录后": "After stop",
    "私有内存 · 空闲启动": "Private memory · idle", "录制峰值": "Peak",
    "私有内存 · 录制峰值": "Private memory · peak", "私有内存 · 停录后": "Private memory · after stop",
    "开始演示": "Start demo", "结束演示": "Stop demo",
    "Windows 10 / 11 x64": "Windows 10 / 11 x64", "开发语言": "Language", "界面与采集": "UI & capture",
    "Windows 原生接口": "Native Windows APIs", "安装与运行库": "Installer / runtime", "不需要": "None needed",
    "整个软件只有一个 RECFrame.exe，439,296 字节 · Apache-2.0": "The whole app is one RECFrame.exe, 439,296 bytes · Apache-2.0",
    "开始 / 结束": "Start / Stop", "暂停 / 继续": "Pause / Resume", "停止键": "Stop key",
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
      heroLead: "简单的录屏软件，打开就能录，录完直接保存。",
      downloadFree: "免费下载", viewSource: "看源码", demoStop: "结束演示", demoPause: "暂停", demoResume: "继续", demoScene: "换个画面",
      styleLabel: "提示音风格",
      featTitle: "功能演示",
      tabFrame: "录制提示", tabQuality: "画质编码", tabMemory: "内存占用", tabSize: "小体积与 Rust", tabKeys: "热键与防误触",
      cmpTitle: "放在一起看",
      fnDate: "数据核对日期 2026-12-22。",
      fnDash: "未查到可靠公开资料时，表格写“官方未公开”；这不代表对方一定做不到。",
      fnMem: MEMORY.conditionZh,
      fnMethod: "内存口径：表格以私有内存为主；工作集仅作参考。RECFrame 为 2026-12-22 本机 Get-Process 实测，trim_memory=false；WCap 为本机同机 Process API 外部采样（非官方），两次测试本机产物均为 0 B、设置界面未能打开，成功录制稳态未验证，仅供参考。官方未公布运行内存时写“官方未公开”；第三方区间、系统内存需求和磁盘需求不写成录制私有内存、工作集或安装包体积。",
      fnSizeMethod: "安装包字节数于 2026-12-22 复核：GitHub Releases 使用 release 资产元数据；WCap 使用 wiki 托管 exe 的 HTTP HEAD Content-Length；未公布字节数时不填第三方估算。",
      visitUv: "访客", visitPv: "访问",
      macosSoon: "macOS · 开发中", linuxSoon: "Linux · 开发中",
      specSingleFile: "单文件，解压即用", specMemoryRelease: "录完释放编码器与纹理池", specPresets: "预设支持 8K / 360 FPS",
      specRedFrame: "四边红框，不进成片", specCodec: "硬编优先，软编兜底", specGpu: "核显 / 独显都能用",
      footerLegal: "© 2026 SYSYQY · Apache-2.0 · Windows 10 / 11 x64 · macOS / Linux 开发中",
      statsSrc: "下载次数来自 GitHub Releases 公开接口；访问量来自 Busuanzi 统计。",
      sourcesTitle: "数据来源与校对",
      dlBtn: "下载", dlExe: "下载 RECFrame.exe", sizeNote: '整个软件只有一个 RECFrame.exe，约 429 KB（439,296 字节，v0.5.11 发布资产）',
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
      rustDesc: "整个软件只有一个 RECFrame.exe，约 429 KB；双击运行，不需要安装器和额外运行库。",
      rustPoint1: "单文件约 429 KB，Apache-2.0 开源", rustPoint2: "停录后释放编码器与纹理池",
      footerFeedback: "反馈", footerPrivacy: "隐私", footerTag: "轻·快·好·省 录屏软件",
      dlLead: 'Windows 10 / 11 x64，下载后双击 <code>RECFrame.exe</code> 即可使用。macOS 与 Linux 正在开发中。',
      dlMeta: "免费，无广告，无需账号 · exe 约 429 KB · Apache-2.0",
    },
    en: {
      brandSub: "Screen recorder",
      heroTitle: 'RECFrame<span class="h1-accent-dot" aria-hidden="true"></span><br><span class="h1-soft">Light · Fast</span><br><span class="h1-soft">Good · Lean</span>',
      heroLead: "A simple recorder: open it, record, and save the video.",
      downloadFree: "Download free", viewSource: "Source code", demoStop: "Stop demo", demoPause: "Pause", demoResume: "Resume", demoScene: "Switch scene",
      styleLabel: "Cue style",
      featTitle: "Live demo",
      tabFrame: "Frame & cue", tabQuality: "Quality", tabMemory: "Memory", tabSize: "Size & Rust", tabKeys: "Hotkeys",
      cmpTitle: "Side by side",
      fnDate: "Data checked 2026-12-22.",
      fnDash: "When reliable public data was not found, the table says “not published officially”; this does not mean the capability is impossible.",
      fnMem: MEMORY.conditionEn,
      fnMethod: "Memory method: the table uses private memory as the primary metric; working set is reference only. RECFrame was measured locally on 2026-12-22 with Get-Process and trim_memory=false; WCap is local same-machine Process API sampling (unofficial). In both WCap runs the local artifact was 0 B and the Settings UI could not be opened, so steady-state memory after successful recording was not verified; it is reference only. When runtime memory is not published, it says “not published officially”; third-party ranges, system RAM and disk requirements are not written as recording private memory, working set, or installer size.",
      fnSizeMethod: "Installer bytes were checked on 2026-12-22: GitHub Releases use release-asset metadata; WCap uses HTTP HEAD Content-Length for the wiki-hosted exe; third-party estimates are not used when bytes are unpublished.",
      visitUv: "Visitors", visitPv: "Views",
      macosSoon: "macOS · Dev", linuxSoon: "Linux · Dev",
      specSingleFile: "Single file, run after extraction", specMemoryRelease: "Encoder and texture pool released after stop", specPresets: "Presets up to 8K / 360 FPS",
      specRedFrame: "Four-edge frame, out of the final video", specCodec: "Hardware encoder first, software fallback", specGpu: "Works with integrated or discrete GPU",
      footerLegal: "© 2026 SYSYQY · Apache-2.0 · Windows 10 / 11 x64 · macOS / Linux in development",
      statsSrc: "Downloads come from the public GitHub Releases API; visits are counted by Busuanzi.",
      sourcesTitle: "Data sources and proofreading",
      dlBtn: "Download", dlExe: "Download RECFrame.exe", sizeNote: 'The whole app is one RECFrame.exe, about 429 KB (439,296 bytes, v0.5.11 release asset)',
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
      rustBadge: "Rust", ossBadge: "Apache-2.0", rustTitle: "Native Rust, single file",
      rustDesc: "The whole app is one RECFrame.exe, about 429 KB. Double-click to run, with no installer and no extra runtime.",
      rustPoint1: "About 429 KB in one file, Apache-2.0", rustPoint2: "Encoder and texture pool released after stop",
      footerFeedback: "Feedback", footerPrivacy: "Privacy", footerTag: "Light, fast, refined screen recorder",
      dlLead: 'Windows 10 / 11 x64. Download and double-click <code>RECFrame.exe</code> to run. macOS and Linux are in development.',
      dlMeta: "Free, no ads, no account · ~429 KB exe · Apache-2.0",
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
      const kindEl = $("#m-kind", stage);
      const detailEl = $("#m-detail", stage);
      const toggleBtn = $("#m-toggle", stage);
      const steps = $$(".m-step", stage);
      let state = "idle";
      const COPY = {
        idle: {
          phase: ["空闲", "Idle"], value: MEMORY.idle.private,
          kind: ["私有内存 · 空闲启动", "Private memory · idle"],
          detail: [MEM_DETAIL.idle.zh, MEM_DETAIL.idle.en],
          step: "idle",
        },
        recording: {
          phase: ["录制中", "Recording"], value: MEMORY.peak.private,
          kind: ["私有内存 · 录制峰值", "Private memory · peak"],
          detail: [MEM_DETAIL.peak.zh, MEM_DETAIL.peak.en],
          step: "rec",
        },
        stopped: {
          phase: ["停录后", "After stop"], value: MEMORY.stopped.private,
          kind: ["私有内存 · 停录后", "Private memory · after stop"],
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
          if (m && strong) strong.innerHTML = `${m.private} <i>MB</i>`;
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
      dim: "安装包大小（exe）",
      cells: {
        rec: { note: "单文件 exe 439,296 字节（约 429 KiB）；zip 255,821 字节（约 250 KiB）；v0.5.11", noteEn: "Single exe: 439,296 bytes (~429 KiB); ZIP 255,821 bytes (~250 KiB); v0.5.11" },
        wing: { note: "Windows 内置系统组件，无独立安装包", noteEn: "Built into Windows; no separate installer" },
        wcap: { note: "x64 exe 67,072 字节（65.5 KiB）；arm64 68,096 字节", noteEn: "x64 exe 67,072 bytes (65.5 KiB); arm64 68,096 bytes" },
        obs: { note: "v33.0.3 x64 安装器 193,809,816 字节；另有便携 zip", noteEn: "v33.0.3 x64 installer 193,809,816 bytes; portable zip also available" },
        nvidia: { note: "官方未公布安装包字节；官方要求磁盘 600 MB", noteEn: "Installer bytes are not published officially; official disk requirement is 600 MB" },
      },
    },
    {
      dim: "运行内存",
      cells: {
        rec: {
          note: `私有内存：空闲 ${MEMORY.idle.private} / 峰值 ${MEMORY.peak.private} / 停录后 ${MEMORY.stopped.private} MB；工作集（参考）：${MEMORY.idle.ws} / ${MEMORY.peak.ws} / ${MEMORY.stopped.ws} MB；停录 30 秒设置窗仍开私有 ${MEMORY.stopped.settingsOpenPrivate} MB；2026-12-22 本机实测，trim_memory=false；关闭设置窗后私有仍高 5,709,824 B、句柄多 213（151 个一次性 EtwRegistration），残留未解决`,
          noteEn: `Private memory: idle ${MEMORY.idle.private}; peak ${MEMORY.peak.private}; after stop ${MEMORY.stopped.private} MB; working set (reference): ${MEMORY.idle.ws} / ${MEMORY.peak.ws} / ${MEMORY.stopped.ws} MB; 30 s after stop with Settings open private ${MEMORY.stopped.settingsOpenPrivate} MB; local test 2026-12-22, trim_memory=false; with Settings closed private is still 5,709,824 B high and handles are 213 higher (151 one-time EtwRegistration), retention unresolved`
        },
        wing: { note: "官方未公开运行内存；第三方区间未采用", noteEn: "Runtime memory is not published officially; third-party ranges were not used" },
        wcap: { note: "本机实测（非官方）：空闲 3.54 / 17.11；录制中峰值 87.52 / 77.21；停录 30 s 13.36 / 48.55 MiB（私有 / 工作集）", noteEn: "Local test (unofficial): idle 3.54 / 17.11; recording peak 87.52 / 77.21; 30 s after stop 13.36 / 48.55 MiB (private / working set)" },
        obs: { note: "官方未公开运行内存；第三方区间未采用", noteEn: "Runtime memory is not published officially; third-party ranges were not used" },
        nvidia: { note: "官方未公开运行占用；2 GB 是系统内存需求，不是录制工作集", noteEn: "Runtime usage is not published officially; 2 GB is a system memory requirement, not the recording working set" },
      },
    },
    {
      dim: "架构",
      cells: {
        rec: { note: "Rust；WGC + D3D11 + Media Foundation + WASAPI，硬编优先", noteEn: "Rust; WGC + D3D11 + Media Foundation + WASAPI, hardware encoding first" },
        wing: { note: "闭源 Windows 系统组件；实现语言官方未公开", noteEn: "Closed Windows system component; implementation language is not published officially" },
        wcap: { note: "C；Win32 + WGC + Media Foundation + WASAPI，D3D11/HLSL", noteEn: "C; Win32 + WGC + Media Foundation + WASAPI, D3D11/HLSL" },
        obs: { note: "C / C++；libobs、UI、插件分层", noteEn: "C / C++; libobs, UI and plugins are layered" },
        nvidia: { note: "NVIDIA 闭源专有；GPU 硬件加速录制，实现语言官方未公开", noteEn: "Closed NVIDIA proprietary; GPU hardware-accelerated recording; implementation language is not published officially" },
      },
    },
    {
      dim: "开录提示",
      cells: {
        rec: { note: "四边红框 + 计时，默认不进成片；提示音可关", noteEn: "Four-edge frame + timer, out of the final video by default; cue can be disabled" },
        wing: { note: "Win+G 控件条；官方页未列常驻指示边框", noteEn: "Win+G control bar; the official page does not list a persistent indicator border" },
        wcap: { note: "录制指示边框，设置中可关闭", noteEn: "Recording indicator border can be disabled in settings" },
        obs: { note: "主界面录制按钮切换；托盘红点/计时为论坛说明", noteEn: "The main interface switches the record button; tray dot/timer are forum-reported details" },
        nvidia: { note: "Alt+Z 浮窗查看 Record 状态；常驻指示样式官方未公开", noteEn: "Check Record status in the Alt+Z overlay; persistent indicator style is not published officially" },
      },
    },
    {
      dim: "画质细节",
      cells: {
        rec: { note: "H.264 / HEVC；智能画质或固定码率；8K 为预设上限，未实测", noteEn: "H.264 / HEVC; smart quality or fixed bitrate; 8K is a preset upper limit and was not measured" },
        wing: { note: "MP4 输出；编码器与码率官方未列", noteEn: "MP4 output; encoder and bitrate options are not listed officially" },
        wcap: { note: "H.264 / HEVC / AV1，HEVC/AV1 可 10-bit；AAC / FLAC", noteEn: "H.264 / HEVC / AV1, HEVC/AV1 can use 10-bit; AAC / FLAC audio" },
        obs: { note: "编码器与码率手动配置；x264 / Quick Sync / NVENC / AMD", noteEn: "Encoder and bitrate are configured manually; x264 / Quick Sync / NVENC / AMD" },
        nvidia: { note: "最高 8K HDR30 / 4K HDR120；RTX 40 系可录 AV1", noteEn: "Up to 8K HDR30 / 4K HDR120; RTX 40-series can record AV1" },
      },
    },
    {
      dim: "保存后",
      cells: {
        rec: { note: "MP4 命名 QY_年月日_时分秒；可复制视频/通知，均可关", noteEn: "MP4 named QY_date_time; video copy and notification can be disabled" },
        wing: { note: "MP4 存 视频\\Captures；文件名含应用名与时间", noteEn: "MP4 goes to Videos\\Captures; the file name includes app name and time" },
        wcap: { note: "MP4 到可选输出目录（默认 Videos）；录完可开文件夹", noteEn: "MP4 to a configurable output folder (default Videos); folder can open after stop" },
        obs: { note: "录制路径与文件名格式可配；官方 Overview 未列自动开文件夹", noteEn: "Recording path and file-name format are configurable; auto-open folder is not listed in the official Overview" },
        nvidia: { note: "保存位置可在浮窗设置改；App 图库管理", noteEn: "Save location is configurable in overlay settings; the App Gallery manages recordings" },
      },
    },
    {
      dim: "协议",
      cells: {
        rec: { note: "Apache-2.0；名称与图标为商标（NOTICE）", noteEn: "Apache-2.0; name and icon are trademarks (NOTICE)" },
        wing: { note: "闭源；随 Windows 许可条款，未见单独开源许可证", noteEn: "Closed; governed by Windows license terms; no separate open-source license was found" },
        wcap: { note: "Unlicense（公有领域贡献）", noteEn: "Unlicense (public-domain dedication)" },
        obs: { note: "GPL-2.0", noteEn: "GPL-2.0" },
        nvidia: { note: "闭源专有免费软件；未见公开源码", noteEn: "Free closed proprietary software; public source was not found" },
      },
    },
  ];
  const CMP_SOURCES = {
    rec: [
      { labelZh: "Releases 资产（v0.5.11 exe 字节数与下载量）", labelEn: "Releases asset (v0.5.11 exe bytes and downloads)", url: "https://api.github.com/repos/sysyqy/recframe/releases/latest" },
      { labelZh: "README.zh-CN.md（功能、保存命名、协议与测量条件）", labelEn: "README.zh-CN.md (features, save name, license and measurement conditions)", url: "https://github.com/sysyqy/recframe/blob/main/README.zh-CN.md" },
      { labelZh: "LICENSE（Apache-2.0）", labelEn: "LICENSE (Apache-2.0)", url: "https://github.com/sysyqy/recframe/blob/main/LICENSE" },
    ],
    wing: [
      { labelZh: "Microsoft Support：Xbox Game Bar 录制", labelEn: "Microsoft Support: Xbox Game Bar recording", url: "https://support.microsoft.com/zh-CN/accessibility/windows/use-a-screen-reader-to-record-your-screen-with-xbox-game-bar" },
      { labelZh: "Microsoft Store：Xbox Game Bar 为 Windows 系统组件", labelEn: "Microsoft Store: Xbox Game Bar is a Windows system component", url: "https://apps.microsoft.com/detail/9nzkpstsnw4p?hl=zh-CN&gl=SI" },
      { labelZh: "Microsoft Services Agreement：随 Windows 附带软件的许可条款", labelEn: "Microsoft Services Agreement: license terms for software included with Windows", url: "https://www.microsoft.com/en-us/servicesagreement/upcoming" },
    ],
    wcap: [
      { labelZh: "wcap-x64.exe（67,072 B；WCap 内存为本机同机 Process API 外部采样、非官方；两次测试产物 0 B、设置界面未打开，成功录制稳态未验证，仅供参考；句柄空闲 297、停录 30 s 600）", labelEn: "wcap-x64.exe (67,072 B; WCap memory is local same-machine Process API sampling, unofficial; both runs produced a 0 B artifact and Settings UI could not be opened, successful recording steady state was not verified, reference only; handles 297 idle, 600 at 30 s after stop)", url: "https://raw.githubusercontent.com/wiki/mmozeiko/wcap/wcap-x64.exe" },
      { labelZh: "wcap-arm64.exe（HTTP Content-Length 68,096 字节）", labelEn: "wcap-arm64.exe (HTTP Content-Length 68,096 bytes)", url: "https://raw.githubusercontent.com/wiki/mmozeiko/wcap/wcap-arm64.exe" },
      { labelZh: "GitHub 仓库（C 语言、Unlicense 元数据）", labelEn: "GitHub repository (C language, Unlicense metadata)", url: "https://api.github.com/repos/mmozeiko/wcap" },
      { labelZh: "README.md（采集、编码、指示边框、内存定性说明）", labelEn: "README.md (capture, encoder, indicator border, qualitative memory note)", url: "https://raw.githubusercontent.com/mmozeiko/wcap/master/README.md" },
      { labelZh: "LICENSE（Unlicense 原文）", labelEn: "LICENSE (Unlicense text)", url: "https://raw.githubusercontent.com/mmozeiko/wcap/master/LICENSE" },
      { labelZh: "wcap_config.h（输出目录、打开文件夹、指示边框配置）", labelEn: "wcap_config.h (output folder, open-folder and indicator-border settings)", url: "https://raw.githubusercontent.com/mmozeiko/wcap/master/wcap_config.h" },
      { labelZh: "wcap.c（文件名与停录后打开文件夹逻辑）", labelEn: "wcap.c (file name and post-stop folder behavior)", url: "https://raw.githubusercontent.com/mmozeiko/wcap/master/wcap.c" },
      { labelZh: "CHANGELOG.md（编码器、10-bit 与边框记录）", labelEn: "CHANGELOG.md (encoder, 10-bit and border history)", url: "https://raw.githubusercontent.com/mmozeiko/wcap/master/CHANGELOG.md" },
    ],
    obs: [
      { labelZh: "Releases 资产（v33.0.3 Windows 安装包字节数）", labelEn: "Releases asset (v33.0.3 Windows installer bytes)", url: "https://api.github.com/repos/obsproject/obs-studio/releases/latest" },
      { labelZh: "GitHub 仓库（GPL-2.0 元数据）", labelEn: "GitHub repository (GPL-2.0 metadata)", url: "https://api.github.com/repos/obsproject/obs-studio" },
      { labelZh: "GitHub Languages（C / C++ 占比）", labelEn: "GitHub Languages (C / C++ share)", url: "https://api.github.com/repos/obsproject/obs-studio/languages" },
      { labelZh: "OBS Studio Overview（录制路径、文件名格式、编码器）", labelEn: "OBS Studio Overview (recording path, file-name format, encoder)", url: "https://obsproject.com/wiki/OBS-Studio-Overview" },
      { labelZh: "OBS 开发指南（C/C++ 与 GPLv2）", labelEn: "OBS development guide (C/C++ and GPLv2)", url: "https://obsproject.com/wiki/Getting-Started-With-OBS-Studio-Development" },
      { labelZh: "OBS 官方论坛（托盘红点与计时为论坛二级说明）", labelEn: "OBS official forum (tray dot and timer are secondary forum notes)", url: "https://obsproject.com/forum/threads/111369/" },
    ],
    nvidia: [
      { labelZh: "NVIDIA ShadowPlay 官方页（8K HDR30 / 4K HDR120、AV1）", labelEn: "NVIDIA ShadowPlay official page (8K HDR30 / 4K HDR120, AV1)", url: "https://www.nvidia.com/en-us/geforce/geforce-experience/shadowplay/" },
      { labelZh: "NVIDIA FAQ（600 MB 磁盘、2 GB 系统内存、驱动要求）", labelEn: "NVIDIA FAQ (600 MB disk, 2 GB system memory, driver requirement)", url: "https://www.nvidia.com/en-us/geforce/geforce-experience/faq/" },
      { labelZh: "NVIDIA App Release Highlights（240 FPS、保存目录可配置、Gallery）", labelEn: "NVIDIA App Release Highlights (240 FPS, configurable save folder, Gallery)", url: "https://www.nvidia.com/en-me/software/nvidia-app/release-highlights/" },
      { labelZh: "NVIDIA App 功能页（Alt+Z / Alt+F9、保存位置与 Gallery）", labelEn: "NVIDIA App features page (Alt+Z / Alt+F9, save location and Gallery)", url: "https://www.nvidia.cn/geforce/news/gfecnt/202411/nvidia-app-download-and-features/" },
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
    $$(".js-download").forEach((a) => { a.href = ZIP_URL; });
    const exe = $("#download-exe");
    if (exe) exe.href = EXE_URL;
    const v = $("#release-version");
    if (v) v.textContent = "v" + APP_VERSION;
    $$(".release-chip .num").forEach((el) => { el.textContent = "v" + APP_VERSION; });
  }

  // ---------- 下载数与访问数：始终保留统计槽位；GitHub 用 10 分钟缓存，Busuanzi 失败用上次成功值或 “—” ----------
  const siteStats = { dl: "", uv: "", pv: "" };
  const BUSUANZI_KEY = "recframe-busuanzi-counts";

  function setStatText(id, value) {
    const el = $(id);
    if (el) el.textContent = value || "—";
  }

  function readBusuanziCache() {
    try {
      const raw = localStorage.getItem(BUSUANZI_KEY);
      if (!raw) return null;
      const j = JSON.parse(raw);
      const uv = /^\d+$/.test(String(j.uv || "")) ? String(j.uv) : "";
      const pv = /^\d+$/.test(String(j.pv || "")) ? String(j.pv) : "";
      return (uv || pv) ? { uv, pv } : null;
    } catch (e) { return null; }
  }

  function writeBusuanziCache() {
    if (!siteStats.uv && !siteStats.pv) return;
    try {
      localStorage.setItem(BUSUANZI_KEY, JSON.stringify({
        uv: siteStats.uv || "", pv: siteStats.pv || "", ts: Date.now(),
      }));
    } catch (e) {}
  }

  function refreshSiteStats() {
    // 三个槽位始终显示；外部统计不可用时保留上次值或显示 “—”，不再整项消失。
    const pairs = [
      ["stat-download", "download-stat-dl"],
      ["stat-uv", "download-stat-uv"],
      ["stat-pv", "download-stat-pv"],
    ];
    pairs.forEach(([heroId, dlId]) => {
      [heroId, dlId].forEach((id) => { const el = $("#" + id); if (el) el.hidden = false; });
    });
    ["stat-sep-1", "download-sep-1", "stat-sep-2", "download-sep-2"].forEach((id) => {
      const el = $("#" + id); if (el) el.hidden = false;
    });
    setStatText("#dl-count", siteStats.dl);
    setStatText("#download-dl-count", siteStats.dl);
    setStatText("#download-uv", siteStats.uv);
    setStatText("#download-pv", siteStats.pv);
    // 首屏两项由 Busuanzi 元素承载；缓存兜底时只在值变化时写入，避免 MutationObserver 自触发循环。
    const setIfChanged = (el, value) => { if (el && value && el.textContent !== value) el.textContent = value; };
    setIfChanged($("#busuanzi_value_site_uv"), siteStats.uv);
    setIfChanged($("#busuanzi_value_site_pv"), siteStats.pv);
  }

  function readBusuanziStats() {
    const uv = $("#busuanzi_value_site_uv");
    const pv = $("#busuanzi_value_site_pv");
    const num = (el) => {
      if (!el) return "";
      const n = parseInt((el.textContent || "").replace(/[^0-9]/g, ""), 10);
      return Number.isFinite(n) && n > 0 ? String(n) : "";
    };
    const nextUv = num(uv), nextPv = num(pv);
    let changed = false;
    if (nextUv && nextUv !== siteStats.uv) { siteStats.uv = nextUv; changed = true; }
    if (nextPv && nextPv !== siteStats.pv) { siteStats.pv = nextPv; changed = true; }
    if (changed) { writeBusuanziCache(); refreshSiteStats(); }
  }

  function observeBusuanzi() {
    const cached = readBusuanziCache();
    if (cached) {
      siteStats.uv = cached.uv;
      siteStats.pv = cached.pv;
    }
    refreshSiteStats();
    ["#busuanzi_value_site_uv", "#busuanzi_value_site_pv"].forEach((sel) => {
      const el = $(sel);
      if (!el) return;
      const obs = new MutationObserver(() => readBusuanziStats());
      obs.observe(el, { childList: true, characterData: true, subtree: true });
    });
    readBusuanziStats();
  }
  function loadDownloadCount() {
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
    const cached = readCache();
    if (cached && cached.value) {
      siteStats.dl = cached.value;
      refreshSiteStats();
    }
    const sum = (rels) => (rels || []).flatMap((r) => r.assets || [])
      .filter((a) => /\.(exe|zip)$/i.test(a.name) && !/\.(sig|txt|json|md)$/i.test(a.name))
      .reduce((sum, a) => sum + (a.download_count || 0), 0);
    fetch("https://api.github.com/repos/" + REPO + "/releases?per_page=100", {
      cache: "no-store", headers: { Accept: "application/vnd.github+json" },
    }).then((r) => (r.ok ? r.json() : Promise.reject(new Error(String(r.status)))))
      .then((rels) => {
        if (!Array.isArray(rels)) throw new Error("bad response");
        siteStats.dl = sum(rels).toLocaleString();
        writeCache(siteStats.dl, false);
        refreshSiteStats();
      })
      .catch(() => {
        if (cached && cached.value) { siteStats.dl = cached.value; refreshSiteStats(); }
        writeCache(cached && cached.value ? cached.value : null, true);
      });
    observeBusuanzi();
  }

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
