(() => {
  "use strict";

  /* ---------- 主题：自动 / 浅色 / 深色 ---------- */

  const themeBtn = document.getElementById("theme-toggle");
  const themeModes = ["auto", "light", "dark"];
  const themeLabels = { auto: "自动", light: "浅色", dark: "深色" };
  const themeKey = "recframe-theme";

  function applyTheme(mode) {
    if (mode === "light" || mode === "dark") {
      document.documentElement.dataset.theme = mode;
    } else {
      delete document.documentElement.dataset.theme;
    }
    if (themeBtn) {
      themeBtn.textContent = themeLabels[mode];
      themeBtn.title = mode === "auto" ? "跟随系统（点击切换）" : themeLabels[mode] + "（点击切换）";
    }
  }

  let themeMode = "auto";
  try {
    const saved = localStorage.getItem(themeKey);
    if (themeModes.includes(saved)) themeMode = saved;
  } catch (_) {}
  applyTheme(themeMode);

  if (themeBtn) {
    themeBtn.addEventListener("click", () => {
      themeMode = themeModes[(themeModes.indexOf(themeMode) + 1) % themeModes.length];
      applyTheme(themeMode);
      try {
        if (themeMode === "auto") localStorage.removeItem(themeKey);
        else localStorage.setItem(themeKey, themeMode);
      } catch (_) {}
    });
  }

  /* ---------- 昼夜壁纸：按本地时区估算日落 ---------- */

  // 时区到代表性经纬度，只用来算当地日落时间。
  const zoneCoords = {
    "Asia/Shanghai": [31.23, 121.47], "Asia/Chongqing": [29.56, 106.55], "Asia/Urumqi": [43.83, 87.62],
    "Asia/Harbin": [45.75, 126.65], "Asia/Hong_Kong": [22.32, 114.17], "Asia/Macau": [22.20, 113.55],
    "Asia/Taipei": [25.03, 121.57], "Asia/Tokyo": [35.68, 139.69], "Asia/Seoul": [37.57, 126.98],
    "Asia/Singapore": [1.35, 103.82], "Asia/Kuala_Lumpur": [3.14, 101.69], "Asia/Bangkok": [13.76, 100.50],
    "Asia/Jakarta": [-6.20, 106.85], "Asia/Manila": [14.60, 120.98], "Asia/Ho_Chi_Minh": [10.82, 106.63],
    "Asia/Kolkata": [28.61, 77.21], "Asia/Calcutta": [22.57, 88.36], "Asia/Dubai": [25.20, 55.27],
    "Asia/Riyadh": [24.71, 46.68], "Asia/Istanbul": [41.01, 28.98], "Asia/Karachi": [24.86, 67.01],
    "Asia/Dhaka": [23.81, 90.41], "Asia/Kathmandu": [27.72, 85.32], "Asia/Almaty": [43.24, 76.89],
    "Europe/London": [51.51, -0.13], "Europe/Dublin": [53.35, -6.26], "Europe/Lisbon": [38.72, -9.14],
    "Europe/Madrid": [40.42, -3.70], "Europe/Paris": [48.86, 2.35], "Europe/Berlin": [52.52, 13.40],
    "Europe/Amsterdam": [52.37, 4.90], "Europe/Brussels": [50.85, 4.35], "Europe/Zurich": [47.38, 8.54],
    "Europe/Rome": [41.90, 12.50], "Europe/Vienna": [48.21, 16.37], "Europe/Prague": [50.08, 14.44],
    "Europe/Warsaw": [52.23, 21.01], "Europe/Stockholm": [59.33, 18.07], "Europe/Oslo": [59.91, 10.75],
    "Europe/Copenhagen": [55.68, 12.57], "Europe/Helsinki": [60.17, 24.94], "Europe/Athens": [37.98, 23.73],
    "Europe/Moscow": [55.76, 37.62], "Europe/Kiev": [50.45, 30.52], "Europe/Kyiv": [50.45, 30.52],
    "Europe/Bucharest": [44.43, 26.10], "Europe/Budapest": [47.50, 19.04],
    "America/New_York": [40.71, -74.01], "America/Chicago": [41.88, -87.63], "America/Denver": [39.74, -104.99],
    "America/Phoenix": [33.45, -112.07], "America/Los_Angeles": [34.05, -118.24], "America/Vancouver": [49.28, -123.12],
    "America/Toronto": [43.65, -79.38], "America/Mexico_City": [19.43, -99.13], "America/Chicago ": [41.88, -87.63],
    "America/Sao_Paulo": [-23.55, -46.63], "America/Argentina/Buenos_Aires": [-34.60, -58.38],
    "America/Bogota": [4.71, -74.07], "America/Lima": [-12.05, -77.04], "America/Santiago": [-33.45, -70.67],
    "Australia/Sydney": [-33.87, 151.21], "Australia/Melbourne": [-37.81, 144.96], "Australia/Brisbane": [-27.47, 153.03],
    "Australia/Perth": [-31.95, 115.86], "Pacific/Auckland": [-36.85, 174.76],
    "Africa/Cairo": [30.04, 31.24], "Africa/Johannesburg": [-26.20, 28.05], "Africa/Lagos": [6.52, 3.38],
    "Africa/Nairobi": [-1.29, 36.82],
  };

  function localZone() {
    try { return Intl.DateTimeFormat().resolvedOptions().timeZone || ""; } catch (_) { return ""; }
  }

  // 简化的日落时刻计算（度），返回当地分钟数；算不出来返回 null。
  function sunsetMinutes(now, lat, lng) {
    const rad = Math.PI / 180;
    const start = Date.UTC(now.getFullYear(), 0, 1);
    const day = Math.floor((Date.UTC(now.getFullYear(), now.getMonth(), now.getDate()) - start) / 86400000) + 1;
    const gamma = (2 * Math.PI / 365) * (day - 1 + 0.5);
    const eqtime = 229.18 * (0.000075 + 0.001868 * Math.cos(gamma) - 0.032077 * Math.sin(gamma)
      - 0.014615 * Math.cos(2 * gamma) - 0.040849 * Math.sin(2 * gamma));
    const decl = 0.006918 - 0.399912 * Math.cos(gamma) + 0.070257 * Math.sin(gamma)
      - 0.006758 * Math.cos(2 * gamma) + 0.000907 * Math.sin(2 * gamma)
      - 0.002697 * Math.cos(3 * gamma) + 0.00148 * Math.sin(3 * gamma);
    const zen = 90.833 * rad;
    const cosH = (Math.cos(zen) - Math.sin(lat * rad) * Math.sin(decl)) / (Math.cos(lat * rad) * Math.cos(decl));
    if (cosH < -1 || cosH > 1) return null; // 极昼或极夜
    const hourAngle = Math.acos(cosH) / rad;
    const utcMinutes = 720 - 4 * (lng - hourAngle) - eqtime;
    const offset = -now.getTimezoneOffset();
    let local = utcMinutes + offset;
    local = ((local % 1440) + 1440) % 1440;
    return { sunset: local, sunrise: ((local - 2 * (hourAngle * 4)) % 1440 + 1440) % 1440 };
  }

  let wallpaperTimer = null;
  function updateWallpaper() {
    const now = new Date();
    const minutes = now.getHours() * 60 + now.getMinutes();
    let isNight;
    const coord = zoneCoords[localZone()];
    let sun = null;
    if (coord) sun = sunsetMinutes(now, coord[0], coord[1]);
    if (sun) {
      const sunrise = sun.sunrise;
      const sunset = sun.sunset;
      // 日落之后到次日日出之前算夜里；处理跨午夜的情况。
      isNight = sunset > sunrise ? (minutes >= sunset || minutes < sunrise) : (minutes >= sunset && minutes < sunrise);
    } else {
      isNight = minutes >= 18 * 60 || minutes < 6 * 60;
    }
    document.body.classList.toggle("is-night", isNight);
    if (wallpaperTimer) clearTimeout(wallpaperTimer);
    wallpaperTimer = setTimeout(updateWallpaper, 60000);
  }
  updateWallpaper();

  /* ---------- 试录演示 ---------- */

  const stage = document.querySelector(".demo-stage");
  if (stage) {
    const mainBtn = stage.parentElement.querySelector("[data-demo-main]");
    const pauseBtn = stage.parentElement.querySelector("[data-demo-pause]");
    const stopBtn = stage.parentElement.querySelector("[data-demo-stop]");
    const hudLabel = stage.querySelector("[data-hud-label]");
    const hudTime = stage.querySelector("[data-hud-time]");
    const toast = stage.querySelector("[data-demo-toast]");

    let state = "idle";
    let elapsed = 0;
    let ticker = null;
    let stopTimer = null;
    let toastTimer = null;

    const fmt = (s) => {
      const m = String(Math.floor(s / 60)).padStart(2, "0");
      const r = String(s % 60).padStart(2, "0");
      return m + ":" + r;
    };

    function setToast(text) {
      if (!toast) return;
      toast.textContent = text;
      toast.classList.add("show");
      if (toastTimer) clearTimeout(toastTimer);
      toastTimer = setTimeout(() => toast.classList.remove("show"), 2600);
    }

    function clearTicker() {
      if (ticker) { clearInterval(ticker); ticker = null; }
    }

    function render() {
      stage.dataset.state = state;
      if (state === "idle") {
        mainBtn.textContent = "开始试录";
        mainBtn.disabled = false;
        pauseBtn.textContent = "暂停";
        pauseBtn.disabled = true;
        stopBtn.disabled = true;
        hudLabel.textContent = "待机";
        hudTime.textContent = "00:00";
      } else if (state === "recording") {
        mainBtn.textContent = "停止试录";
        mainBtn.disabled = false;
        pauseBtn.textContent = "暂停";
        pauseBtn.disabled = false;
        stopBtn.disabled = false;
        hudLabel.textContent = "录制中";
        hudTime.textContent = fmt(elapsed);
      } else if (state === "paused") {
        mainBtn.textContent = "停止试录";
        mainBtn.disabled = false;
        pauseBtn.textContent = "继续";
        pauseBtn.disabled = false;
        stopBtn.disabled = false;
        hudLabel.textContent = "已暂停";
        hudTime.textContent = fmt(elapsed);
      } else if (state === "stopping") {
        mainBtn.disabled = true;
        pauseBtn.disabled = true;
        stopBtn.disabled = true;
        hudLabel.textContent = "收拢中";
      }
    }

    function startRecording() {
      elapsed = 0;
      state = "recording";
      clearTicker();
      ticker = setInterval(() => {
        if (state === "recording") {
          elapsed += 1;
          hudTime.textContent = fmt(elapsed);
        }
      }, 1000);
      render();
    }

    function stopRecording() {
      if (state !== "recording" && state !== "paused") return;
      clearTicker();
      state = "stopping";
      render();
      if (stopTimer) clearTimeout(stopTimer);
      stopTimer = setTimeout(() => {
        state = "idle";
        render();
        setToast("演示结束：没有生成文件，这里只演示界面");
      }, 620);
    }

    mainBtn.addEventListener("click", () => {
      if (state === "idle") {
        startRecording();
      } else if (state === "recording" || state === "paused") {
        stopRecording();
      }
    });

    pauseBtn.addEventListener("click", () => {
      if (state === "recording") {
        state = "paused";
        render();
      } else if (state === "paused") {
        state = "recording";
        render();
      }
    });

    stopBtn.addEventListener("click", stopRecording);

    document.querySelectorAll(".seg").forEach((seg) => {
      seg.addEventListener("click", (ev) => {
        const btn = ev.target.closest("button");
        if (!btn) return;
        seg.querySelectorAll("button").forEach((b) => b.classList.toggle("on", b === btn));
        const key = seg.dataset.seg;
        if (key === "border") stage.dataset.border = btn.dataset.value;
        if (key === "target") stage.dataset.target = btn.dataset.value;
      });
    });

    stage.dataset.border = "normal";
    stage.dataset.target = "full";
    render();
  }

  /* ---------- 下载信息与统计（实时读取 GitHub API，不缓存） ---------- */

  const REPO = "sysyqy/recframe";
  const fallbackZip = "https://github.com/" + REPO + "/releases/latest";
  const fallbackExe = fallbackZip;

  function setText(sel, text) {
    document.querySelectorAll(sel).forEach((el) => { el.textContent = text; });
  }

  function formatSize(bytes) {
    if (!bytes) return "";
    if (bytes < 1024 * 1024) return (bytes / 1024).toFixed(bytes < 10240 ? 1 : 0) + " KB";
    return (bytes / 1024 / 1024).toFixed(1) + " MB";
  }

  async function loadRelease() {
    try {
      const res = await fetch("https://api.github.com/repos/" + REPO + "/releases?per_page=30", {
        cache: "no-store",
        headers: { Accept: "application/vnd.github+json" },
      });
      if (!res.ok) return;
      const releases = await res.json();
      if (!Array.isArray(releases) || releases.length === 0) return;
      const latest = releases.find((r) => !r.draft) || releases[0];
      const version = String(latest.tag_name || "").replace(/^v/, "");
      if (version) setText("[data-version]", version);

      const assets = latest.assets || [];
      const zip = assets.find((a) => /\.zip$/i.test(a.name));
      const exe = assets.find((a) => /\.exe$/i.test(a.name));
      if (zip && zip.browser_download_url) {
        document.querySelectorAll("[data-download-zip]").forEach((a) => { a.href = zip.browser_download_url; });
      }
      if (exe && exe.browser_download_url) {
        document.querySelectorAll("[data-download-exe]").forEach((a) => { a.href = exe.browser_download_url; });
      }
      const sizeSource = exe || zip;
      if (sizeSource && sizeSource.size) {
        const label = "约 " + formatSize(sizeSource.size);
        setText("[data-exe-size]", label);
      }

      let total = 0;
      releases.forEach((r) => (r.assets || []).forEach((a) => { total += Number(a.download_count) || 0; }));
      const countEl = document.querySelector("[data-download-count]");
      if (countEl && total > 0) {
        countEl.textContent = "GitHub 实时统计：各版本累计下载 " + total + " 次";
        countEl.hidden = false;
      }
    } catch (_) {}
  }
  loadRelease();

  document.querySelectorAll("[data-download-zip]").forEach((a) => { if (!a.getAttribute("href")) a.href = fallbackZip; });
  document.querySelectorAll("[data-download-exe]").forEach((a) => { if (!a.getAttribute("href")) a.href = fallbackExe; });

  /* ---------- 弹窗 ---------- */

  let lastFocus = null;

  function openModal(modal) {
    if (!modal) return;
    lastFocus = document.activeElement;
    modal.hidden = false;
    document.body.style.overflow = "hidden";
    const btn = modal.querySelector(".modal-close");
    if (btn) btn.focus();
  }

  function closeModal(modal) {
    if (!modal) return;
    modal.hidden = true;
    document.body.style.overflow = "";
    if (lastFocus && typeof lastFocus.focus === "function") lastFocus.focus();
  }

  document.querySelectorAll(".js-open-download").forEach((btn) => {
    btn.addEventListener("click", () => openModal(document.getElementById("download-modal")));
  });

  document.querySelectorAll(".modal").forEach((modal) => {
    modal.addEventListener("click", (ev) => {
      if (ev.target.closest("[data-close-modal]")) closeModal(modal);
    });
  });

  document.addEventListener("keydown", (ev) => {
    if (ev.key === "Escape") {
      document.querySelectorAll(".modal:not([hidden])").forEach(closeModal);
    }
  });

  /* ---------- 感谢用户 ---------- */

  // 只记录真实的反馈人。新反馈确认后再往这里加。
  const thanksList = [
    {
      name: "SYSYQY",
      tag: "作者",
      source: "作者本人",
      version: "0.5.0",
      type: "开发与维护",
      text: "做了这个软件，写了官网、更新机制和文档。",
      detail: "写代码、做设置界面、修 bug，平时在 GitHub 和微信里收反馈。",
    },
    {
      name: "储总",
      tag: "微信",
      source: "微信",
      version: "0.4.0",
      type: "功能建议",
      text: "设置页改了存储路径后没有提醒要不要保存。",
      detail: "在 0.4.0 反馈：设置页改了保存目录，没点保存就关掉窗口，后面录完找不到文件。现在改保存目录会弹窗确认，带着未保存改动关窗口也会问。",
    },
  ];

  const track = document.querySelector("[data-thanks-track]");
  const viewport = document.querySelector(".thanks-viewport");
  const dotsBox = document.querySelector("[data-thanks-dots]");
  const thanksModal = document.getElementById("thanks-modal");

  if (track && viewport) {
    thanksList.forEach((item, idx) => {
      const card = document.createElement("button");
      card.type = "button";
      card.className = "thanks-card";
      card.dataset.index = String(idx);

      const avatar = document.createElement("span");
      avatar.className = "thanks-avatar";
      avatar.textContent = item.name.slice(0, 1).toUpperCase();

      const body = document.createElement("span");
      body.className = "thanks-body";

      const nameRow = document.createElement("span");
      nameRow.className = "thanks-name";
      nameRow.textContent = item.name;
      const tag = document.createElement("span");
      tag.className = "thanks-tag";
      tag.textContent = item.tag;
      nameRow.appendChild(tag);

      const meta = document.createElement("span");
      meta.className = "thanks-meta";
      meta.textContent = "v" + item.version + " · " + item.type + " · 来源：" + item.source;

      const text = document.createElement("span");
      text.className = "thanks-text";
      text.textContent = item.text;

      body.append(nameRow, meta, text);
      card.append(avatar, body);
      card.addEventListener("click", () => openThanks(item));
      track.appendChild(card);

      if (dotsBox) {
        const dot = document.createElement("button");
        dot.type = "button";
        dot.setAttribute("aria-label", "查看第 " + (idx + 1) + " 位用户");
        dot.addEventListener("click", () => {
          card.scrollIntoView({ behavior: "smooth", inline: "start", block: "nearest" });
        });
        dotsBox.appendChild(dot);
      }
    });

    function openThanks(item) {
      if (!thanksModal) return;
      thanksModal.querySelector("[data-thanks-source]").textContent = "来源：" + item.source;
      thanksModal.querySelector("[data-thanks-name]").textContent = item.name;
      thanksModal.querySelector("[data-thanks-version]").textContent = "v" + item.version;
      thanksModal.querySelector("[data-thanks-type]").textContent = item.type;
      thanksModal.querySelector("[data-thanks-content]").textContent = item.detail;
      openModal(thanksModal);
    }

    // 自动缓慢滑动，悬停或触摸时暂停；到尽头往回滑。
    let paused = false;
    let dir = 1;
    let last = 0;
    viewport.addEventListener("pointerenter", () => { paused = true; });
    viewport.addEventListener("pointerleave", () => { paused = false; });
    viewport.addEventListener("touchstart", () => { paused = true; }, { passive: true });
    viewport.addEventListener("touchend", () => { paused = false; }, { passive: true });

    function updateDots() {
      if (!dotsBox) return;
      const cards = Array.from(track.children);
      const vpLeft = viewport.getBoundingClientRect().left;
      let best = 0;
      let bestDist = Infinity;
      cards.forEach((c, i) => {
        const d = Math.abs(c.getBoundingClientRect().left - vpLeft);
        if (d < bestDist) { bestDist = d; best = i; }
      });
      Array.from(dotsBox.children).forEach((d, i) => d.classList.toggle("on", i === best));
    }

    function autoScroll(ts) {
      if (!last) last = ts;
      const dt = Math.min(ts - last, 64);
      last = ts;
      const max = viewport.scrollWidth - viewport.clientWidth;
      if (max > 4 && !paused && !document.hidden) {
        const next = viewport.scrollLeft + dir * 0.022 * dt;
        if (next >= max) { dir = -1; viewport.scrollLeft = max; }
        else if (next <= 0) { dir = 1; viewport.scrollLeft = 0; }
        else { viewport.scrollLeft = next; }
      }
      requestAnimationFrame(autoScroll);
    }
    requestAnimationFrame(autoScroll);

    viewport.addEventListener("scroll", () => { requestAnimationFrame(updateDots); }, { passive: true });
    updateDots();
  }

  /* ---------- 入场动效：只做轻微上浮，尊重减少动效设置 ---------- */

  const reduceMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  if (!reduceMotion && "IntersectionObserver" in window) {
    const targets = document.querySelectorAll(".feature-card, .why-grid article, .privacy-grid > div, .download-card, .compare-table");
    targets.forEach((el) => el.classList.add("reveal"));
    const io = new IntersectionObserver((entries, obs) => {
      entries.forEach((entry) => {
        if (entry.isIntersecting) {
          entry.target.classList.add("in");
          obs.unobserve(entry.target);
        }
      });
    }, { rootMargin: "0px 0px -8% 0px", threshold: 0.06 });
    targets.forEach((el) => io.observe(el));
    // 兜底：任何原因导致观察器没触发，1.2 秒后也要显示出来。
    setTimeout(() => targets.forEach((el) => el.classList.add("in")), 1200);
  }
})();
