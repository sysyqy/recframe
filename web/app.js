(() => {
  const root = document.documentElement;
  let lang = "zh";
  const TITLE_ZH = document.title;
  const TEXT_EN = window.RECFRAME_TEXT_EN || {};
  const textOriginals = new WeakMap();
  const $ = (sel, el = document) => el.querySelector(sel);
  const $$ = (sel, el = document) => Array.from(el.querySelectorAll(sel));

  // ---------- 提示音：浏览器内实时合成，不加载音频文件 ----------
  let soundOn = true;
  let audioCtx = null;
  let audioUnlocked = false;
  function ensureAudio() {
    const AC = window.AudioContext || window.webkitAudioContext;
    if (!AC) return null;
    if (!audioCtx) audioCtx = new AC();
    return audioCtx;
  }
  // 浏览器要求用户手势后才能出声；在页面任意第一次点击/按键时先解锁。
  function unlockAudioOnce() {
    if (audioUnlocked) return;
    audioUnlocked = true;
    const ctx = ensureAudio();
    if (ctx && ctx.state === "suspended") ctx.resume().catch(() => {});
  }
  ["pointerdown", "keydown", "touchstart"].forEach((ev) => {
    document.addEventListener(ev, unlockAudioOnce, { passive: true });
  });
  function flashSoundBtn() {
    const btn = $("#demo-sound-btn");
    if (!btn) return;
    btn.classList.remove("is-ringing");
    void btn.offsetWidth;
    btn.classList.add("is-ringing");
    setTimeout(() => btn.classList.remove("is-ringing"), 420);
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
    const schedule = () => {
      const t0 = ctx.currentTime + 0.015;
      bell(ctx, notes[0], t0, notes[3], 0.34);
      bell(ctx, notes[1], t0 + notes[2], notes[3], 0.28);
      flashSoundBtn();
    };
    if (ctx.state === "suspended") {
      ctx.resume().then(schedule).catch(() => {});
    } else {
      schedule();
    }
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
  const SCENE_TITLES_EN = { code: "Code capture", article: "Document capture", design: "Design capture" };
  let sceneIdx = 0;
  let demoState = "recording";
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
      ? "RECFrame QY · A light, fast, good screen recorder"
      : TITLE_ZH;
  }
  const saveLang = (next) => {
    lang = next;
    root.lang = next === "en" ? "en" : "zh-CN";
    const langBtn = $("#lang-toggle");
    if (langBtn) {
      langBtn.textContent = next === "en" ? "中文" : "EN";
      langBtn.title = next === "en" ? "切换到中文" : "切换到英文";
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
    if (typeof applyTheme === "function" && typeof mode === "string") applyTheme(mode, false);
    try { localStorage.setItem("recframe-lang", next); } catch (e) {}
  };

  function paintHero() {
    if (!win) return;
    const busy = demoState !== "idle";
    win.classList.toggle("is-recording", demoState === "recording");
    win.classList.toggle("is-paused", demoState === "paused");
    win.classList.toggle("is-idle", demoState === "idle");
    if (recBtn) recBtn.textContent = busy ? L("结束演示", "Stop demo") : L("开始演示", "Start demo");
    if (pauseBtn) {
      pauseBtn.textContent = demoState === "paused" ? L("继续", "Resume") : L("暂停", "Pause");
      pauseBtn.disabled = !busy;
    }
    if (tallyLabel) tallyLabel.textContent = demoState === "idle" ? "STBY" : demoState === "paused" ? "PAUSED" : "REC";
    if (tallyTime) tallyTime.textContent = demoState === "idle" ? "--:--" : `${pad(Math.floor(demoSecs / 60))}:${pad(demoSecs % 60)}`;
    if (winTitle) winTitle.textContent = L(SCENE_TITLES[SCENE_ORDER[sceneIdx]] || "代码录屏", SCENE_TITLES_EN[SCENE_ORDER[sceneIdx]] || "Code");
    const soundLabel = $("#demo-sound-label");
    if (soundLabel) soundLabel.textContent = soundOn ? L("提示音 开", "Sound on") : L("提示音 关", "Sound off");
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
    const soundLabel = $("#demo-sound-label") || soundBtn.querySelector("span");
    if (soundLabel) soundLabel.textContent = soundOn ? L("提示音 开", "Sound on") : L("提示音 关", "Sound off");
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
      desc: "默认 1080p、H.264、智能画质。也能换 HEVC、4K、8K、更高帧率或固定码率；上限跟显示器刷新率和编码器能力走。",
      link: "https://github.com/sysyqy/recframe/blob/main/README.zh-CN.md",
      actions: [{ label: "恢复默认组合", act: "qualityReset" }],
    },
    memory: {
      index: "03 / 05",
      title: "停录就回收，空闲也不留着",
      desc: "固定纹理池，录制时内存不随时间长上去；停录就释放编码器并回收内存，设置窗口关掉也不留着。",
      link: "https://github.com/sysyqy/recframe#readme",
      actions: [{ label: "开始演示", act: "memoryRun" }],
    },
    ui: {
      index: "04 / 05",
      title: "误触停止这件事，可以按住再确认",
      desc: "启停和暂停能改成任意单键或组合键，保存前检查冲突。怕打游戏误触，就把停止改成按住 0.5 到 1.2 秒。",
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
      </div>`,

    memory: `
      <div class="m-card">
        <div class="m-head"><span>内存状态</span><em id="m-phase">空闲</em></div>
        <div class="m-state"><strong id="m-title">停在托盘，不占着内存</strong><span id="m-sub">点开始，模拟一次录制</span></div>
        <div class="m-meter"><i id="m-bar"></i></div>
        <div class="m-controls">
          <button type="button" class="mock-btn is-red" id="m-start">开始</button>
          <button type="button" class="mock-btn" id="m-pause" disabled>暂停</button>
          <button type="button" class="mock-btn" id="m-stop" disabled>停止</button>
        </div>
      </div>
      <p class="f-note" id="m-note">点开始进入录制，点暂停保持当前占用，点停止释放编码器并回收内存。</p>`,

    ui: `
      <div class="k-card">
        <div class="k-line"><span>开始 / 结束</span><div class="k-keys" id="k-start"><kbd>F9</kbd></div></div>
        <div class="k-line"><span>暂停 / 继续</span><div class="k-keys"><kbd>Shift</kbd><i>+</i><kbd>F9</kbd></div></div>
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

  const FEATURES_EN = {
    frame: {
      index: "01 / 05",
      title: "A red frame tells you it is recording",
      desc: "When recording starts, the screen edges turn red and a timer sits top-right. Pause turns amber; stopping collapses the frame inward. The frame and timer stay out of the final video by default.",
      link: "https://github.com/sysyqy/recframe#readme",
      actions: [{ label: "Play start · soft", act: "cue", arg: ["start", "soft"] }, { label: "Play stop · chime", act: "cue", arg: ["stop", "chime"] }],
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
      desc: "A fixed texture pool keeps memory flat while recording. Stopping releases the encoder and working set; closing settings releases UI resources too.",
      link: "https://github.com/sysyqy/recframe#readme",
      actions: [{ label: "Start demo", act: "memoryRun" }],
    },
    ui: {
      index: "04 / 05",
      title: "Hold to stop, so a stray press does not",
      desc: "Start, pause and stop accept any key combination. Hold 0.5 to 1.2 seconds to stop; repeat presses are debounced so holding or mashing the key fires once.",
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

  // 英文模式下，把演示控件里写死的中文短语按文本节点替换成英文。
  const MOCK_EN = {
    "点「开始」看红框展开；红框和时间码只显示，不写进成片。": "Press Start to unfold the red frame. Frame and timer are display-only unless burned in.",
    "开始": "Start", "暂停": "Pause", "结束": "Stop", "红框": "Frame", "时间码": "Timer", "录入成片": "Burn in",
    "红框和时间码都关了，只剩计时在后台走。": "Frame and timer are both off; the timer still runs in the background.",
    "红框和时间码会写进视频；采集就绪的一刻重播展开动画，开头录得到。": "Frame and timer are burned into the video; the unfold animation replays once capture is ready.",
    "帧率": "Frame rate", "分辨率": "Resolution", "编码": "Codec", "码率": "Bitrate", "原生": "Native", "跟随屏幕": "Display rate",
    "保持当前占用": "Holding current usage", "已暂停": "Paused", "停在托盘，不占着内存": "Parked in the tray", "停在托盘，不占着内存": "Parked in the tray",
    "智能画质": "Smart", "固定码率": "Fixed", "当前组合": "Current setup",
    "智能画质按画面内容分配码率，文字和细线优先保住，不写死每分钟体积。": "Smart quality spends bits where the picture needs them and protects text edges.",
    "固定码率可手动填，数值越高文件越大。": "Fixed bitrate is yours to enter; higher values make larger files.",
    "内存状态": "Memory state", "空闲": "Idle", "录制中": "Recording", "已暂停": "Paused", "已释放": "Released",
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
      heroTitle: '轻快好<br><span class="h1-soft">录屏软件</span><span class="h1-accent-dot" aria-hidden="true"></span>',
      heroLead: "开录有红框，结束就是 MP4。<br>没有场景和轨道，打开就能录。",
      downloadFree: "免费下载", viewSource: "看源码", demoStop: "结束演示", demoPause: "暂停", demoScene: "换个画面",
      soundOn: "提示音 开", soundOff: "提示音 关",
      demoHint: "这里可以直接点：开始、暂停、结束都会响提示音，红框和计时跟着变。",
      featTitle: "点一下，直接看它怎么工作", featLead: "上面说清一件事，下面就能动手试；提示音也在这一页里。",
      tabFrame: "录制提示", tabQuality: "画质编码", tabMemory: "内存占用", tabKeys: "热键与防误触", tabPrivacy: "更新与隐私",
      featLink: "看实现说明 →", cmpTitle: "放在一起看", cmpLead: "只列和日常录屏有关的几项，省得来回切窗口查。",
      cmpNote: "数据日期 2026-12-19。“—”表示没有查到可靠资料，不代表对方一定做不到。WCap 免费开源，单文件比 RECFrame 更小；它没有红框和热键启停，功能更少。",
      dlBtn: "下载", dlExe: "只要 exe", thanksTitle: "谢谢提意见的人", footerTag: "轻快好的开源录屏软件。",
      navFeat: "特性", navCmp: "对比", navDl: "下载", navLog: "更新", navFaq: "问答", navAbout: "关于",
      kickFeat: "功能演示", kickCmp: "对比", kickDl: "下载", kickLog: "更新", hLog: "最近更新", kickRoad: "路线图", hRoad: "接下来做什么",
      kickFaq: "问答", hFaq: "你可能想问", kickAbout: "关于", hAbout: "谁做的，怎么联系",
    },
    en: {
      heroTitle: 'Light. Fast. Good.<br><span class="h1-soft">Screen recorder</span><span class="h1-accent-dot" aria-hidden="true"></span>',
      heroLead: "Red frame when it starts, MP4 when it stops.<br>No scenes, no timelines. Open and record.",
      downloadFree: "Download free", viewSource: "Source code", demoStop: "Stop demo", demoPause: "Pause", demoScene: "Switch scene",
      soundOn: "Sound on", soundOff: "Sound off",
      demoHint: "This block is live: start, pause and stop all play a cue and move the frame and timer.",
      featTitle: "Tap a tab and try it", featLead: "One idea on the left, a working demo on the right. Cues play right here.",
      tabFrame: "Frame & cue", tabQuality: "Quality", tabMemory: "Memory", tabKeys: "Hotkeys", tabPrivacy: "Updates",
      featLink: "How it works →", cmpTitle: "Side by side", cmpLead: "Only the few things that matter for everyday capture.",
      cmpNote: "Data checked 2026-12-19. A dash means no reliable public data was found, not that it is impossible. WCap is free, open source and smaller; it has no red frame or hotkey start/stop.",
      dlBtn: "Download", dlExe: "EXE only", thanksTitle: "Thanks to everyone who spoke up", footerTag: "A light, fast, good open-source screen recorder.",
      navFeat: "Features", navCmp: "Compare", navDl: "Download", navLog: "Changelog", navFaq: "FAQ", navAbout: "About",
      kickFeat: "Live demo", kickCmp: "Compare", kickDl: "Download", kickLog: "Changelog", hLog: "Recent changes", kickRoad: "Roadmap", hRoad: "What comes next",
      kickFaq: "FAQ", hFaq: "Questions you may have", kickAbout: "About", hAbout: "Who made this",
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
      const pauseBtn = $("#m-pause", stage);
      const stopBtn = $("#m-stop", stage);
      let state = "idle";         // idle | recording | paused | stopped
      let width = 12;
      let target = 12;
      let raf = 0;
      let last = 0;
      const COPY = {
        idle: ["空闲", "停在托盘，不占着内存", "点开始，模拟一次录制", "Idle", "Parked in the tray", "Press Start to simulate a recording"],
        recording: ["录制中", "固定纹理池在跑", "占用不随录制时长越堆越高", "Recording", "Fixed texture pool at work", "Usage does not grow with duration"],
        paused: ["已暂停", "暂停中，保持当前占用", "继续或停止都行", "Paused", "Holding current usage", "Resume or stop"],
        stopped: ["已释放", "已停止，内存还回去了", "编码器关闭，工作集回收", "Released", "Stopped, memory handed back", "Encoder closed, working set released"],
      };
      const paint = () => {
        const c = COPY[state];
        phaseEl.textContent = L(c[0], c[3]);
        valEl.textContent = L(c[1], c[4]);
        subEl.textContent = L(c[2], c[5]);
        barEl.style.width = width.toFixed(1) + "%";
        startBtn.disabled = state === "recording" || state === "paused";
        pauseBtn.disabled = !(state === "recording" || state === "paused");
        pauseBtn.textContent = state === "paused" ? L("继续", "Resume") : L("暂停", "Pause");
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
        state = "recording"; target = 62; playCue("start", "soft"); paint(); ensureAnim();
      });
      pauseBtn.addEventListener("click", () => {
        if (state === "recording") { state = "paused"; playCue("pause", "soft"); paint(); }
        else if (state === "paused") { state = "recording"; playCue("resume", "soft"); paint(); ensureAnim(); }
      });
      stopBtn.addEventListener("click", () => {
        if (state !== "recording" && state !== "paused") return;
        state = "stopped"; target = 14; playCue("stop", "soft"); paint(); ensureAnim();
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
          checkText.textContent = L("已是最新版本 v0.5.8（演示，不联网）", "Up to date — v0.5.8 (demo, offline)");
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
  // ---------- 语言：默认中文，可切英文；静态文案 + 特性内容同步切换 ----------
  try {
    const savedLang = localStorage.getItem("recframe-lang");
    if (savedLang === "en") lang = "en";
  } catch (e) {}
  saveLang(lang);
  renderFeature("frame");
  const langBtn = $("#lang-toggle");
  if (langBtn) langBtn.addEventListener("click", () => {
    saveLang(lang === "en" ? "zh" : "en");
    paintHero();
    renderFeature(activeTab);
  });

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