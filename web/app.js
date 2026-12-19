(() => {
  const root = document.documentElement;
  const topNav = document.getElementById("top-nav");
  const themeBtn = document.getElementById("theme-toggle");
  const themeLabel = document.getElementById("theme-label");
  const media = window.matchMedia ? matchMedia("(prefers-color-scheme: dark)") : null;

  // ---------- 功能标签内容（全部用 HTML 演示卡，不放设置页截图） ----------
  const SCENES = {
    frame: {
      subs: [
        { label: "红框与计时", title: "四边红框，告诉你正在录哪一块", desc: "录制时屏幕四边亮起红框，右上角显示计时；暂停变琥珀色，停止时向中间收拢消失。红框和计时是独立的置顶窗口，默认不进入成片。" },
        { label: "粗细与提示音", title: "红框三档粗细，提示音点了就听", desc: "细 2 像素、标准 3.5 像素、粗 6 像素。开始、暂停、继续、结束各有自己的提示音，在设置里点一下风格就能试听。" },
      ],
    },
    quality: {
      subs: [
        { label: "智能画质", title: "默认智能画质，码率不用自己算", desc: "默认智能画质 VBR（Q80），也支持固定码率。H.264 与 HEVC 可选，关闭驱动自动柔化并补全 BT.709 色彩标记，文字边缘保持清楚。" },
        { label: "编码与帧率", title: "最高 4K 60 帧，硬编优先", desc: "分辨率最高 4K，帧率可选 30 / 60 / 120 / 240。硬件编码器优先，不可用时回退系统软件编码，核显和独显机器都能录。" },
      ],
    },
    memory: {
      subs: [
        { label: "占用与回收", title: "停录就回收，空闲也不留着", desc: "固定纹理池加 GPU 直出 NV12，减少多余拷贝。停止录制、关闭设置后释放编码器并回收工作集；空闲时也会定时回收，保存好的 MP4 不受影响。" },
        { label: "单文件", title: "一个 exe，不套浏览器壳", desc: "纯 Rust 编写，没有运行时依赖，解压双击 RECFrame.exe 就能用；常驻托盘，不占后台服务。" },
      ],
    },
    ui: {
      subs: [
        { label: "热键", title: "启停和暂停，都能改成顺手的组合", desc: "点一下按钮再按新的组合键，保存前检测两个热键之间、以及与系统热键的冲突，不用猜有没有生效。" },
        { label: "防误触", title: "停止键可选长按确认", desc: "默认按一下开、按一下关；怕打游戏误触可以改成按住 0.5、0.8 或 1.2 秒才停止。" },
      ],
    },
    quiet: {
      subs: [
        { label: "更新策略", title: "普通更新可关，紧急更新必须处理", desc: "启动时和每 6 小时读取 GitHub 更新清单。普通更新可以关掉自动安装；紧急修复会提示立即更新或稍后，不更新时暂停开始新录制。录制中不弹任何更新窗。" },
        { label: "隐私", title: "录像只写本机，不上传", desc: "没有账号，没有统计 SDK。联网只访问 GitHub 检查更新，下载后校验 SHA-256 再替换；日志只记录制事件和帧统计，不记画面内容。" },
      ],
    },
  };

  const MOCKS = {
    frame: [
      `<div class="mk-screen"><span class="mk-rec"><i></i>REC 00:08</span><div class="mk-line w60"></div><div class="mk-line w80"></div><div class="mk-line w45"></div><i class="mk-edge t"></i><i class="mk-edge r"></i><i class="mk-edge b"></i><i class="mk-edge l"></i></div><div class="mk-caption">红框与计时只显示在屏幕上，不写进视频</div>`,
      `<div class="mk-rows"><div class="mk-row"><span>取景红框粗细</span><div class="mk-seg"><b>细 2</b><b class="on">标准 3.5</b><b>粗 6</b></div></div><div class="mk-row"><span>提示音风格</span><div class="mk-seg"><b class="on">双音</b><b>柔和</b><b>系统</b></div></div><div class="mk-row"><span>切换即试听</span><div class="mk-btn">开始提示音</div></div></div>`,
    ],
    quality: [
      `<div class="mk-stats"><div><strong>Q80</strong><span>默认智能画质 VBR</span></div><div><strong>BT.709</strong><span>色彩标记补全</span></div><div><strong>硬编</strong><span>优先，软编兜底</span></div></div>`,
      `<div class="mk-rows"><div class="mk-row"><span>帧率</span><div class="mk-seg"><b>30</b><b class="on">60</b><b>120</b><b>240</b></div></div><div class="mk-row"><span>编码</span><div class="mk-seg"><b class="on">H.264</b><b>HEVC</b></div></div><div class="mk-row"><span>码率</span><div class="mk-seg"><b class="on">智能画质</b><b>固定 Mbps</b></div></div></div>`,
    ],
    memory: [
      `<div class="mk-gauge"><div class="mk-gauge-num"><strong>回收</strong><span>停录、关设置、空闲时都会释放</span></div><div class="mk-bar"><i style="width:22%"></i></div><p>固定纹理池复用，不随录制时长涨内存</p></div>`,
      `<div class="mk-stats"><div><strong>1</strong><span>个 exe，右键即用</span></div><div><strong>0</strong><span>个运行时依赖</span></div><div><strong>0</strong><span>个常驻后台服务</span></div></div>`,
    ],
    ui: [
      `<div class="mk-keys"><kbd>PrtSc</kbd><span>开始 / 结束</span><kbd>Shift</kbd><span>+</span><kbd>PrtSc</kbd><span>暂停 / 继续</span></div><div class="mk-caption">点一下按钮，直接按新的组合键；保存前检测冲突</div>`,
      `<div class="mk-rows"><div class="mk-row"><span>停止键</span><div class="mk-seg"><b class="on">按一下</b><b>长按 0.5 秒</b><b>长按 0.8 秒</b><b>长按 1.2 秒</b></div></div><div class="mk-row"><span>录制目标</span><div class="mk-seg"><b class="on">全屏</b><b>窗口或区域</b><b>沿用上次</b></div></div></div>`,
    ],
    quiet: [
      `<div class="mk-rows"><div class="mk-row"><span>普通更新</span><div class="mk-seg"><b class="on">自动安装</b><b>只提示</b></div></div><div class="mk-row"><span>紧急更新</span><div class="mk-seg"><b class="on">立即更新</b><b>稍后</b></div></div><div class="mk-row"><span>录制中</span><div class="mk-seg"><b class="on">不弹更新窗</b></div></div></div>`,
      `<div class="mk-stats"><div><strong>0</strong><span>个账号与统计 SDK</span></div><div><strong>1</strong><span>个联网地址：GitHub 更新清单</span></div><div><strong>SHA-256</strong><span>下载后校验再替换</span></div></div>`,
    ],
  };

  // ---------- 主题：自动 / 浅色 / 深色，始终写明确的 data-theme ----------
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
    const meta = document.querySelector('meta[name="theme-color"]');
    if (meta) meta.setAttribute("content", actual === "dark" ? "#111316" : "#f4f2ec");
    if (!persist) return;
    try {
      if (next === "auto") localStorage.removeItem("recframe-theme");
      else localStorage.setItem("recframe-theme", next);
    } catch (e) {}
  }
  applyTheme(mode, false);
  if (media) {
    const onSystemChange = () => { if (mode === "auto") applyTheme("auto", false); };
    if (media.addEventListener) media.addEventListener("change", onSystemChange);
    else if (media.addListener) media.addListener(onSystemChange);
  }
  if (themeBtn) themeBtn.addEventListener("click", () => applyTheme(modes[(modes.indexOf(mode) + 1) % modes.length]));

  // ---------- 导航阴影 ----------
  if (topNav) {
    const onScroll = () => topNav.classList.toggle("is-scrolled", scrollY > 8);
    addEventListener("scroll", onScroll, { passive: true });
    onScroll();
  }

  // ---------- 首屏演示：状态机只有 空闲 / 录制 / 暂停 三种 ----------
  const win = document.getElementById("demo-window");
  const recBtn = document.getElementById("demo-rec-btn");
  const pauseBtn = document.getElementById("demo-pause-btn");
  const sceneBtn = document.getElementById("demo-scene-btn");
  const winTitle = document.getElementById("demo-win-title");
  const tallyLabel = document.getElementById("tally-label");
  const tallyTime = document.getElementById("tally-time");
  const scenes = Array.from(document.querySelectorAll(".scene-view"));
  const SCENE_ORDER = ["code", "article", "design"];
  const SCENE_TITLES = { code: "代码录屏", article: "文档录屏", design: "设计稿录屏" };
  let sceneIdx = 0;
  let state = "recording"; // recording | paused | idle
  let secs = 8;
  const fmt = (n) => String(n).padStart(2, "0");

  function paintDemo() {
    if (!win) return;
    const busy = state !== "idle";
    win.classList.toggle("is-recording", state === "recording");
    win.classList.toggle("is-paused", state === "paused");
    win.classList.toggle("is-idle", state === "idle");
    if (recBtn) recBtn.textContent = busy ? "结束演示" : "开始演示";
    if (pauseBtn) {
      pauseBtn.textContent = state === "paused" ? "继续" : "暂停";
      pauseBtn.disabled = !busy;
      pauseBtn.setAttribute("aria-disabled", busy ? "false" : "true");
    }
    if (tallyLabel) tallyLabel.textContent = state === "idle" ? "STBY" : state === "paused" ? "PAUSED" : "REC";
    if (tallyTime) tallyTime.textContent = state === "idle" ? "--:--" : `${fmt(Math.floor(secs / 60))}:${fmt(secs % 60)}`;
    if (winTitle) winTitle.textContent = SCENE_TITLES[SCENE_ORDER[sceneIdx]] || "代码录屏";
  }
  function showScene(idx) {
    sceneIdx = idx % SCENE_ORDER.length;
    const next = SCENE_ORDER[sceneIdx];
    scenes.forEach((el) => el.classList.toggle("is-active", (el.dataset.scene || "") === next));
    paintDemo();
  }
  setInterval(() => {
    if (state === "recording") secs += 1;
    paintDemo();
  }, 1000);
  if (recBtn) recBtn.addEventListener("click", () => {
    if (state === "idle") {
      state = "recording";
      secs = 0;
    } else {
      state = "idle";
      secs = 0;
    }
    paintDemo();
  });
  if (pauseBtn) pauseBtn.addEventListener("click", () => {
    if (state === "recording") state = "paused";
    else if (state === "paused") state = "recording";
    paintDemo();
  });
  if (sceneBtn) sceneBtn.addEventListener("click", () => showScene(sceneIdx + 1));
  showScene(0);

  // ---------- 特性标签 ----------
  const tabs = Array.from(document.querySelectorAll(".ftab"));
  const featureCard = document.getElementById("feature-card");
  const featureMock = document.getElementById("feature-mock");
  const featureTitle = document.getElementById("feature-title");
  const featureDesc = document.getElementById("feature-desc");
  const subPills = document.getElementById("sub-pills");
  let activeTab = "frame";
  let activeSub = 0;

  function renderFeature() {
    const m = SCENES[activeTab];
    if (!m) return;
    const sub = m.subs[activeSub] || m.subs[0];
    if (featureCard) featureCard.dataset.mode = activeTab;
    if (featureTitle) featureTitle.textContent = sub.title;
    if (featureDesc) featureDesc.textContent = sub.desc;
    if (featureMock) featureMock.innerHTML = MOCKS[activeTab] ? MOCKS[activeTab][Math.min(activeSub, MOCKS[activeTab].length - 1)] : "";
    if (subPills) {
      subPills.innerHTML = "";
      m.subs.forEach((it, i) => {
        const b = document.createElement("button");
        b.type = "button";
        b.className = "sub-pill" + (i === activeSub ? " is-active" : "");
        b.textContent = it.label;
        b.addEventListener("click", () => { activeSub = i; renderFeature(); });
        subPills.appendChild(b);
      });
    }
  }
  tabs.forEach((tab) => tab.addEventListener("click", () => {
    activeTab = tab.dataset.tab || "frame";
    activeSub = 0;
    tabs.forEach((t) => {
      const on = t === tab;
      t.classList.toggle("is-active", on);
      t.setAttribute("aria-selected", on ? "true" : "false");
    });
    renderFeature();
  }));
  renderFeature();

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
        const vEl = document.getElementById("release-version");
        if (vEl) vEl.textContent = "v" + version;
      }
      if (zip) document.querySelectorAll(".js-download").forEach((a) => { a.href = zip.browser_download_url; });
      const exeBtn = document.getElementById("download-exe");
      if (exeBtn && exe) exeBtn.href = exe.browser_download_url;
    })
    .catch(() => {});

  // ---------- 感谢墙：拖动 + 点击展开 ----------
  const strip = document.getElementById("thanks-strip");
  if (strip) {
    let down = false, startX = 0, startLeft = 0, moved = 0;
    strip.addEventListener("pointerdown", (e) => {
      if (e.pointerType === "touch") return;
      down = true; moved = 0; startX = e.clientX; startLeft = strip.scrollLeft;
      strip.classList.add("is-dragging");
      strip.setPointerCapture(e.pointerId);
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
    strip.querySelectorAll(".thanks-card").forEach((card) => {
      card.addEventListener("click", () => card.classList.toggle("is-open"));
      card.addEventListener("keydown", (e) => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); card.classList.toggle("is-open"); } });
    });
  }

  // ---------- 下载前提示 ----------
  const dlg = document.getElementById("dl-dialog");
  const dlgGo = document.getElementById("dl-dialog-go");
  let pendingHref = "";
  document.querySelectorAll(".js-download").forEach((a) => {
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

  // ---------- 感谢墙自动缓慢滚动，悬停或拖动暂停 ----------
  if (strip) {
    let dir = 1, hold = 0;
    const tick = () => {
      const max = strip.scrollWidth - strip.clientWidth;
      if (max > 4 && !strip.matches(":hover") && !strip.classList.contains("is-dragging") && hold <= Date.now()) {
        strip.scrollLeft += dir * 0.4;
        if (strip.scrollLeft >= max - 0.5) dir = -1;
        else if (strip.scrollLeft <= 0.5) dir = 1;
      }
      requestAnimationFrame(tick);
    };
    strip.addEventListener("pointerdown", () => { hold = Date.now() + 6000; });
    strip.addEventListener("touchstart", () => { hold = Date.now() + 6000; }, { passive: true });
    if (!(window.matchMedia && matchMedia("(prefers-reduced-motion: reduce)").matches)) requestAnimationFrame(tick);
  }
})();