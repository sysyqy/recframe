(() => {
  const root = document.documentElement;
  const topNav = document.getElementById("top-nav");
  const themeBtn = document.getElementById("theme-toggle");
  const themeLabel = document.getElementById("theme-label");

  const SCENES = {
    frame: {
      title: "取景与提示",
      img: "assets/preview-frame.webp",
      alt: "RECFrame QY 取景与提示设置页",
      subs: [
        { label: "四边红框", title: "四边红框，告诉你正在录哪一块", desc: "录制时屏幕四边亮起红框，右上角显示计时；暂停变琥珀色，停止时向中间收拢消失。默认不进入成片。" },
        { label: "粗细可选", title: "红框粗细三档，提示音可试听", desc: "细 1.5 像素、标准 2.5 像素、粗 4 像素。开始、暂停、继续、结束各有独立提示音。" },
      ],
    },
    quality: {
      title: "画质与体积",
      img: "assets/preview-general.webp",
      alt: "RECFrame QY 设置页",
      subs: [
        { label: "默认 Q80 VBR", title: "1080p60 录 10 秒约 4.48 MB", desc: "默认智能画质 VBR（Q80），H.264 与 HEVC 可选，关闭驱动柔化并补全 BT.709 色彩标记。文字边缘清楚，码率可自己填。" },
        { label: "4K 60 帧", title: "分辨率最高 4K，帧率 30 / 60 / 120 / 240", desc: "硬编优先，硬件编码器不可用时回退系统软件编码，核显和独显机器都能录。" },
      ],
    },
    memory: {
      title: "内存",
      img: "assets/preview-general.webp",
      alt: "RECFrame QY 常规设置页",
      subs: [
        { label: "录制约 39 MB", title: "录制约 39 MB，停录自动回收", desc: "固定纹理池加 GPU 直出 NV12。停止录制后释放编码器并回收工作集，保存好的 MP4 不受影响。" },
        { label: "615.0 KB 单文件", title: "615.0 KB，不套浏览器壳", desc: "纯 Rust，无运行时依赖，解压双击 RECFrame.exe 就能用。" },
      ],
    },
    ui: {
      title: "设置与快捷键",
      img: "assets/preview-hotkeys.webp",
      alt: "RECFrame QY 快捷键设置页",
      subs: [
        { label: "任意热键", title: "开始和暂停可设任意单键组合", desc: "点一下按钮再按组合键，实时检测两者冲突和系统占用，保存前就能看到结果。" },
        { label: "防误触", title: "停止键可选长按 0.8 秒确认", desc: "打游戏怕误触就打开长按确认，默认是按一下开、按一下关。" },
      ],
    },
    quiet: {
      title: "更新与隐私",
      img: "assets/preview-general.webp",
      alt: "RECFrame QY 设置页",
      subs: [
        { label: "更新可控", title: "普通更新可关，紧急更新必须处理", desc: "启动和每 6 小时读取 GitHub 更新清单。普通更新可以关闭自动安装；紧急修复会提示立即更新或稍后，不更新时暂停录制。" },
        { label: "只写本地", title: "录像只写本机，不上传", desc: "没有账号，没有统计。联网只访问 GitHub 检查更新，下载后用 SHA-256 校验。" },
      ],
    },
  };

  // ---------- Theme: auto / light / dark ----------
  const modes = ["auto", "light", "dark"];
  const labels = { auto: "自动", light: "浅色", dark: "深色" };
  let mode = "auto";
  try {
    const saved = localStorage.getItem("recframe-theme");
    if (modes.includes(saved)) mode = saved;
  } catch (e) {}
  function applyTheme(next) {
    mode = next;
    if (next === "auto") root.removeAttribute("data-theme");
    else root.setAttribute("data-theme", next);
    if (themeLabel) themeLabel.textContent = labels[next];
    if (themeBtn) themeBtn.title = next === "auto" ? "跟随系统" : labels[next];
    const meta = document.querySelector('meta[name="theme-color"]');
    const dark = next === "dark" || (next === "auto" && matchMedia("(prefers-color-scheme: dark)").matches);
    if (meta) meta.setAttribute("content", dark ? "#111316" : "#f4f2ec");
    try {
      if (next === "auto") localStorage.removeItem("recframe-theme");
      else localStorage.setItem("recframe-theme", next);
    } catch (e) {}
  }
  applyTheme(mode);
  if (themeBtn) themeBtn.addEventListener("click", () => applyTheme(modes[(modes.indexOf(mode) + 1) % modes.length]));

  // ---------- Nav shadow ----------
  if (topNav) {
    const onScroll = () => topNav.classList.toggle("is-scrolled", scrollY > 8);
    addEventListener("scroll", onScroll, { passive: true });
    onScroll();
  }

  // ---------- Hero demo ----------
  const win = document.getElementById("demo-window");
  const recBtn = document.getElementById("demo-rec-btn");
  const pauseBtn = document.getElementById("demo-pause-btn");
  const sceneBtn = document.getElementById("demo-scene-btn");
  const winTitle = document.getElementById("demo-win-title");
  const tallyLabel = document.getElementById("tally-label");
  const tallyTime = document.getElementById("tally-time");
  const scenes = Array.from(document.querySelectorAll(".scene-view"));
  const SCENE_ORDER = ["code", "article", "design"];
  let sceneIdx = 0;
  let recording = true;
  let paused = false;
  let secs = 8;
  const fmt = (n) => String(n).padStart(2, "0");

  function paintDemo() {
    if (!win) return;
    win.classList.toggle("is-recording", recording && !paused);
    win.classList.toggle("is-paused", recording && paused);
    if (recBtn) recBtn.textContent = recording ? "停止试录" : "开始试录";
    if (pauseBtn) pauseBtn.textContent = paused ? "继续" : "暂停";
    if (tallyLabel) tallyLabel.textContent = !recording ? "STBY" : paused ? "PAUSED" : "REC";
    if (tallyTime) tallyTime.textContent = !recording ? "--:--" : `${fmt(Math.floor(secs / 60))}:${fmt(secs % 60)}`;
    if (winTitle) winTitle.textContent = SCENES[sceneIdx] ? SCENES[sceneIdx].title : "代码录屏";
  }
  setInterval(() => { if (recording && !paused) secs += 1; paintDemo(); }, 1000);
  if (recBtn) recBtn.addEventListener("click", () => {
    recording = !recording;
    if (recording) { paused = false; secs = 0; }
    paintDemo();
  });
  if (pauseBtn) pauseBtn.addEventListener("click", () => { if (recording) { paused = !paused; paintDemo(); } });
  if (sceneBtn) sceneBtn.addEventListener("click", () => {
    sceneIdx = (sceneIdx + 1) % SCENE_ORDER.length;
    scenes.forEach((el) => el.classList.toggle("is-active", el.dataset.scene === SCENE_ORDER[sceneIdx]));
    paintDemo();
  });

  // ---------- Feature tabs ----------
  const tabs = Array.from(document.querySelectorAll(".ftab"));
  const featureCard = document.getElementById("feature-card");
  const featureImg = document.getElementById("feature-img");
  const featureTitle = document.getElementById("feature-title");
  const featureDesc = document.getElementById("feature-desc");
  const subPills = document.getElementById("sub-pills");
  let activeTab = "frame";
  let activeSub = 0;
  Object.values(SCENES).forEach((s) => { const im = new Image(); im.src = s.img; });

  function renderFeature() {
    const m = SCENES[activeTab];
    if (!m) return;
    const sub = m.subs[activeSub] || m.subs[0];
    if (featureCard) featureCard.dataset.mode = activeTab;
    if (featureTitle) featureTitle.textContent = sub.title;
    if (featureDesc) featureDesc.textContent = sub.desc;
    if (featureImg && featureImg.getAttribute("src") !== m.img) featureImg.src = m.img;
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

  // ---------- Latest release: links, size, download count (live, no session cache) ----------
  const REPO = "sysyqy/recframe";
  const fmtSize = (b) => b >= 1048576 ? (b / 1048576).toFixed(1) + " MB" : (b / 1024).toFixed(1) + " KB";
  fetch("https://api.github.com/repos/" + REPO + "/releases?per_page=30", { cache: "no-store", headers: { Accept: "application/vnd.github+json" } })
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
      const zipBtn = document.getElementById("download-zip");
      if (zipBtn && zip) {
        const span = zipBtn.querySelector("span");
        if (span) span.textContent = "下载 v" + version + " zip（" + fmtSize(zip.size) + "）";
      }
      const exeBtn = document.getElementById("download-exe");
      if (exeBtn && exe) {
        exeBtn.href = exe.browser_download_url;
        exeBtn.textContent = "只要 exe（" + fmtSize(exe.size) + "）";
      }
      let total = 0;
      releases.forEach((r) => (r.assets || []).forEach((a) => { total += Number(a.download_count || 0); }));
      const dlEl = document.getElementById("github-release-downloads");
      if (dlEl) dlEl.textContent = total > 0 ? total.toLocaleString("zh-CN") : "0";
    })
    .catch(() => {
      const dlEl = document.getElementById("github-release-downloads");
      if (dlEl && dlEl.textContent === "—") dlEl.textContent = "见 GitHub";
    });

  // ---------- Thanks strip: drag to scroll ----------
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
})();


