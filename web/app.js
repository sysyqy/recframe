// RECFrame 官网交互脚本：主题切换、语言切换、默认亮红框演示台、同源提示音试听与直接下载提示。

(function () {
  "use strict";

  const root = document.documentElement;
  const mediaDark = window.matchMedia("(prefers-color-scheme: dark)");

  // ---- 主题 ----
  const themeBtn = document.getElementById("theme-toggle");
  function themeLabel(mode) {
    const en = root.lang === "en";
    if (mode === "light") return en ? "Light" : "浅色";
    if (mode === "dark") return en ? "Dark" : "深色";
    return en ? "Auto" : "自动";
  }
  function applyTheme(mode) {
    const dark = mode === "dark" || (mode === "auto" && mediaDark.matches);
    root.dataset.themeMode = mode;
    root.dataset.theme = dark ? "dark" : "light";
    if (themeBtn) themeBtn.textContent = themeLabel(mode);
    try { localStorage.setItem("rf-theme", mode); } catch (_) {}
  }
  applyTheme(root.dataset.themeMode || "auto");
  if (themeBtn) {
    themeBtn.addEventListener("click", () => {
      const order = ["auto", "light", "dark"];
      const cur = root.dataset.themeMode || "auto";
      applyTheme(order[(order.indexOf(cur) + 1) % order.length]);
    });
  }
  if (mediaDark.addEventListener) {
    mediaDark.addEventListener("change", () => {
      if ((root.dataset.themeMode || "auto") === "auto") applyTheme("auto");
    });
  }

  // ---- 语言 ----
  const langBtn = document.getElementById("lang-toggle");
  const zhCache = new Map();
  document.querySelectorAll("[data-i18n]").forEach((el) => {
    zhCache.set(el.dataset.i18n, el.innerHTML);
  });
  function applyLang(lang) {
    const isEn = lang === "en";
    root.lang = isEn ? "en" : "zh-CN";
    const dict = isEn && window.RECFRAME_EN ? window.RECFRAME_EN : null;
    document.querySelectorAll("[data-i18n]").forEach((el) => {
      const key = el.dataset.i18n;
      if (dict && dict[key]) el.innerHTML = dict[key];
      else if (!isEn && zhCache.has(key)) el.innerHTML = zhCache.get(key);
    });
    if (langBtn) langBtn.textContent = isEn ? "中" : "EN";
    if (themeBtn) themeBtn.textContent = themeLabel(root.dataset.themeMode || "auto");
    syncDemoButtons();
    try { localStorage.setItem("rf-lang", lang); } catch (_) {}
  }

  // ---- 同源 Web Audio 提示音（参数与 crates/platform-windows/src/sound.rs 保持一致）----
  const SOUND_TABLE = {
    soft: {
      start: [523.25, 0.16, 659.25, 0.22, 0.07, 0.16],
      pause: [587.33, 0.12, 440.0, 0.18, 0.06, 0.13],
      resume: [440.0, 0.12, 587.33, 0.18, 0.06, 0.13],
      stop: [659.25, 0.16, 523.25, 0.26, 0.075, 0.15],
    },
    chime: {
      start: [783.99, 0.26, 1046.5, 0.34, 0.105, 0.17],
      pause: [1046.5, 0.22, 783.99, 0.3, 0.09, 0.15],
      resume: [783.99, 0.22, 1046.5, 0.3, 0.09, 0.15],
      stop: [1046.5, 0.26, 783.99, 0.38, 0.105, 0.16],
    },
    glass: {
      start: [1318.51, 0.1, 1975.53, 0.16, 0.045, 0.12],
      pause: [1661.22, 0.09, 1244.51, 0.14, 0.04, 0.1],
      resume: [1244.51, 0.09, 1661.22, 0.14, 0.04, 0.1],
      stop: [1975.53, 0.1, 1318.51, 0.18, 0.05, 0.11],
    },
    marimba: {
      start: [523.25, 0.18, 783.99, 0.22, 0.09, 0.15],
      pause: [783.99, 0.15, 587.33, 0.18, 0.08, 0.13],
      resume: [587.33, 0.15, 783.99, 0.18, 0.08, 0.13],
      stop: [783.99, 0.18, 523.25, 0.24, 0.09, 0.14],
    },
    tick: {
      start: [1046.5, 0.045, 1567.98, 0.07, 0.03, 0.12],
      pause: [880.0, 0.04, 660.0, 0.06, 0.03, 0.1],
      resume: [660.0, 0.04, 880.0, 0.06, 0.03, 0.1],
      stop: [1567.98, 0.045, 1046.5, 0.09, 0.035, 0.11],
    },
    pop: {
      start: [392.0, 0.1, 587.33, 0.14, 0.05, 0.15],
      pause: [523.25, 0.09, 392.0, 0.12, 0.045, 0.13],
      resume: [392.0, 0.09, 523.25, 0.12, 0.045, 0.13],
      stop: [587.33, 0.1, 392.0, 0.16, 0.05, 0.14],
    },
  };
  let audioCtx = null;
  let currentStyle = "soft";
  function playCue(cue) {
    try {
      const params = (SOUND_TABLE[currentStyle] || SOUND_TABLE.soft)[cue];
      if (!params) return;
      const AC = window.AudioContext || window.webkitAudioContext;
      if (!AC) return;
      if (!audioCtx) audioCtx = new AC();
      if (audioCtx.state === "suspended") audioCtx.resume();
      const [f1, d1, f2, d2, offset, gain] = params;
      const now = audioCtx.currentTime;
      const playTone = (freq, start, dur) => {
        const osc = audioCtx.createOscillator();
        const g = audioCtx.createGain();
        osc.type = "sine";
        osc.frequency.value = freq;
        g.gain.setValueAtTime(0.0001, start);
        g.gain.exponentialRampToValueAtTime(gain, start + 0.008);
        g.gain.exponentialRampToValueAtTime(0.0001, start + dur);
        osc.connect(g);
        g.connect(audioCtx.destination);
        osc.start(start);
        osc.stop(start + dur + 0.02);
      };
      playTone(f1, now, d1);
      playTone(f2, now + offset, d2);
    } catch (_) {}
  }

  // ---- 首屏红框演示台（默认直接处于录制展示态，保证第一眼看到红框）----
  const stage = document.getElementById("stage-frame");
  const tallyLabel = document.getElementById("tally-label");
  const tallyTime = document.getElementById("tally-time");
  const toggleBtn = document.getElementById("demo-toggle");
  const pauseBtn = document.getElementById("demo-pause");
  const sceneBtn = document.getElementById("demo-scene");
  const soundBtn = document.getElementById("demo-sound");
  const toastEl = document.getElementById("stage-toast");
  const panels = Array.from(document.querySelectorAll("[data-scene-panel]"));

  let state = "recording"; // "idle" | "recording" | "paused"
  let elapsed = 4;
  let sceneIndex = 0;
  let timerId = null;

  function fmtTime(sec) {
    const m = String(Math.floor(sec / 60)).padStart(2, "0");
    const s = String(sec % 60).padStart(2, "0");
    return `${m}:${s}`;
  }
  function setToast(msg) {
    if (toastEl) toastEl.textContent = msg;
  }
  function syncDemoButtons() {
    const en = root.lang === "en";
    if (!stage) return;
    stage.classList.toggle("is-recording", state === "recording");
    stage.classList.toggle("is-paused", state === "paused");
    if (tallyLabel) {
      tallyLabel.textContent = state === "recording" ? "REC" : state === "paused" ? "PAUSED" : "STBY";
    }
    if (tallyTime) {
      tallyTime.textContent = state === "idle" ? "--:--" : fmtTime(elapsed);
    }
    if (toggleBtn) {
      toggleBtn.classList.toggle("is-stop", state !== "idle");
      toggleBtn.textContent = state === "idle" ? (en ? "Start preview" : "开始试录") : (en ? "Stop preview" : "停止试录");
    }
    if (pauseBtn) {
      pauseBtn.disabled = state === "idle";
      pauseBtn.textContent = state === "paused" ? (en ? "Resume" : "继续") : (en ? "Pause" : "暂停");
    }
  }
  function startTick() {
    stopTick();
    timerId = window.setInterval(() => {
      if (state === "recording") {
        elapsed += 1;
        if (tallyTime) tallyTime.textContent = fmtTime(elapsed);
      }
    }, 1000);
  }
  function stopTick() {
    if (timerId !== null) {
      window.clearInterval(timerId);
      timerId = null;
    }
  }

  syncDemoButtons();
  startTick();

  if (toggleBtn) {
    toggleBtn.addEventListener("click", () => {
      const en = root.lang === "en";
      if (state === "idle") {
        state = "recording";
        elapsed = 0;
        playCue("start");
        setToast(en ? "Recording preview started (border excluded from output)." : "演示已开始：四边红框只作屏幕提醒，不写进成片。");
      } else {
        state = "idle";
        elapsed = 0;
        playCue("stop");
        setToast(en ? "Preview stopped. Pause button reset." : "演示已结束（真实软件此时会将 MP4 文件复制到剪贴板）。");
      }
      syncDemoButtons();
    });
  }
  if (pauseBtn) {
    pauseBtn.addEventListener("click", () => {
      const en = root.lang === "en";
      if (state === "recording") {
        state = "paused";
        playCue("pause");
        setToast(en ? "Paused — frame turns amber." : "已暂停：红框切换为琥珀色。");
      } else if (state === "paused") {
        state = "recording";
        playCue("resume");
        setToast(en ? "Resumed recording." : "已继续录制。");
      }
      syncDemoButtons();
    });
  }
  if (sceneBtn) {
    sceneBtn.addEventListener("click", () => {
      sceneIndex = (sceneIndex + 1) % panels.length;
      panels.forEach((p, idx) => p.classList.toggle("is-active", idx === sceneIndex));
    });
  }
  if (soundBtn) {
    soundBtn.addEventListener("click", () => playCue("start"));
  }

  // ---- 音色芯片 ----
  document.querySelectorAll(".sound-chip").forEach((chip) => {
    chip.addEventListener("click", () => {
      currentStyle = chip.dataset.style || "soft";
      document.querySelectorAll(".sound-chip").forEach((c) => c.classList.toggle("is-active", c === chip));
      playCue("start");
    });
  });

  // ---- 直接下载非阻塞提示 ----
  const dlHint = document.getElementById("dl-hint");
  const dlHintClose = document.getElementById("dl-hint-close");
  document.querySelectorAll(".js-direct-dl").forEach((link) => {
    link.addEventListener("click", () => {
      if (dlHint) dlHint.hidden = false;
    });
  });
  if (dlHintClose && dlHint) {
    dlHintClose.addEventListener("click", () => { dlHint.hidden = true; });
  }

  // ---- 复制 SHA-256 ----
  const copyBtn = document.getElementById("copy-hash");
  if (copyBtn) {
    copyBtn.addEventListener("click", async () => {
      const hash = copyBtn.dataset.hash || "";
      if (!hash || hash.startsWith("__")) return;
      try {
        await navigator.clipboard.writeText(hash);
        const span = document.getElementById("hash-short");
        const old = copyBtn.innerHTML;
        copyBtn.textContent = root.lang === "en" ? "Copied" : "已复制";
        window.setTimeout(() => {
          copyBtn.innerHTML = old;
          if (span) span.textContent = hash.slice(0, 12) + "…";
        }, 1400);
      } catch (_) {}
    });
  }

  // ---- 读取 GitHub Releases 下载总量与最新直链（带本地缓存与基线防闪空）----
  const DL_BASELINE = 67;
  const dlCountEl = document.getElementById("dl-count");
  function showDlCount(n) {
    if (dlCountEl && n > 0) dlCountEl.textContent = n.toLocaleString("en-US");
  }
  let cachedDl = 0;
  try {
    cachedDl = Number(localStorage.getItem("rf-dl-count")) || 0;
  } catch (_) {}
  if (cachedDl >= DL_BASELINE) showDlCount(cachedDl);

  fetch("https://api.github.com/repos/sysyqy/recframe/releases?per_page=100")
    .then((r) => (r.ok ? r.json() : null))
    .then((list) => {
      if (!Array.isArray(list)) return;
      let total = 0;
      let latestExe = null;
      list.forEach((rel) => {
        if (!Array.isArray(rel.assets)) return;
        rel.assets.forEach((a) => {
          if (!a || !a.name) return;
          if (/\.(exe|zip)$/i.test(a.name)) total += Number(a.download_count) || 0;
          if (!latestExe && !rel.draft && !rel.prerelease && /^RECFrame-.*\.exe$/i.test(a.name) && a.browser_download_url) {
            latestExe = a;
          }
        });
      });
      const finalTotal = Math.max(total, cachedDl, DL_BASELINE);
      showDlCount(finalTotal);
      try { localStorage.setItem("rf-dl-count", String(finalTotal)); } catch (_) {}
      if (latestExe) {
        document.querySelectorAll(".js-direct-dl").forEach((link) => {
          link.href = latestExe.browser_download_url;
          link.setAttribute("download", latestExe.name);
        });
      }
    })
    .catch(() => {});

  // ---- 语言初始化 ----
  if (langBtn) {
    langBtn.addEventListener("click", () => {
      applyLang(root.lang === "en" ? "zh" : "en");
    });
  }
  applyLang(root.lang === "en" ? "en" : "zh");
})();
