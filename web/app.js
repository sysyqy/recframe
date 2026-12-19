(() => {
  const root = document.documentElement;
  const $ = (sel, el = document) => el.querySelector(sel);
  const $$ = (sel, el = document) => Array.from(el.querySelectorAll(sel));

  // ---------- 提示音：浏览器内实时合成，不加载音频文件 ----------
  let soundOn = true;
  let audioCtx = null;
  function ensureAudio() {
    const AC = window.AudioContext || window.webkitAudioContext;
    if (!AC) return null;
    if (!audioCtx) audioCtx = new AC();
    if (audioCtx.state === "suspended") audioCtx.resume();
    return audioCtx;
  }
  // 与应用内 sound.rs 相同的音高关系。[第一声, 第二声, 间隔, 时长]
  const CUE_NOTES = {
    soft: {
      start: [523.25, 659.25, 0.16, 0.24],
      pause: [587.33, 440.0, 0.12, 0.2],
      resume: [440.0, 587.33, 0.12, 0.2],
      stop: [659.25, 523.25, 0.16, 0.28],
    },
    chime: {
      start: [783.99, 1046.5, 0.26, 0.36],
      pause: [1046.5, 783.99, 0.22, 0.32],
      resume: [783.99, 1046.5, 0.22, 0.32],
      stop: [1046.5, 783.99, 0.26, 0.4],
    },
    system: {
      start: [880, 1174.66, 0.11, 0.16],
      pause: [659.25, 523.25, 0.09, 0.14],
      resume: [523.25, 659.25, 0.09, 0.14],
      stop: [659.25, 440, 0.11, 0.2],
    },
  };
  function bell(ctx, freq, when, dur, gain) {
    const master = ctx.createGain();
    master.gain.value = gain;
    master.connect(ctx.destination);
    const partials = [[1, 1, 1], [2.76, 0.26, 0.55], [5.4, 0.1, 0.3]];
    partials.forEach(([ratio, amp, decay]) => {
      const osc = ctx.createOscillator();
      const g = ctx.createGain();
      osc.type = "sine";
      osc.frequency.setValueAtTime(freq * ratio, when);
      g.gain.setValueAtTime(0.0001, when);
      g.gain.exponentialRampToValueAtTime(Math.max(0.0002, amp), when + 0.004);
      g.gain.exponentialRampToValueAtTime(0.0001, when + dur * decay * 1.6);
      osc.connect(g).connect(master);
      osc.start(when);
      osc.stop(when + dur * 1.7);
    });
  }
  function playCue(kind = "start", style = "soft") {
    if (!soundOn) return;
    const ctx = ensureAudio();
    if (!ctx) return;
    const table = CUE_NOTES[style] || CUE_NOTES.soft;
    const notes = table[kind] || table.start;
    const t0 = ctx.currentTime + 0.02;
    bell(ctx, notes[0], t0, notes[3], 0.2);
    bell(ctx, notes[1], t0 + notes[2], notes[3], 0.17);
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
    if (themeLabel) themeLabel.textContent = labels[next];
    if (themeBtn) themeBtn.title = next === "auto" ? "跟随系统" : labels[next];
    const meta = $('meta[name="theme-color"]');
    if (meta) meta.setAttribute("content", actual === "dark" ? "#111316" : "#f4f2ec");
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
  const soundBtn = $("#demo-sound-btn");
  const winTitle = $("#demo-win-title");
  const tallyLabel = $("#tally-label");
  const tallyTime = $("#tally-time");
  const heroScenes = $$(".scene-view");
  const SCENE_ORDER = ["code", "article", "design"];
  const SCENE_TITLES = { code: "代码录屏", article: "文档录屏", design: "设计稿录屏" };
  let sceneIdx = 0;
  let demoState = "recording";
  let demoSecs = 8;
  const pad = (n) => String(n).padStart(2, "0");

  function paintHero() {
    if (!win) return;
    const busy = demoState !== "idle";
    win.classList.toggle("is-recording", demoState === "recording");
    win.classList.toggle("is-paused", demoState === "paused");
    win.classList.toggle("is-idle", demoState === "idle");
    if (recBtn) recBtn.textContent = busy ? "结束演示" : "开始演示";
    if (pauseBtn) {
      pauseBtn.textContent = demoState === "paused" ? "继续" : "暂停";
      pauseBtn.disabled = !busy;
    }
    if (tallyLabel) tallyLabel.textContent = demoState === "idle" ? "STBY" : demoState === "paused" ? "PAUSED" : "REC";
    if (tallyTime) tallyTime.textContent = demoState === "idle" ? "--:--" : `${pad(Math.floor(demoSecs / 60))}:${pad(demoSecs % 60)}`;
    if (winTitle) winTitle.textContent = SCENE_TITLES[SCENE_ORDER[sceneIdx]] || "代码录屏";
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
    if (demoState === "idle") {
      demoState = "recording";
      demoSecs = 0;
      playCue("start", "soft");
    } else {
      demoState = "idle";
      demoSecs = 0;
      playCue("stop", "soft");
    }
    paintHero();
  });
  if (pauseBtn) pauseBtn.addEventListener("click", () => {
    if (demoState === "recording") {
      demoState = "paused";
      playCue("pause", "soft");
    } else if (demoState === "paused") {
      demoState = "recording";
      playCue("resume", "soft");
    }
    paintHero();
  });
  if (sceneBtn) sceneBtn.addEventListener("click", () => showHeroScene(sceneIdx + 1));
  if (soundBtn) soundBtn.addEventListener("click", () => {
    soundOn = !soundOn;
    soundBtn.classList.toggle("is-off", !soundOn);
    soundBtn.setAttribute("aria-pressed", soundOn ? "true" : "false");
    soundBtn.querySelector("span").textContent = soundOn ? "提示音 开" : "提示音 关";
    if (soundOn) playCue("start", "soft");
  });
  showHeroScene(0);

  // ---------- 特性：五项统一结构，右侧全是可操作演示 ----------
  const FEATURES = {
    frame: {
      index: "01 / 05",
      title: "四边红框，开录一眼就知道",
      desc: "录制时屏幕四边亮起红框，右上角显示计时，暂停变成琥珀色，结束时向中间收拢。红框和时间码默认只给你看，不写进成片。",
      link: "https://github.com/sysyqy/recframe#readme",
      actions: [
        { label: "听开始 · 柔和", act: "cue", arg: ["start", "soft"] },
        { label: "听结束 · 双音", act: "cue", arg: ["stop", "chime"] },
      ],
    },
    quality: {
      index: "02 / 05",
      title: "默认组合已经够用，想改也能细调",
      desc: "默认 1080p、60 帧、H.264、智能画质。可以切到 HEVC、更高帧率或固定码率；关闭驱动自动柔化并补全 BT.709 色彩标记，文字边缘保持清楚。",
      link: "https://github.com/sysyqy/recframe/blob/main/README.zh-CN.md",
      actions: [{ label: "恢复默认组合", act: "qualityReset" }],
    },
    memory: {
      index: "03 / 05",
      title: "停录就回收，空闲也不留着",
      desc: "固定纹理池加 GPU 直出 NV12，录制时内存不按时长上涨。停止录制、关闭设置后释放编码器并回收工作集，空闲时也会定时回收。",
      link: "https://github.com/sysyqy/recframe#readme",
      actions: [{ label: "跑一遍占用变化", act: "memoryRun" }],
    },
    ui: {
      index: "04 / 05",
      title: "误触停止这件事，可以按住再确认",
      desc: "启停和暂停默认是 PrtSc 与 Shift+PrtSc，也能改成任意单键组合，保存前检查冲突。怕打游戏误触，就把停止改成按住 0.5 到 1.2 秒。",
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
          <div class="f-tally" id="f-tally"><b></b><span id="f-tally-label">STBY</span><em id="f-tally-time">--:--</em></div>
          <div class="f-scene">
            <div class="f-scene-bar"><i></i><i></i><i></i></div>
            <div class="f-scene-body">
              <div class="f-scene-side"><i></i><i></i><i></i><i></i></div>
              <div class="f-scene-main"><i class="w70"></i><i class="w90"></i><i class="w50"></i><i class="w80"></i><i class="w35"></i></div>
            </div>
          </div>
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
      </div>`,

    quality: `
      <div class="q-panel">
        <div class="q-row"><span>帧率</span><div class="seg" data-seg="fps">
          <button type="button" data-v="30">30</button><button type="button" class="on" data-v="60">60</button><button type="button" data-v="120">120</button><button type="button" data-v="240">240</button>
        </div></div>
        <div class="q-row"><span>分辨率</span><div class="seg" data-seg="res">
          <button type="button" data-v="原生">原生</button><button type="button" class="on" data-v="1080p">1080p</button><button type="button" data-v="1440p">1440p</button><button type="button" data-v="4K">4K</button>
        </div></div>
        <div class="q-row"><span>编码</span><div class="seg" data-seg="codec">
          <button type="button" class="on" data-v="H.264">H.264</button><button type="button" data-v="HEVC">HEVC</button>
        </div></div>
        <div class="q-row"><span>码率</span><div class="seg" data-seg="rate">
          <button type="button" class="on" data-v="智能画质">智能画质</button><button type="button" data-v="20 Mbps">固定 20 Mbps</button>
        </div></div>
      </div>
      <div class="q-summary">
        <span>当前组合</span>
        <strong id="q-summary-text">1080p · 60 FPS · H.264 · 智能画质</strong>
        <p id="q-summary-note">智能画质按画面内容分配码率，文字和细线优先保住，不写死每分钟体积。</p>
      </div>`,

    memory: `
      <div class="m-card">
        <div class="m-head"><span>工作集内存</span><em id="m-phase">空闲</em></div>
        <div class="m-value"><strong id="m-value">10.7</strong><span>MB</span></div>
        <div class="m-meter"><i id="m-bar"></i></div>
        <div class="m-steps">
          <button type="button" data-step="0" class="on">空闲<em>10.7 MB</em></button>
          <button type="button" data-step="1">录制中<em>峰值约 40 MB</em></button>
          <button type="button" data-step="2">已停止<em>0.8 MB</em></button>
        </div>
        <button type="button" class="mock-btn is-red m-run" id="m-run">模拟一次录制</button>
      </div>
      <p class="f-note">数据来自本机实测：v0.5.3 日志空闲 10.7 MB、停录后 0.8 MB；录制峰值 39.69 MB 为 v0.4.5 实测。</p>`,

    ui: `
      <div class="k-card">
        <div class="k-line"><span>开始 / 结束</span><div class="k-keys" id="k-start"><kbd>PrtSc</kbd></div></div>
        <div class="k-line"><span>暂停 / 继续</span><div class="k-keys"><kbd>Shift</kbd><i>+</i><kbd>PrtSc</kbd></div></div>
        <div class="k-row"><span>停止键</span><div class="seg" data-seg="hold">
          <button type="button" class="on" data-v="0">按一下</button><button type="button" data-v="500">0.5 秒</button><button type="button" data-v="800">0.8 秒</button><button type="button" data-v="1200">1.2 秒</button>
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
    const f = FEATURES[tab];
    if (!f) return;
    if (featureCard) featureCard.dataset.mode = tab;
    if (featureIndex) featureIndex.textContent = f.index;
    if (featureTitle) featureTitle.textContent = f.title;
    if (featureDesc) featureDesc.textContent = f.desc;
    if (featureLink) featureLink.href = f.link;
    if (featureActions) {
      featureActions.innerHTML = "";
      f.actions.forEach((a) => {
        const b = document.createElement("button");
        b.type = "button";
        b.className = "action-chip";
        b.textContent = a.label;
        b.addEventListener("click", () => {
          if (a.act === "cue") playCue(a.arg[0], a.arg[1]);
          else if (mockHooks[a.act]) mockHooks[a.act]();
        });
        featureActions.appendChild(b);
      });
    }
    if (featureMock) {
      featureMock.innerHTML = MOCK_HTML[tab] || "";
      initFeatureMock(tab);
    }
  }

  function initFeatureMock(tab) {
    const stage = featureMock;
    if (!stage) return;

    if (tab === "frame") {
      const screen = $("#f-screen", stage);
      const label = $("#f-tally-label", stage);
      const time = $("#f-tally-time", stage);
      const note = $("#f-note", stage);
      let state = "idle";
      let secs = 0;
      const paint = () => {
        screen.classList.toggle("is-live", state === "recording");
        screen.classList.toggle("is-paused", state === "paused");
        label.textContent = state === "idle" ? "STBY" : state === "paused" ? "PAUSED" : "REC";
        time.textContent = state === "idle" ? "--:--" : `${pad(Math.floor(secs / 60))}:${pad(secs % 60)}`;
      };
      const timer = setInterval(() => { if (state === "recording") secs += 1; paint(); }, 1000);
      cleanups.push(() => clearInterval(timer));
      $$("[data-f]", stage).forEach((b) => b.addEventListener("click", () => {
        const act = b.dataset.f;
        if (act === "start" && state === "idle") { state = "recording"; secs = 0; playCue("start", "soft"); }
        else if (act === "pause") {
          if (state === "recording") { state = "paused"; playCue("pause", "soft"); }
          else if (state === "paused") { state = "recording"; playCue("resume", "soft"); }
        } else if (act === "stop" && state !== "idle") { state = "idle"; secs = 0; playCue("stop", "soft"); }
        paint();
      }));
      const updateOpts = () => {
        const burn = $('[data-opt="burn"]', stage).classList.contains("is-on");
        const hasBorder = $('[data-opt="border"]', stage).classList.contains("is-on");
        const hasBar = $('[data-opt="bar"]', stage).classList.contains("is-on");
        screen.classList.toggle("no-border", !hasBorder);
        screen.classList.toggle("no-bar", !hasBar);
        screen.classList.toggle("is-burn", burn);
        if (!hasBorder && !hasBar) note.textContent = "红框和时间码都关了，只剩计时在后台走。";
        else if (burn) note.textContent = "红框和时间码会写进视频；采集就绪的一刻重播展开动画，开头录得到。";
        else note.textContent = "点「开始」看红框展开；红框和时间码只显示，不写进成片。";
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
        summary.textContent = `${state.res} · ${state.fps} FPS · ${state.codec} · ${state.rate}`;
        if (state.rate === "智能画质") note.textContent = "智能画质按画面内容分配码率，文字和细线优先保住，不写死每分钟体积。";
        else note.textContent = "固定 20 Mbps 适合直播或后期二次剪辑；普通录屏用智能画质更省空间。";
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
      const steps = [
        { phase: "空闲", value: 10.7, width: 22 },
        { phase: "录制中", value: 39.7, width: 83 },
        { phase: "已停止", value: 0.8, width: 2 },
      ];
      const valEl = $("#m-value", stage);
      const barEl = $("#m-bar", stage);
      const phaseEl = $("#m-phase", stage);
      const stepBtns = $$(".m-steps button", stage);
      let runToken = 0;
      const timers = [];
      const paintStep = (i) => {
        const s = steps[i];
        valEl.textContent = s.value.toFixed(1);
        barEl.style.width = s.width + "%";
        phaseEl.textContent = s.phase;
        stepBtns.forEach((b, idx) => b.classList.toggle("on", idx === i));
      };
      stepBtns.forEach((b) => b.addEventListener("click", () => {
        runToken += 1;
        timers.forEach(clearTimeout);
        paintStep(Number(b.dataset.step));
      }));
      mockHooks.memoryRun = () => {
        runToken += 1;
        const token = runToken;
        timers.forEach(clearTimeout);
        paintStep(0);
        playCue("start", "soft");
        timers.push(setTimeout(() => { if (token === runToken) paintStep(1); }, 420));
        timers.push(setTimeout(() => { if (token === runToken) { paintStep(2); playCue("stop", "soft"); } }, 2300));
      };
      $("#m-run", stage).addEventListener("click", () => mockHooks.memoryRun());
      cleanups.push(() => { runToken += 1; timers.forEach(clearTimeout); });
      paintStep(0);
    }

    if (tab === "ui") {
      const combos = [["PrtSc"], ["F9"], ["Ctrl", "F9"], ["Alt", "R"]];
      const pauseCombos = [["Shift", "PrtSc"], ["Shift", "F9"], ["Ctrl", "F9"], ["Alt", "P"]];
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
        holdLabel.textContent = text || (holdMs === 0 ? "点一下试停止" : `按住 ${holdMs / 1000} 秒`);
      };
      $$('.seg[data-seg="hold"] button', stage).forEach((b) => b.addEventListener("click", () => {
        $$('.seg[data-seg="hold"] button', stage).forEach((x) => x.classList.toggle("on", x === b));
        holdMs = Number(b.dataset.v);
        done = false;
        resetHold();
        holdNote.textContent = holdMs === 0 ? "现在是按一下停止：点一下按钮就会触发。" : `现在要按住 ${holdMs / 1000} 秒才停止；提前松手不会中断录制。`;
      }));
      const succeed = () => {
        if (done) return;
        done = true;
        pressing = false;
        holdFill.style.width = "100%";
        holdLabel.textContent = "已停止录制";
        holdNote.textContent = "进度走满，触发停止并播放结束提示音。再按一次可以重试。";
        playCue("stop", "soft");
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
        holdLabel.textContent = "继续按住…";
        holdBtn.setPointerCapture(e.pointerId);
        raf = requestAnimationFrame(step);
      });
      const release = () => {
        if (!pressing) return;
        pressing = false;
        cancelAnimationFrame(raf);
        holdFill.style.width = "0%";
        holdLabel.textContent = "松早了，再按住";
        holdNote.textContent = `还没到 ${holdMs / 1000} 秒就松手了，不会停止录制。再试一次。`;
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
        autoText.textContent = checkedAuto ? "自动安装，也可以关掉" : "只提示，不自动装";
      });
      let checkTimer = 0;
      mockHooks.updateCheck = () => {
        clearTimeout(checkTimer);
        checkBox.classList.add("is-busy");
        checkText.textContent = "正在检查更新…（演示，不联网）";
        checkTimer = setTimeout(() => {
          checkBox.classList.remove("is-busy");
          checkBox.classList.add("is-ok");
          checkText.textContent = "已是最新版本 v0.5.4（演示，不联网）";
        }, 750);
      };
      cleanups.push(() => clearTimeout(checkTimer));
      $("#p-check", stage).addEventListener("click", () => mockHooks.updateCheck());
    }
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
  renderFeature("frame");

  // ---------- 最新版本：只同步版本号和下载地址，不在按钮上写包体大小 ----------
  const REPO = "sysyqy/recframe";
  fetch("https://api.github.com/repos/" + REPO + "/releases?per_page=10", { cache: "no-store", headers: { Accept: "application/vnd.github+json" } })
    .then((r) => (r.ok ? r.json() : Promise.reject(new Error(String(r.status)))))
    .then((releases) => {
      if (!Array.isArray(releases) || !releases.length) return;
      const latest = releases.find((r) => !r.draft && !r.prerelease) || releases[0];
      const version = String(latest.tag_name || "").replace(/^v/, "");
      const assets = latest.assets || [];
      const zip = assets.find((a) => /\.zip$/i.test(a.name));
      const exe = assets.find((a) => /\.exe$/i.test(a.name));
      if (version) {
        const vEl = $("#release-version");
        if (vEl) vEl.textContent = "v" + version;
      }
      if (zip) $$(".js-download").forEach((a) => { a.href = zip.browser_download_url; });
      const exeBtn = $("#download-exe");
      if (exeBtn && exe) exeBtn.href = exe.browser_download_url;
    })
    .catch(() => {});

  // ---------- 感谢墙：拖动 + 点击展开 + 缓慢自动滑动 ----------
  const strip = $("#thanks-strip");
  if (strip) {
    let down = false, startX = 0, startLeft = 0, moved = 0, hold = 0;
    strip.addEventListener("pointerdown", (e) => {
      if (e.pointerType === "touch") return;
      down = true; moved = 0; startX = e.clientX; startLeft = strip.scrollLeft;
      hold = Date.now() + 6000;
      strip.classList.add("is-dragging");
      try { strip.setPointerCapture(e.pointerId); } catch (err) {}
    });
    strip.addEventListener("pointermove", (e) => {
      if (!down) return;
      const dx = e.clientX - startX;
      moved = Math.max(moved, Math.abs(dx));
      strip.scrollLeft = startLeft - dx;
    });
    const up = () => { down = false; strip.classList.remove("is-dragging"); };
    strip.addEventListener("pointerup", up);
    strip.addEventListener("pointercancel", up);
    strip.addEventListener("click", (e) => { if (moved > 6) e.preventDefault(); }, true);
    strip.addEventListener("touchstart", () => { hold = Date.now() + 6000; }, { passive: true });
    strip.querySelectorAll(".thanks-card").forEach((card) => {
      card.addEventListener("click", () => card.classList.toggle("is-open"));
      card.addEventListener("keydown", (e) => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); card.classList.toggle("is-open"); } });
    });
    let dir = 1;
    const tick = () => {
      const max = strip.scrollWidth - strip.clientWidth;
      if (max > 4 && !strip.matches(":hover") && !strip.classList.contains("is-dragging") && hold <= Date.now()) {
        strip.scrollLeft += dir * 0.4;
        if (strip.scrollLeft >= max - 0.5) dir = -1;
        else if (strip.scrollLeft <= 0.5) dir = 1;
      }
      requestAnimationFrame(tick);
    };
    if (!(window.matchMedia && matchMedia("(prefers-reduced-motion: reduce)").matches)) requestAnimationFrame(tick);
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
})();