(() => {
  const root = document.documentElement;
  const topNav = document.getElementById("top-nav");
  const themeBtn = document.getElementById("theme-toggle");

  // 主题切换：优先读取用户手动选择，默认跟随系统
  const getEffectiveTheme = () => {
    const explicit = root.getAttribute("data-theme");
    if (explicit === "light" || explicit === "dark") return explicit;
    return window.matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
  };

  if (themeBtn) {
    themeBtn.addEventListener("click", () => {
      const next = getEffectiveTheme() === "dark" ? "light" : "dark";
      root.setAttribute("data-theme", next);
      try {
        localStorage.setItem("recframe-theme", next);
      } catch {}
    });
  }

  // 顶栏滚动毛玻璃
  const syncNav = () => {
    if (!topNav) return;
    topNav.classList.toggle("is-scrolled", window.scrollY > 12);
  };
  window.addEventListener("scroll", syncNav, { passive: true });
  syncNav();

  // Hero 交互取景窗：试录 / 暂停 / 换个画面
  const demoWindow = document.getElementById("demo-window");
  const btnRec = document.getElementById("demo-rec-btn");
  const btnPause = document.getElementById("demo-pause-btn");
  const btnScene = document.getElementById("demo-scene-btn");
  const winTitle = document.getElementById("demo-win-title");
  const tallyLabel = document.getElementById("tally-label");
  const tallyTime = document.getElementById("tally-time");
  const sceneViews = Array.from(document.querySelectorAll(".scene-view"));

  const scenes = [
    { key: "code", title: "代码录屏" },
    { key: "article", title: "网页阅读" },
    { key: "design", title: "实测对比" }
  ];
  let sceneIndex = 0;
  let mode = "recording"; // 默认展示纯直角索尼红框录制态，可随时点击打断
  let elapsed = 8;
  let timer = null;

  const fmt = (sec) => {
    const m = Math.floor(sec / 60);
    const s = sec % 60;
    return `${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
  };

  const startTimer = () => {
    if (timer) clearInterval(timer);
    timer = window.setInterval(() => {
      if (mode === "recording") {
        elapsed += 1;
        if (tallyTime) tallyTime.textContent = fmt(elapsed);
      }
    }, 1000);
  };

  const syncDemo = () => {
    if (!demoWindow) return;
    demoWindow.classList.toggle("is-recording", mode === "recording");
    demoWindow.classList.toggle("is-paused", mode === "paused");
    if (tallyLabel) tallyLabel.textContent = mode === "paused" ? "PAUSED" : "REC";
    if (tallyTime) tallyTime.textContent = fmt(elapsed);
    if (btnRec) {
      btnRec.textContent = mode === "idle" ? "按 PrtSc 试录" : "停止试录";
    }
    if (btnPause) {
      btnPause.disabled = mode === "idle";
      btnPause.textContent = mode === "paused" ? "继续" : "暂停";
    }
  };

  if (btnRec) {
    btnRec.addEventListener("click", () => {
      if (mode === "idle") {
        mode = "recording";
        elapsed = 0;
        startTimer();
      } else {
        mode = "idle";
        elapsed = 0;
        if (timer) {
          clearInterval(timer);
          timer = null;
        }
      }
      syncDemo();
    });
  }

  if (btnPause) {
    btnPause.addEventListener("click", () => {
      if (mode === "recording") mode = "paused";
      else if (mode === "paused") mode = "recording";
      syncDemo();
    });
  }

  if (btnScene) {
    btnScene.addEventListener("click", () => {
      sceneIndex = (sceneIndex + 1) % scenes.length;
      const cur = scenes[sceneIndex];
      sceneViews.forEach((el) => {
        el.classList.toggle("is-active", el.dataset.scene === cur.key);
      });
      if (winTitle) winTitle.textContent = cur.title;
    });
  }

  syncDemo();
  startTimer();

  // 功能特性双层切换
  const featureData = {
    frame: {
      img: "assets/preview-viewfinder.png",
      contain: false,
      alt: "RecFrame 取景与提示设置页",
      subs: [
        {
          label: "纯直角红框",
          title: "一眼看出在录，成片干干净净",
          desc: "屏幕四边亮起纯直角红框，暂停时平滑变成琥珀色。默认排除在录屏画面外，不会录进最终 MP4，也不挡鼠标点击。"
        },
        {
          label: "迷你计时",
          title: "右上角一个小角标就够了",
          desc: "只显示录制状态与时长，默认鼠标穿透，不用忍受挡住标签页的臃肿工具栏。"
        }
      ]
    },
    quality: {
      img: "assets/architecture.svg",
      contain: true,
      alt: "RecFrame GPU NV12 编码流程",
      subs: [
        {
          label: "体积小",
          title: "静止自动省码率，不再动辄几十 MB",
          desc: "默认开启智能画质 VBR 与可选硬件 HEVC，1080p60 录 10 秒 H.264 只要 4.48 MB，HEVC 5 秒 2.19 MB。"
        },
        {
          label: "字不糊",
          title: "关掉显卡驱动柔化，代码边缘清楚",
          desc: "直接禁用 D3D11 自动降噪柔化并补齐 BT.709 色彩标记，录网页、文档和代码窗口不发灰不发糊。"
        }
      ]
    },
    memory: {
      img: "assets/architecture.svg",
      contain: true,
      alt: "RecFrame 低内存与缓冲回收流程",
      subs: [
        {
          label: "567.5 KB",
          title: "绿色单文件，解压就能用",
          desc: "纯 Rust 原生编译，不套浏览器壳，不装任何运行库。下载下来的便携包只有 316 KB。"
        },
        {
          label: "自动释放",
          title: "录完内存直接回落到 0.2 MB",
          desc: "缓冲池收紧到 2 槽，停录即刻释放编码器并修剪自身工作集，平时挂在后台几乎感受不到。"
        }
      ]
    },
    ui: {
      img: "assets/preview-settings.png",
      contain: false,
      alt: "RecFrame 原生设置页面",
      subs: [
        {
          label: "一页配清",
          title: "常用设置全在一个清爽窗口里",
          desc: "保存目录、快捷键、屏幕或区域框选、帧率、分辨率、编码格式和是否录鼠标光标，一眼就能找到。"
        },
        {
          label: "音频混音",
          title: "系统声音和麦克风分开开关",
          desc: "双路采集静音不卡死，开录和停录配轻量合成提示音，不串音不刺耳。"
        }
      ]
    },
    quiet: {
      img: "assets/preview-viewfinder.png",
      contain: false,
      alt: "RecFrame 托盘与静音设置",
      subs: [
        {
          label: "不误触",
          title: "左键托盘只开设置，不再误录",
          desc: "取消单击和双击托盘触发录屏。想开始或停止只按你自己的快捷键，默认是 PrtSc。"
        },
        {
          label: "零弹窗",
          title: "没有气泡弹窗和系统“咚咚”声",
          desc: "后台启动预热编码器，正常开始、暂停、保存全静音，只在真的出错时安静提醒。"
        }
      ]
    }
  };

  const fTabs = Array.from(document.querySelectorAll(".ftab"));
  const fCard = document.getElementById("feature-card");
  const subPills = document.getElementById("sub-pills");
  const fTitle = document.getElementById("feature-title");
  const fDesc = document.getElementById("feature-desc");
  const fImg = document.getElementById("feature-img");

  const renderFeature = (tabKey, subIndex = 0) => {
    const data = featureData[tabKey];
    if (!data || !fCard || !subPills) return;
    fCard.setAttribute("data-mode", tabKey);
    fTabs.forEach((btn) => {
      const on = btn.dataset.tab === tabKey;
      btn.classList.toggle("is-active", on);
      btn.setAttribute("aria-selected", on ? "true" : "false");
    });

    subPills.innerHTML = data.subs
      .map(
        (sub, i) =>
          `<button type="button" class="sub-pill${i === subIndex ? " is-active" : ""}" data-sub="${i}">${sub.label}</button>`
      )
      .join("");

    const activeSub = data.subs[subIndex] || data.subs[0];
    if (fTitle) fTitle.textContent = activeSub.title;
    if (fDesc) fDesc.textContent = activeSub.desc;
    if (fImg) {
      fImg.src = data.img;
      fImg.alt = data.alt;
      fImg.classList.toggle("fit-dark", Boolean(data.contain));
    }

    subPills.querySelectorAll(".sub-pill").forEach((pill) => {
      pill.addEventListener("click", () => {
        const idx = Number(pill.dataset.sub) || 0;
        renderFeature(tabKey, idx);
      });
    });
  };

  fTabs.forEach((btn) => {
    btn.addEventListener("click", () => {
      renderFeature(btn.dataset.tab, 0);
    });
  });

  renderFeature("frame", 0);
})();
