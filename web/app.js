(() => {
  const root = document.documentElement;
  const topNav = document.getElementById("top-nav");
  const themeBtn = document.getElementById("theme-toggle");

  const SCENES = {
    frame: {
      title: "取景与提示",
      img: "assets/preview-viewfinder.png",
      alt: "RecFrame 取景与提示设置页",
      subs: [
        { label: "屏幕边红框", title: "一眼看出在录，成片干干净净", desc: "屏幕四边亮起纯直角红框，暂停时平滑变成琥珀色。默认排除在录屏画面外，不会录进最终 MP4，也不挡鼠标点击。" },
        { label: "红框计时条", title: "轻巧的计时药丸，不抢画面", desc: "右上角只显示 REC 与时长，默认不进入成片；暂停时计时冻结，继续录制接着走。" },
      ],
    },
    quality: {
      title: "小体积不糊",
      img: "assets/preview-settings.png",
      alt: "RecFrame 画面与声音设置页",
      subs: [
        { label: "智能画质", title: "默认 Q80 VBR，文件小字也锐利", desc: "默认智能画质 VBR (Q80)，可选 HEVC 进一步省一半体积；关闭显卡驱动自动柔化并补全 BT.709 色彩标记。1080p60 10 秒 H.264 只有 4.48 MB。" },
        { label: "体积预估", title: "改码率前先看到每分钟多大", desc: "设置页会根据分辨率、帧率、编码和码率实时估算约多少 MB/分钟，不用先录一段再猜。" },
      ],
    },
    memory: {
      title: "低内存",
      img: "assets/architecture.svg",
      alt: "RecFrame GPU NV12 编码流程",
      subs: [
        { label: "帧池复用", title: "录制 39 MB，停录回 0.2 MB", desc: "固定大小纹理池加 GPU 直出 NV12，不再每次分配大缓冲；停止录制后自动修剪闲置内存和内部缓存，保存好的 MP4 不受影响。" },
        { label: "纯 Rust 单文件", title: "567.5 KB，不套浏览器壳", desc: "不依赖 Electron 或运行时安装，一个 exe 解压即用，托盘常驻几乎感觉不到它。" },
      ],
    },
    ui: {
      title: "简洁设置",
      img: "assets/preview-settings.png",
      alt: "RecFrame 设置页",
      subs: [
        { label: "自定义快捷键", title: "任意按键都能当全局热键", desc: "点一下按钮再按你要的组合；实时检测开始/暂停是否重复、是否被系统或其他程序占用，保存前就会告诉你。" },
        { label: "倒计时与码率", title: "倒计时 1–60 秒，看得到体积", desc: "倒计时不再是死选项，可自己填秒数；码率旁会实时显示当前配置每分钟约占多少 MB。" },
      ],
    },
    quiet: {
      title: "不打扰",
      img: "assets/preview-viewfinder.png",
      alt: "取景设置",
      subs: [
        { label: "左键不误触", title: "左键只开设置，不会不小心开录", desc: "托盘左键单击只打开设置，开录停录只响应你设的快捷键；启动、录制、保存全程无弹窗、无提示音。" },
        { label: "完全本地", title: "不联网，不上传", desc: "不查更新、不埋点、不登录账号；录像只写入你选的输出文件夹。" },
      ],
    },
  };

  // ---------- Theme ----------
  function applyTheme(theme) {
    root.setAttribute("data-theme", theme);
    try { localStorage.setItem("recframe-theme", theme); } catch {}
    const meta = document.querySelector('meta[name="theme-color"]');
    if (meta) meta.setAttribute("content", theme === "dark" ? "#111316" : "#f4f2ec");
  }
  if (themeBtn) {
    themeBtn.addEventListener("click", () => {
      const isDark = root.getAttribute("data-theme") === "dark" ||
        (!root.getAttribute("data-theme") && matchMedia("(prefers-color-scheme: dark)").matches);
      applyTheme(isDark ? "light" : "dark");
    });
  }

  // ---------- Nav shadow ----------
  if (topNav) {
    const onScroll = () => topNav.classList.toggle("is-scrolled", scrollY > 8);
    addEventListener("scroll", onScroll, { passive: true });
    onScroll();
  }

  // ---------- Hero demo: rec/pause/scene ----------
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
  let timerId = 0;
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
  function tick() {
    if (recording && !paused) { secs += 1; }
    paintDemo();
  }
  timerId = setInterval(tick, 1000);

  if (recBtn) recBtn.addEventListener("click", () => {
    recording = !recording;
    if (recording) { paused = false; secs = 0; }
    paintDemo();
  });
  if (pauseBtn) pauseBtn.addEventListener("click", () => {
    if (!recording) return;
    paused = !paused;
    paintDemo();
  });
  if (sceneBtn) sceneBtn.addEventListener("click", () => {
    sceneIdx = (sceneIdx + 1) % SCENE_ORDER.length;
    scenes.forEach((el) => el.classList.toggle("is-active", el.dataset.scene === SCENE_ORDER[sceneIdx]));
    paintDemo();
  });

  // ---------- Feature tabs with preloaded images (no flash) ----------
  const tabs = Array.from(document.querySelectorAll(".ftab"));
  const featureCard = document.getElementById("feature-card");
  const featureImg = document.getElementById("feature-img");
  const featureTitle = document.getElementById("feature-title");
  const featureDesc = document.getElementById("feature-desc");
  const subPills = document.getElementById("sub-pills");
  let activeTab = "frame";
  let activeSub = 0;

  // Preload all feature images once so switching tabs never flashes.
  Object.values(SCENES).forEach((s) => { const im = new Image(); im.src = s.img; });

  function renderFeature() {
    const m = SCENES[activeTab];
    if (!m) return;
    const sub = m.subs[activeSub] || m.subs[0];
    if (featureCard) featureCard.dataset.mode = activeTab;
    if (featureTitle) featureTitle.textContent = sub.title;
    if (featureDesc) featureDesc.textContent = sub.desc;
    if (featureImg) {
      featureImg.alt = m.alt;
      if (featureImg.getAttribute("src") !== m.img) featureImg.src = m.img;
      featureImg.classList.toggle("is-contain", m.img.endsWith(".svg"));
    }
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
  tabs.forEach((tab) => {
    tab.addEventListener("click", () => {
      activeTab = tab.dataset.tab || "frame";
      activeSub = 0;
      tabs.forEach((t) => {
        const on = t === tab;
        t.classList.toggle("is-active", on);
        t.setAttribute("aria-selected", on ? "true" : "false");
      });
      renderFeature();
    });
  });
  renderFeature();

  // ---------- Download count via GitHub API (no key, cached per session) ----------
  const dlEl = document.getElementById("github-release-downloads");
  if (dlEl) {
    const CACHE_KEY = "recframe-release-downloads";
    const renderDl = (n) => { dlEl.textContent = Number(n).toLocaleString("zh-CN"); };
    try {
      const cached = JSON.parse(sessionStorage.getItem(CACHE_KEY) || "null");
      if (cached && Date.now() - cached.t < 10 * 60 * 1000) renderDl(cached.n);
    } catch {}
    fetch("https://api.github.com/repos/sysyqy/recframe/releases", { headers: { Accept: "application/vnd.github+json" } })
      .then((r) => (r.ok ? r.json() : Promise.reject(new Error(String(r.status)))))
      .then((releases) => {
        if (!Array.isArray(releases)) throw new Error("bad payload");
        let total = 0;
        releases.forEach((rel) => (rel.assets || []).forEach((a) => {
          if (/\.zip$/i.test(a.name || "")) total += Number(a.download_count || 0);
        }));
        if (total > 0) {
          renderDl(total);
          try { sessionStorage.setItem(CACHE_KEY, JSON.stringify({ n: total, t: Date.now() })); } catch {}
        }
      })
      .catch(() => {
        if (dlEl.textContent === "—") dlEl.textContent = "见 GitHub";
      });
  }

  // Busuanzi script injects #busuanzi_value_site_uv; if unreachable, keep the container clean.
  const bzWrap = document.getElementById("busuanzi_container_site_uv");
  if (bzWrap) {
    let tries = 0;
    const timer = setInterval(() => {
      tries += 1;
      const v = document.getElementById("busuanzi_value_site_uv");
      if (v && v.textContent && v.textContent.trim() && v.textContent.trim() !== "—") {
        clearInterval(timer);
      } else if (tries > 30) {
        bzWrap.style.display = "none";
        clearInterval(timer);
      }
    }, 400);
  }
})();
