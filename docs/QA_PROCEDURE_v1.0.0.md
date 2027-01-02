# Szklana Skryznka — v1.0.0 Step-by-Step QA Playbook

> [!IMPORTANT]
> Follow every section in order before tagging **`v1.0.0`**. Each test lists the **exact steps to perform** and the **exact result to confirm**. Any **P0/P1** failure blocks release until fixed and re-tested.

---

## 0. Automated Pre-Flight Gate (Terminal — ~1 min)

1. Open **Terminal** and paste:
   ```bash
   cd "/Users/george/Work/Code/Szklana Skryznka/Szklana Skryznka" && \
   npm audit --audit-level=high && \
   npx tsc --noEmit && \
   npm run build && \
   du -sh public dist && \
   cd src-tauri && \
   cargo test --lib && \
   cargo clippy --all-targets -- -D warnings -D clippy::undocumented_unsafe_blocks && \
   cargo audit
   ```
2. Verify every line in the output:
   - [ ] **0.1** `npm audit`: `found 0 vulnerabilities` (0 high/critical)
   - [ ] **0.2** `tsc --noEmit`: 0 TypeScript errors
   - [ ] **0.3** `vite build`: succeeds; `index-*.js` < 130 KB and `react-vendor-*.js` ~190 KB
   - [ ] **0.4** `du -sh public dist`: `public` ≤ 5.5 MB and `dist` ≤ 8 MB
   - [ ] **0.5** `cargo test --lib`: **31 passed; 0 failed**
   - [ ] **0.6** `cargo clippy`: **0 warnings / 0 errors**
   - [ ] **0.7** `cargo audit`: **0 vulnerabilities** *(4 unmaintained warnings for `chrono`/`zbus_*` are expected and safe)*
   - [ ] **0.8** Version sync check: run `node scripts/sync-version.mjs 1.0.0` when ready for the release build, and confirm `package.json`, `package-lock.json`, `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml`, and `src-tauri/Cargo.lock` all show `1.0.0`.

---

## 1. Packaging, Installation & First Launch

### 1.1 Build & Inspect the Installer (macOS `.dmg` & Windows `.exe`/`.msi`)
1. **Option A (local macOS build):** In Terminal run:
   ```bash
   cd "/Users/george/Work/Code/Szklana Skryznka/Szklana Skryznka" && npm run tauri build
   ```
   Then check the built `.dmg` size:
   ```bash
   ls -lh src-tauri/target/release/bundle/dmg/*.dmg
   ```
   **Option B (GitHub Actions release draft):** Download the `.dmg` (Apple Silicon + Intel) and `.exe`/`.msi` (Windows) from the GitHub Actions run / draft release.
2. Double-click the `.dmg` on macOS:
   - [ ] Compressed `.dmg` size is **~35–50 MB** (not 350+ MB).
   - [ ] Window opens at `660×400` centered on a MacBook display with the **Studio Dark** background, cyan→orange top bar, glowing cyan arrow, and **Szklana Skryznka** + **Applications** icons aligned inside the two subtle frames.
   - [ ] Drag **Szklana Skryznka** into **Applications**.
3. On Windows (if testing a Windows machine/VM), double-click the `.exe` installer:
   - [ ] Wizard opens **centered** on screen with the custom **Studio Dark** left sidebar (`nsis-sidebar.bmp`) and top-right header (`nsis-header.bmp`).

### 1.2 Clean Install Test (Empty Database)
1. Quit Szklana Skryznka completely (**Tray → Quit**).
2. Back up (rename) your existing app data folder so the app boots completely fresh:
   - **macOS:**
     ```bash
     mv "$HOME/Library/Application Support/com.george.szklana-skryznka" \
        "$HOME/Library/Application Support/com.george.szklana-skryznka.BACKUP"
     ```
   - **Windows (PowerShell):**
     ```powershell
     Rename-Item "$env:APPDATA\com.george.szklana-skryznka" "com.george.szklana-skryznka.BACKUP"
     ```
3. Launch the installed **Szklana Skryznka** from **Applications** (or Start Menu).
4. Verify:
   - [ ] Splash screen appears briefly and dismisses in **< 1 second** straight into **On Air**.
   - [ ] No crash, no Recovery Mode, and **MAIN CHANNEL** exists in the channel dropdown.

### 1.3 Upgrade Install Test (Existing Database)
1. Quit Szklana Skryznka (**Tray → Quit**).
2. Delete the test fresh folder and restore your real backup:
   - **macOS:**
     ```bash
     rm -rf "$HOME/Library/Application Support/com.george.szklana-skryznka" && \
     mv "$HOME/Library/Application Support/com.george.szklana-skryznka.BACKUP" \
        "$HOME/Library/Application Support/com.george.szklana-skryznka"
     ```
3. Launch **Szklana Skryznka** again.
4. Verify:
   - [ ] All previous library items, schedules, tags, play counts, and settings load intact.

### 1.4 Icons, Close-to-Tray & Clean Exit
1. Look at the **macOS Dock**, **Cmd+Tab** switcher (or **Windows Taskbar / Alt+Tab**), and **System Tray**:
   - [ ] All show the crisp original **Szklana Skryznka** logo.
2. Click the window's red **Close (`×`)** button:
   - [ ] Window hides, app stays alive in the tray, and any active HLS playback keeps running.
3. Click the **Tray icon → `Open`**:
   - [ ] Main window reappears and focuses.
4. Click the **Tray icon → `Quit`**, wait 2 seconds, then run in Terminal:
   ```bash
   ps aux | grep -i "[f]fmpeg"
   ```
   - [ ] Output is completely empty (no orphaned `ffmpeg` processes) and the macOS packaged `.app` Dock icon does **not** flash a generic folder on quit.

---

## 2. System Tray Menu

1. Click the **Szklana Skryznka** icon in the macOS menu bar (or right-click on Windows).
2. Verify layout & width:
   - [ ] Compact monochrome native menu (~9 top-level rows, no wide full filesystem paths).
   - [ ] Under **Library ▸**, `Watched:` shows only a short folder name or `Watched: N folders`.
3. Schedule a movie playing right now and another right after it, wait ~10 seconds, and click the tray icon again:
   - [ ] Top two rows show `On Air: <Title> (Nm)` and `Next: <Title> (HH:MM)`.
4. Test **Broadcast ▸**:
   - [ ] Click `Open Web Player` → default browser opens `http://127.0.0.1:8098/player`.
   - [ ] Click `Copy LAN Stream URL` → paste (`Cmd+V`) into any text field and confirm `http://<your-LAN-IP>:8098/player` was copied.
   - [ ] Click `Open TV Window` → dedicated **Live TV** window opens/focuses.
   - [ ] Click `Stop Live Transcode` → active FFmpeg transcode stops immediately.
5. Test **Library ▸**:
   - [ ] Toggle `Pause Background Scans` → checkmark toggles and persists in Settings.
   - [ ] Toggle `Offline Mode` → checkmark toggles and `Providers ▸` switches to `Offline`.
   - [ ] Click `Scan Now` → starts scanning watched folders (or shows toast if none configured).
   - [ ] Click an item under `Recent Analyses ▸` → main window focuses and opens that item in the Library Inspector.
6. Hide the main window, then test **Go To ▸** (`On Air`, `The Grid`, `Library`, `Health`, `Settings`):
   - [ ] Each click restores the main window and jumps straight to that tab.

---

## 3. Library Scanning, Documentaries, TV Shows & Settings

Create a temporary test folder (e.g. `~/Desktop/QA_Test_Media/`) or use your real library to verify each case:

1. **Filename & Miniseries Parsing** — scan a folder containing:
   - A standard movie (`Blade.Runner.2049.2017.1080p.BluRay.x264.mkv`) → [ ] Title `Blade Runner 2049`, Year `2017`, Type `Movie`.
   - A TV show with ≥ 10 episodes (`S01E01`…`S01E10`) → [ ] Grouped under **TV show** → Season 1 → sorted numerically **`E01, E02, …, E09, E10`** by default.
   - A TV show folder card → [ ] Displays **Average VQS `<Crown /> XX%`** badge directly under the `TV SHOW` badge.
   - `X of Y` / `XofY` miniseries (e.g. `David Attenborough's The Living Planet 06 Of 12 The Baking Deserts.avi`, `BBC.Life.In.Cold.Blood.2of5.Land.Invaders.avi`) → [ ] Grouped into **TV shows** (`The Living Planet`, `Life In Cold Blood`) with correct TMDb posters.
   - Nested `(TV Series YYYY)` folders (e.g. `Life (TV Series 2009)/03_-_Mammals/03 - Mammals.avi`) → [ ] Grouped under **Life** (2009) in episode order.
   - A numbered movie in a generic folder (`Movies/12 Angry Men (1957).mkv`) → [ ] Stays `Movie` (`12 Angry Men`, 1957).
2. **Library Inspector & Full Filepath:**
   - Click any movie card to open the right-hand **Metadata Inspector**.
   - [ ] Under `MEDIA FILE TELEMETRY → FILEPATH`, the **entire path** is visible (not truncated to filename) and clickable to select.
   - [ ] Card VQS percentage and tier match the Inspector's VQS score identically.
   - [ ] Paste a direct TMDb URL (e.g. `https://www.themoviedb.org/movie/901-city-lights`) into the search override box and click **Refresh Metadata** → fetches exact TMDb #901.
3. **Troubled Filter & Hover Reasons:**
   - Drop a 0-byte file (`touch ~/Desktop/QA_Test_Media/broken_test.mkv`) and scan that folder.
   - [ ] Red **Troubled** tab appears in Library.
   - [ ] Click **Troubled** and hover over `broken_test` → red hover banner **`WHY IT'S TROUBLED`** lists `0s duration` and `0-byte file (empty or corrupt)`.
   - [ ] Delete `broken_test` from Library → **Troubled** tab disappears automatically when count hits 0.
4. **Optimistic Toggles & Filters:**
   - [ ] Click the **Star** (Favorite) and **Film** (Classic) icons on a card → toggles instantly with no full-library reload.
   - [ ] Open **Settings → Library → Library Filters** → create a custom filter → verify the new tab appears in **Library** and filters accurately.
5. **Automatic Renaming (on test folder only):**
   - Open **Settings → Library → Automatic Media Renaming** → pick a template → click **Preview** → verify `ready`/`unchanged`/`conflict` badges → click **Apply** on a test file → verify file and co-located `.srt` rename cleanly.
6. **Offline Mode & Local Artwork Cache:**
   - Open **Settings → Library** → click **Cache All Artwork Locally** → toggle **Offline / Air-Gapped Mode ON** → disconnect Wi-Fi → restart app.
   - [ ] All cached posters load locally with zero network errors or hangs. Re-enable Wi-Fi & Online mode afterward.
7. **AV1 Idle Converter + Keep Original Mode:**
   - Open **Settings → Library → Idle 10-Bit AV1 Legacy Converter**.
   - [ ] Confirm `✓ KEEP ORIGINAL` is enabled by default.
   - [ ] Toggle AV1 converter ON when idle with a legacy `.avi` file → verify tray shows `Encoding: ... % (ETA: ...)` and yields immediately if you start live playback. Confirm original `.avi` remains on disk when `Keep Original` is enabled.

---

## 4. The Grid (Weekly Broadcast Scheduler)

1. Open **The Grid** from the sidebar.
2. Click **LIBRARY** (or press `L` or hover the right edge):
   - [ ] Drawer opens smoothly with **zero Recovery Mode crash**.
   - [ ] Click a TV Show in the drawer → episodes list in numeric order (`S01E01 → S01E02 → … → S01E10`).
3. Drag a movie from the drawer and hover over Tuesday `21:00` (top half = `:00`, bottom half = `:15`) and drop:
   - [ ] Live ghost preview snaps cleanly; scheduled card appears at the exact time and stays after switching tabs and coming back.
4. Drag an existing scheduled card to a different slot, and also onto an occupied slot:
   - [ ] Moving deletes the old slot and places it at the new slot; overlapping drops auto-snap or display side-by-side red-dashed conflict columns.
5. **Overnight Rollover Past 07:00:**
   - Schedule a long program (or chain) starting Tuesday `23:00` that runs past `07:00` Wednesday morning.
   - [ ] Tuesday displays `23:00 → 07:00` with `CONT. NEXT DAY →`; Wednesday automatically displays `07:00 → end` with `↳ CONT. FROM PREV DAY`.
6. **Multi-Channel Isolation:**
   - Switch between Channel 1 and Channel 2 using the top-right channel dropdown in **The Grid** → confirm each channel shows only its own schedule.
7. Press `←` (prev week), `→` (next week), `T` (this week), `L` (toggle drawer):
   - [ ] All 4 shortcuts work.

---

## 5. On Air, Channel Switching, TV Window & Web/LAN Player

1. Schedule a movie with **multiple audio tracks + embedded & external subtitles** to play right now on **Channel 1**, and a *different* movie to play right now on **Channel 2**.
2. Open **On Air**:
   - [ ] Live preview starts within ~1–3 s without stuttering or 5-second rewind loops.
   - [ ] Within the first 2 minutes of the movie, the **top-left broadcast intro strip** appears cleanly (below `LIVE FEED`, never colliding with bottom subtitles).
   - [ ] Progress bar ticks every 1 s smoothly.
3. **Multi-Channel Switch & Delete Test:**
   - Switch from **Channel 1 → Channel 2 → Channel 1**:
     - [ ] Video, audio, and **subtitles** switch cleanly with zero mixing or leftover cues from the previous channel.
   - Create a temporary **Channel 3**, schedule a movie playing now on it, switch to **Channel 3** so it is playing, then click the **Trash** icon on **Channel 3** while it is playing:
     - [ ] App switches cleanly back to **Channel 1** with **no mixed video or audio** from the deleted channel.
4. **Monitor Controls & Shortcuts:**
   - [ ] Press `Space` (mute/unmute), `S` (cycle subtitles), `A` (cycle audio track).
   - [ ] Click **Pause Monitor** (stop icon) → local preview pauses while **TV Window / Web Player** continues playing uninterrupted.
5. **Go To TV (`tv-client`) Window:**
   - Click **Go To TV** on **On Air**.
   - [ ] Opens dedicated TV window with full overlay controls (audio, subtitles, mute, fullscreen), subtitles rendering with `<i>`/`<b>` formatting, and the sleek **top-left** 2-minute intro card.
6. **Web / LAN Player (Desktop + Phone/Tablet on same Wi-Fi):**
   - Copy the LAN URL from **On Air** (or Tray → `Broadcast ▸ Copy LAN Stream URL`) and open it on a phone/tablet or browser.
   - [ ] Browser tab shows the app favicon.
   - [ ] Stream starts immediately; centered localized *"Click anywhere for sound"* banner unlocks audio on click/tap.
   - [ ] Overlay hides after 5 seconds idle or when clicking outside it; no remaining-time bar; audio & subtitle buttons work; **top-left** 2-minute intro strip appears cleanly.
7. **Play Count 60s Threshold:**
   - Let a program play for **> 60 seconds**, then open **Health → Broadcast Stats** & **Air History**.
   - [ ] Play count incremented by 1 and appears in **Air History**.

---

## 6. Subtitles & Confidence-Gated Auto-Sync

1. Play an `.mkv` with embedded subtitles AND a movie with external `.srt` subtitles across **On Air**, **TV Window**, and **Web Player**:
   - [ ] Subtitles display in all 3 players simultaneously.
   - [ ] Formatting tags (`<i>italic</i>`, `<b>bold</b>`) render as styled text, never literal `<i>` tags.
2. Open **Settings → Broadcast → Subtitle Style** and change size, vertical position, color, and background on/off:
   - [ ] Live updates appear across **On Air**, **TV Window**, and **Web Player**.
3. Open a movie in **Library Inspector** → click **Auto-Pick Best (EN / FR)**:
   - [ ] Downloads and attaches the best-scored subtitle automatically.
4. On **On Air**, open the subtitle menu → click `-250ms` / `+250ms` → switch to another channel and back:
   - [ ] Your manual sync offset persists in SQLite (`sync_offset_ms`) and reloads automatically.

---

## 7. Database Viewer, Health, Suggestions, Watchlist & Settings

1. **Database Viewer:** Open **Database** → filter by title → double-click a cell to edit → verify change persists in **Library**; test CSV export.
2. **Health & Statistics:** Click all 5 tabs (`BROADCAST STATS`, `HEALTH METRICS`, `INTEGRITY AUDIT`, `AIR HISTORY`, `GENRE HEATMAP`):
   - [ ] All 5 load quickly and display accurate data.
3. **Suggestions & Watchlist:** Open **Suggestions** → drag Min Rating slider → click **ADD TO WATCHLIST** → open **Watchlist** → click **Add to Schedule** → verify entry appears in **The Grid**.
4. **Settings — Language, Shortcuts, Custom REST DB, Updater:**
   - [ ] Switch **English ↔ Français** → UI and Web Player unmute prompt update.
   - [ ] Rebind a shortcut in **Settings → Shortcuts** → press `?` cheatsheet → verify new key works → click **Reset**.
   - [ ] Open **Settings → About → Check for Updates** → contacts GitHub Releases cleanly without signature errors.

---

## 8. Security Smoke Tests (Terminal while App is Running)

Paste these 3 commands while Szklana Skryznka is open:

```bash
curl -i "http://127.0.0.1:8098/media_file?path=/etc/passwd" | head -n 5
curl -i -H "Host: evil.attacker.com" "http://127.0.0.1:8098/player" | head -n 5
curl -i -H "Origin: https://evil.example.com" "http://127.0.0.1:8098/api/now-playing" | head -n 10
```

- [ ] **8.1** First command returns `400` or `403` (never `/etc/passwd` contents).
- [ ] **8.2** Second command returns `403 Forbidden`.
- [ ] **8.3** Third command does **not** return `Access-Control-Allow-Origin: https://evil.example.com`.

---

## 9. Performance & 2-Hour Soak Test (Final Sign-Off)

1. Leave **On Air** in standby for 2 minutes and check **Activity Monitor** (macOS) or **Task Manager** (Windows):
   - [ ] Idle CPU < 5%, GPU < 10%.
2. Scroll rapidly through **Library** and type in the search box:
   - [ ] Smooth scrolling, zero input lag.
3. Stream continuously for **2 hours** with **On Air** + **Web Player** open simultaneously:
   - [ ] Zero playback stalls, zero audio/subtitle drift, stable RAM, and HLS temp folder stays small (old `.ts` segments pruned automatically).

---

## Final Release Command (Once All Boxes Above Are Checked)

```bash
cd "/Users/george/Work/Code/Szklana Skryznka/Szklana Skryznka" && \
node scripts/sync-version.mjs 1.0.0 && \
cd src-tauri && cargo metadata --format-version 1 > /dev/null && cd .. && \
git add -A && git commit -m "chore: release v1.0.0" && \
git push origin main && git tag v1.0.0 && git push origin v1.0.0
```
