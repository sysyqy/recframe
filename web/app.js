(() => {
  const stage = document.getElementById("demo-stage");
  const btnRec = document.getElementById("demo-rec-btn");
  const btnPause = document.getElementById("demo-pause-btn");
  const tallyLabel = document.getElementById("tally-label");
  const tallyTime = document.getElementById("tally-time");
  const modeStatus = document.getElementById("stage-mode-status");

  let state = "idle"; // idle | recording | paused
  let elapsed = 0;
  let timer = null;

  const fmt = (sec) => {
    const m = Math.floor(sec / 60);
    const s = sec % 60;
    return `${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
  };

  const render = () => {
    if (!stage) return;
    stage.classList.toggle("is-recording", state === "recording");
    stage.classList.toggle("is-paused", state === "paused");
    if (tallyLabel) tallyLabel.textContent = state === "paused" ? "PAUSED" : "REC";
    if (tallyTime) tallyTime.textContent = fmt(elapsed);
    if (btnRec) {
      btnRec.innerHTML =
        state === "idle"
          ? "<kbd>PrtSc</kbd> 模拟开始"
          : "<kbd>PrtSc</kbd> 停止保存";
    }
    if (btnPause) {
      btnPause.disabled = state === "idle";
      btnPause.style.opacity = state === "idle" ? "0.45" : "1";
      btnPause.innerHTML =
        state === "paused"
          ? "<kbd>Shift + PrtSc</kbd> 继续"
          : "<kbd>Shift + PrtSc</kbd> 暂停";
    }
    if (modeStatus) {
      modeStatus.textContent =
        state === "idle"
          ? "待机 · 零后台采集"
          : state === "recording"
          ? "录制中 · 红框即时点亮"
          : "已暂停 · 时间轴冻结";
    }
  };

  const startTimer = () => {
    if (timer) clearInterval(timer);
    timer = setInterval(() => {
      if (state === "recording") {
        elapsed += 1;
        if (tallyTime) tallyTime.textContent = fmt(elapsed);
      }
    }, 1000);
  };

  if (btnRec) {
    btnRec.addEventListener("click", () => {
      if (state === "idle") {
        state = "recording";
        elapsed = 0;
        startTimer();
      } else {
        state = "idle";
        elapsed = 0;
        if (timer) {
          clearInterval(timer);
          timer = null;
        }
      }
      render();
    });
  }

  if (btnPause) {
    btnPause.addEventListener("click", () => {
      if (state === "recording") {
        state = "paused";
      } else if (state === "paused") {
        state = "recording";
      }
      render();
    });
  }

  render();

  // Spotlight radial glow on bento cards
  document.querySelectorAll(".card").forEach((card) => {
    card.addEventListener("pointermove", (e) => {
      const rect = card.getBoundingClientRect();
      card.style.setProperty("--mx", `${e.clientX - rect.left}px`);
      card.style.setProperty("--my", `${e.clientY - rect.top}px`);
    });
  });

  // Subtle 3D tilt on hero stage when motion is allowed
  const reduced = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  if (stage && !reduced) {
    stage.addEventListener("pointermove", (e) => {
      const rect = stage.getBoundingClientRect();
      const px = (e.clientX - rect.left) / rect.width - 0.5;
      const py = (e.clientY - rect.top) / rect.height - 0.5;
      stage.style.transform = `rotateY(${(px * 3.5).toFixed(2)}deg) rotateX(${(-py * 2.5).toFixed(2)}deg)`;
    });
    stage.addEventListener("pointerleave", () => {
      stage.style.transform = "";
    });
  }

  // Scroll-reveal observer
  const reveals = document.querySelectorAll(".reveal");
  if ("IntersectionObserver" in window && !reduced) {
    const io = new IntersectionObserver(
      (entries) => {
        entries.forEach((entry) => {
          if (entry.isIntersecting) {
            entry.target.classList.add("in");
            io.unobserve(entry.target);
          }
        });
      },
      { threshold: 0.14 }
    );
    reveals.forEach((el) => io.observe(el));
  } else {
    reveals.forEach((el) => el.classList.add("in"));
  }
})();
