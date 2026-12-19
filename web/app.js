(() => {
  const stage = document.getElementById("demo-stage");
  const btnRec = document.getElementById("demo-rec-btn");
  const btnPause = document.getElementById("demo-pause-btn");
  const tallyLabel = document.getElementById("tally-label");
  const tallyTime = document.getElementById("tally-time");
  const statusEl = document.getElementById("stage-status");

  let mode = "idle"; // idle | recording | paused
  let elapsed = 0;
  let timer = null;

  const fmt = (sec) => {
    const m = Math.floor(sec / 60);
    const s = sec % 60;
    return `${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
  };

  const sync = () => {
    if (!stage) return;
    stage.classList.toggle("is-recording", mode === "recording");
    stage.classList.toggle("is-paused", mode === "paused");
    if (tallyLabel) tallyLabel.textContent = mode === "paused" ? "PAUSED" : "REC";
    if (tallyTime) tallyTime.textContent = fmt(elapsed);
    if (btnRec) {
      btnRec.innerHTML =
        mode === "idle"
          ? "<kbd>PrtSc</kbd> 展开红框并开录"
          : "<kbd>PrtSc</kbd> 收束停止";
    }
    if (btnPause) {
      btnPause.disabled = mode === "idle";
      btnPause.style.opacity = mode === "idle" ? "0.42" : "1";
      btnPause.innerHTML =
        mode === "paused"
          ? "<kbd>Shift + PrtSc</kbd> 继续"
          : "<kbd>Shift + PrtSc</kbd> 暂停";
    }
    if (statusEl) {
      statusEl.textContent =
        mode === "idle"
          ? "待机 · 零采集 · 0 KB 帧缓冲"
          : mode === "recording"
          ? "录制中 · 纯直角红边可随时打断"
          : "已暂停 · 阻尼平滑切为琥珀色";
    }
  };

  const toggleRec = () => {
    if (mode === "idle") {
      mode = "recording";
      elapsed = 0;
      if (timer) clearInterval(timer);
      timer = setInterval(() => {
        if (mode === "recording") {
          elapsed += 1;
          if (tallyTime) tallyTime.textContent = fmt(elapsed);
        }
      }, 1000);
    } else {
      mode = "idle";
      elapsed = 0;
      if (timer) {
        clearInterval(timer);
        timer = null;
      }
    }
    sync();
  };

  const togglePause = () => {
    if (mode === "recording") mode = "paused";
    else if (mode === "paused") mode = "recording";
    sync();
  };

  if (btnRec) btnRec.addEventListener("click", toggleRec);
  if (btnPause) btnPause.addEventListener("click", togglePause);
  sync();

  // Interruptible reveal on scroll
  const reduced = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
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
      { threshold: 0.12 }
    );
    reveals.forEach((el) => io.observe(el));
  } else {
    reveals.forEach((el) => el.classList.add("in"));
  }
})();
