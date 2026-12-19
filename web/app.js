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
    { key: "code", title: "pipeline.rs" },
    { key: "article", title: "RecFrame · 简介" },
    { key: "design", title: "1080p60 预览" }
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
      alt: "RecFrame 纯直角红框与外观设置页",
      subs: [
        {
          label: "四边独立红框",
          title: "纯直角贴边红框，随时打断",
          desc: "用 4 条独立纯色 Win32 边缘窗口代替全屏位图缓冲，不占显存。展开、收束与暂停变色按指数阻尼平滑过渡，任意时刻操作都不卡顿。"
        },
        {
          label: "迷你计时胶囊",
          title: "不挡视线的右上角 Tally",
          desc: "只保留紧凑的 REC 00:00 计时指示，默认鼠标穿透并通过 WDA_EXCLUDEFROMCAPTURE 排除在录像之外。"
        }
      ]
    },
    quality: {
      img: "assets/architecture.svg",
      contain: true,
      alt: "RecFrame GPU NV12 零拷贝硬件编码管线",
      subs: [
        {
          label: "智能画质 VBR",
          title: "静止省码率，文字边缘锐利",
          desc: "默认开启 Quality VBR（Q80）与 CABAC 熵编码，静止桌面自动压低码率，滚动与动态画面依然清晰流畅。"
        },
        {
          label: "BT.709 与 HEVC",
          title: "关闭驱动柔化，告别发糊",
          desc: "显式关闭 D3D11 驱动自动降噪柔化并补全 BT.709 色彩标记，同时可选硬件 H.265/HEVC，1080p60 5 秒仅 2.19 MB。"
        }
      ]
    },
    memory: {
      img: "assets/architecture.svg",
      contain: true,
      alt: "RecFrame 低内存与缓冲回收架构",
      subs: [
        {
          label: "567.5 KB 单文件",
          title: "绿色解压即用，不装任何运行时",
          desc: "纯 Rust 原生编写，没有 WebView 或跨平台框架包袱。开启体积优化与 LTO 后，主程序压缩包仅 316 KB。"
        },
        {
          label: "自动修剪内存",
          title: "录制 39 MB，停录回到 0.2 MB",
          desc: "帧缓冲池收紧至 2 槽，停录即显式释放编码器并修剪工作集，句柄数大幅精简，常驻后台几乎无感。"
        }
      ]
    },
    ui: {
      img: "assets/preview-settings.png",
      contain: false,
      alt: "RecFrame 原生 Win32 录制与编码设置页",
      subs: [
        {
          label: "原生设置窗口",
          title: "常用选项一页配清",
          desc: "覆盖输出目录、自定义快捷键、目标显示器或区域框选、帧率、分辨率、编码格式、码率与鼠标光标开关。"
        },
        {
          label: "灵活双路混音",
          title: "系统声音与麦克风各自分离",
          desc: "WASAPI 双路采集静音不阻塞，配合纯内存合成微提示音，开录与停录反馈干净利落不串音。"
        }
      ]
    },
    quiet: {
      img: "assets/preview-viewfinder.png",
      contain: false,
      alt: "RecFrame 零打扰静音录制设置",
      subs: [
        {
          label: "左键开设置",
          title: "杜绝点击托盘误触开录",
          desc: "左键单击托盘图标直接打开设置窗口，彻底移除双击触发录制，开始与停止只听你的快捷键。"
        },
        {
          label: "零弹窗静音",
          title: "没有气泡弹窗与系统提示音",
          desc: "后台启动预热 Media Foundation，正常开始、暂停、保存均静音无打扰，只在发生异常时安静提示。"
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
