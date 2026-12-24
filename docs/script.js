(() => {
  const REPO = "kjam268/Szklana-Skryznka";

  // 1. Live Broadcast Clock & Simulated Playout Progress
  const clockEl = document.getElementById("live-clock");
  const progressEl = document.getElementById("demo-progress");
  let demoPct = 42;

  function tickClock() {
    if (clockEl) {
      clockEl.textContent = new Date().toLocaleTimeString("en-GB", {
        hour: "2-digit",
        minute: "2-digit",
        second: "2-digit",
        hour12: false,
      });
    }
    if (progressEl) {
      demoPct = demoPct >= 100 ? 0 : demoPct + 0.4;
      progressEl.style.width = `${demoPct.toFixed(1)}%`;
    }
  }
  tickClock();
  setInterval(tickClock, 1000);

  // 2. OS-Aware Primary CTA + Live GitHub Release Asset Hydration
  const ua = navigator.userAgent.toLowerCase();
  const isWin = ua.includes("windows");
  const isMac = ua.includes("mac os") || ua.includes("macintosh");
  const primaryLabel = document.getElementById("primary-download-label");
  const primaryBtn = document.getElementById("primary-download-btn");

  if (primaryLabel) {
    if (isWin) primaryLabel.textContent = "Download for Windows (x64)";
    else if (isMac) primaryLabel.textContent = "Download for macOS";
  }

  fetch(`https://api.github.com/repos/${REPO}/releases/latest`, {
    headers: { Accept: "application/vnd.github+json" },
  })
    .then((r) => (r.ok ? r.json() : null))
    .then((rel) => {
      if (!rel || !rel.tag_name) return;
      const versionBadge = document.getElementById("hero-version");
      if (versionBadge) versionBadge.textContent = rel.tag_name;

      const assets = Array.isArray(rel.assets) ? rel.assets : [];
      const findAsset = (pred) => assets.find((a) => pred((a.name || "").toLowerCase()))?.browser_download_url;

      const macArm = findAsset((n) => n.endsWith(".dmg") && (n.includes("aarch64") || n.includes("arm64")));
      const macX64 = findAsset((n) => n.endsWith(".dmg") && (n.includes("x64") || n.includes("x86_64")));
      const winX64 = findAsset((n) => n.endsWith(".exe") || n.endsWith(".msi"));

      const elArm = document.getElementById("dl-mac-arm");
      const elMacX64 = document.getElementById("dl-mac-x64");
      const elWin = document.getElementById("dl-win-x64");

      if (elArm && macArm) elArm.setAttribute("href", macArm);
      if (elMacX64 && macX64) elMacX64.setAttribute("href", macX64);
      if (elWin && winX64) elWin.setAttribute("href", winX64);

      if (primaryBtn) {
        if (isWin && winX64) primaryBtn.setAttribute("href", winX64);
        else if (isMac && macArm) primaryBtn.setAttribute("href", macArm);
      }
    })
    .catch(() => {
      // Fallback links already point to /releases/latest
    });

  // 3. Progressive IntersectionObserver fallback for browsers without CSS scroll-driven animations
  if (
    !CSS.supports("(animation-timeline: view()) and (animation-range: entry)") &&
    window.matchMedia("(prefers-reduced-motion: no-preference)").matches
  ) {
    const targets = document.querySelectorAll(".reveal");
    targets.forEach((el) => {
      el.style.opacity = "0";
      el.style.transform = "translateY(18px)";
      el.style.transition = "opacity 0.5s ease, transform 0.5s ease";
    });
    const observer = new IntersectionObserver(
      (entries) => {
        for (const entry of entries) {
          if (entry.isIntersecting) {
            entry.target.style.opacity = "1";
            entry.target.style.transform = "translateY(0)";
            observer.unobserve(entry.target);
          }
        }
      },
      { threshold: 0.12 }
    );
    targets.forEach((el) => observer.observe(el));
  }
})();
