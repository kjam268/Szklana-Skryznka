import React, { useEffect, useState, useCallback, useMemo } from "react";
import { invoke } from "@tauri-apps/api/core";
import { getVersion } from "@tauri-apps/api/app";
import { openUrl } from "@tauri-apps/plugin-opener";
import { check, type Update } from "@tauri-apps/plugin-updater";
import { relaunch } from "@tauri-apps/plugin-process";
import {
  Settings2, Key, Radio, BookOpen, Info, Check, X,
  RefreshCw, Trash2, ExternalLink, Save, AlertTriangle, Download, HelpCircle, Palette, EyeOff, Sparkles, Film, Tv,
  Keyboard, FolderPlus, RotateCcw, WifiOff, HardDriveDownload, Filter, Plus, FileEdit, GraduationCap
} from "lucide-react";
import {
  DEFAULT_LIBRARY_FILTERS,
  useLibraryFilters,
  saveLibraryFilters,
  type LibraryFilterConfig,
} from "../utils/libraryFilters";
import { useNotificationStore, useLibraryStore, useChannelStore } from "../store";
import { CustomRestDbBuilder } from "../components/CustomRestDbBuilder";
import { TutorialsTab } from "../components/TutorialsTab";
import {
  DEFAULT_STUDIO_PALETTE,
  resolveActiveSeasonalTheme,
  applySeasonalTheme,
  getSeasonalIconUrl,
} from "../themes/seasonalThemes";
import { CELEBRATION_REFERENCES } from "../themes/celebrationReferences";
import {
  DEFAULT_SUBTITLE_STYLE,
  parseSubtitleStyle,
  broadcastSubtitleStyle,
  getSubtitleOverlayStyle,
  type SubtitleSize,
  type SubtitlePosition,
  type SubtitleColor,
} from "../utils/subtitleStyle";
import {
  normalizeAppLanguage,
  broadcastAppLanguage,
  t,
  type AppLanguage,
} from "../utils/i18n";
import {
  KEY_BINDING_SPECS,
  useKeyBindings,
  saveKeyBindings,
  resetKeyBindings,
  formatKeyLabel,
  type KeyBindingAction,
} from "../utils/keybindings";

type SettingsTab = "apis" | "broadcast" | "appearance" | "shortcuts" | "library" | "tutorials" | "about";
interface AppSettings {
  tmdb_api_key: string; omdb_api_key: string; thetvdb_api_key: string; anilist_api_key: string; opensubtitles_api_key: string;
  hls_quality: string; default_subtitle_lang: string; default_audio_lang: string;
  seasonal_theme_mode: string;
  sub_font_size: SubtitleSize;
  sub_position: SubtitlePosition;
  sub_color: SubtitleColor;
  sub_bg_enabled: string;
  app_language: AppLanguage;
  offline_mode: string;
  auto_av1_legacy_convert: string;
  av1_keep_original: string;
}
const QUALITY_PRESETS = [
  { id: "low",          label: "Low",         desc: "720p · 1.5 Mbps — best for weak hardware" },
  { id: "standard",    label: "Standard",     desc: "1080p · 3 Mbps — default, balanced" },
  { id: "high",        label: "High",         desc: "1080p · 6 Mbps — best quality, more CPU" },
  { id: "passthrough", label: "Passthrough",  desc: "No transcode — direct HLS mux (fastest)" },
];
const COMMON_LANGS = ["en","fr","de","es","it","pl","pt","ja","ko","zh","ar","ru"];

export const Settings: React.FC = () => {
  const showToast = useNotificationStore(s => s.showToast);
  const [activeTab, setActiveTab] = useState<SettingsTab>("apis");
  const [settings, setSettings] = useState<AppSettings>({
    tmdb_api_key: "", omdb_api_key: "", thetvdb_api_key: "", anilist_api_key: "", opensubtitles_api_key: "",
    hls_quality: "standard", default_subtitle_lang: "en", default_audio_lang: "en",
    seasonal_theme_mode: "auto",
    sub_font_size: DEFAULT_SUBTITLE_STYLE.size,
    sub_position: DEFAULT_SUBTITLE_STYLE.position,
    sub_color: DEFAULT_SUBTITLE_STYLE.color,
    sub_bg_enabled: "true",
    app_language: "en",
    offline_mode: "false",
    auto_av1_legacy_convert: "false",
    av1_keep_original: "true",
  });
  const [isLoading, setIsLoading] = useState(true);
  const [isSaving, setIsSaving] = useState<Record<string, boolean>>({});
  const [apiTest, setApiTest] = useState<Record<"tmdb" | "omdb" | "thetvdb" | "anilist" | "opensubtitles", "idle" | "testing" | "ok" | "fail">>({
    tmdb: "idle",
    omdb: "idle",
    thetvdb: "idle",
    anilist: "idle",
    opensubtitles: "idle",
  });
  const libraryFilters = useLibraryFilters();
  const [newFilterLabel, setNewFilterLabel] = useState("");
  const [newFilterTags, setNewFilterTags] = useState("");
  const [newFilterGenres, setNewFilterGenres] = useState("");
  const [newFilterMaxMin, setNewFilterMaxMin] = useState("");
  const [renameTemplate, setRenameTemplate] = useState("{Title} ({Year}).{ext}");
  const [renamePreview, setRenamePreview] = useState<Array<{ file_id: string; old_name: string; new_name: string; status: string }>>([]);
  const { readyRenameCount, changedRenameItems } = useMemo(() => {
    let ready = 0;
    const changed: Array<{ file_id: string; old_name: string; new_name: string; status: string }> = [];
    for (let i = 0; i < renamePreview.length; i++) {
      const x = renamePreview[i];
      if (x.status === "ready") ready++;
      if (x.status !== "unchanged") changed.push(x);
    }
    return { readyRenameCount: ready, changedRenameItems: changed };
  }, [renamePreview]);
  const [isPreviewingRename, setIsPreviewingRename] = useState(false);
  const [isApplyingRename, setIsApplyingRename] = useState(false);
  const [watchedPaths, setWatchedPaths] = useState<string[]>([]);
  const [isScanningPaths, setIsScanningPaths] = useState(false);
  const [isCachingArtwork, setIsCachingArtwork] = useState(false);
  const keyBindings = useKeyBindings();
  const [capturingAction, setCapturingAction] = useState<KeyBindingAction | null>(null);
  const [isPurging, setIsPurging] = useState(false);
  const [confirmPurgeTarget, setConfirmPurgeTarget] = useState<"library" | "schedule" | "all_keep_settings" | "all" | null>(null);
  const [updateState, setUpdateState] = useState<"idle" | "checking" | "available" | "up-to-date" | "downloading" | "error">("idle");
  const [availableUpdate, setAvailableUpdate] = useState<Update | null>(null);
  const [updateProgress, setUpdateProgress] = useState(0);
  const [updateError, setUpdateError] = useState("");
  const [appVersion, setAppVersion] = useState<string>(__APP_VERSION__);

  useEffect(() => {
    getVersion().then(setAppVersion).catch(() => {});
  }, []);

  useEffect(() => {
    if (!capturingAction) return;
    const onKeyDown = async (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      // Ignore bare modifier keys
      if (["Shift", "Control", "Alt", "Meta"].includes(e.key)) return;
      if (e.key === "Escape" && capturingAction !== "clear_search") {
        setCapturingAction(null);
        return;
      }
      const newKey = e.key;
      const conflict = KEY_BINDING_SPECS.find(
        (spec) => spec.action !== capturingAction && keyBindings[spec.action].toLowerCase() === newKey.toLowerCase()
      );
      const next = { ...keyBindings, [capturingAction]: newKey };
      setCapturingAction(null);
      try {
        await saveKeyBindings(next);
        if (conflict) {
          showToast(`Bound to ${formatKeyLabel(newKey)} (note: also used by "${conflict.label}")`, "info");
        } else {
          showToast(`Shortcut updated to ${formatKeyLabel(newKey)}`, "success");
        }
      } catch (err) {
        showToast(`Failed to save shortcut: ${err}`, "error");
      }
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, [capturingAction, keyBindings, showToast]);

  const handleCheckForUpdates = async () => {
    setUpdateState("checking");
    setUpdateError("");
    try {
      const res = await check();
      if (res) {
        setAvailableUpdate(res);
        setUpdateState("available");
      } else {
        setAvailableUpdate(null);
        setUpdateState("up-to-date");
      }
    } catch (e) {
      setUpdateState("error");
      setUpdateError(String(e));
    }
  };

  const handleInstallUpdate = async () => {
    if (!availableUpdate) return;
    setUpdateState("downloading");
    setUpdateProgress(0);
    let total = 0;
    let downloaded = 0;
    try {
      await availableUpdate.downloadAndInstall((event) => {
        if (event.event === "Started") {
          total = event.data.contentLength ?? 0;
          downloaded = 0;
        } else if (event.event === "Progress") {
          downloaded += event.data.chunkLength;
          if (total > 0) setUpdateProgress(Math.min(100, Math.round((downloaded / total) * 100)));
        } else if (event.event === "Finished") {
          setUpdateProgress(100);
        }
      });
      await relaunch();
    } catch (e) {
      setUpdateState("error");
      setUpdateError(String(e));
    }
  };

  const loadSettings = useCallback(async () => {
    setIsLoading(true);
    try {
      const [all, tmdbKey, omdbKey, tvdbKey, anilistKey, osKey, paths] = await Promise.all([
        invoke<Record<string, string>>("get_all_settings"),
        invoke<string | null>("get_setting", { key: "tmdb_api_key" }),
        invoke<string | null>("get_setting", { key: "omdb_api_key" }),
        invoke<string | null>("get_setting", { key: "thetvdb_api_key" }),
        invoke<string | null>("get_setting", { key: "anilist_api_key" }),
        invoke<string | null>("get_setting", { key: "opensubtitles_api_key" }),
        invoke<string[]>("get_watched_paths"),
      ]);
      const parsedSub = parseSubtitleStyle(all || {});
      setSettings({
        tmdb_api_key: tmdbKey ?? "",
        omdb_api_key: omdbKey ?? "",
        thetvdb_api_key: tvdbKey ?? "",
        anilist_api_key: anilistKey ?? "",
        opensubtitles_api_key: osKey ?? "",
        hls_quality: all["hls_quality"] ?? "standard",
        default_subtitle_lang: all["default_subtitle_lang"] ?? "en",
        default_audio_lang: all["default_audio_lang"] ?? "en",
        seasonal_theme_mode: all["seasonal_theme_mode"] ?? "auto",
        sub_font_size: parsedSub.size,
        sub_position: parsedSub.position,
        sub_color: parsedSub.color,
        sub_bg_enabled: parsedSub.bgEnabled ? "true" : "false",
        app_language: normalizeAppLanguage(all["app_language"]),
        offline_mode: all["offline_mode"] === "true" ? "true" : "false",
        auto_av1_legacy_convert: all["auto_av1_legacy_convert"] === "true" ? "true" : "false",
        av1_keep_original: all["av1_keep_original"] === "false" ? "false" : "true",
      });
      setWatchedPaths(paths);
    } catch (e) { console.error("Settings load failed:", e); }
    finally { setIsLoading(false); }
  }, []);

  useEffect(() => { loadSettings(); }, [loadSettings]);

  // Keep Settings UI in sync when Offline Mode is toggled from the system tray
  useEffect(() => {
    const onOfflineChange = (e: Event) => {
      const custom = e as CustomEvent<boolean>;
      if (typeof custom.detail === "boolean") {
        setSettings((s) => ({ ...s, offline_mode: custom.detail ? "true" : "false" }));
      }
    };
    window.addEventListener("offline-mode-changed", onOfflineChange);
    return () => window.removeEventListener("offline-mode-changed", onOfflineChange);
  }, []);

  const saveSetting = async (key: keyof AppSettings, value: string) => {
    setIsSaving(s => ({ ...s, [key]: true }));
    try {
      await invoke("set_setting", { key, value });
      setSettings(s => ({ ...s, [key]: value }));
      if (key.endsWith("_api_key")) {
        window.dispatchEvent(new CustomEvent("api-keys-changed"));
      }
      showToast("Setting saved", "success");
    } catch (e) { showToast(`Save failed: ${e}`, "error"); }
    finally { setIsSaving(s => ({ ...s, [key]: false })); }
  };

  const testProvider = async (provider: "tmdb" | "omdb" | "thetvdb" | "anilist" | "opensubtitles", apiKey: string) => {
    setApiTest(prev => ({ ...prev, [provider]: "testing" }));
    try {
      const msg = await invoke<string>("test_api_key", { provider, apiKey });
      setApiTest(prev => ({ ...prev, [provider]: "ok" }));
      showToast(msg, "success");
    } catch (e) {
      setApiTest(prev => ({ ...prev, [provider]: "fail" }));
      showToast(String(e), "error");
    }
  };

  const renderTestButton = (provider: "tmdb" | "omdb" | "thetvdb" | "anilist" | "opensubtitles", apiKey: string, allowEmpty = false) => {
    const state = apiTest[provider];
    return (
      <button
        type="button"
        onClick={() => testProvider(provider, apiKey)}
        disabled={state === "testing" || (!allowEmpty && !apiKey.trim())}
        className="shrink-0 px-3 py-2 text-[10px] font-bold bg-gray-900 border border-gray-700 hover:border-gray-500 rounded transition-all disabled:opacity-40"
      >
        {state === "testing" ? <RefreshCw size={10} className="animate-spin" />
         : state === "ok" ? <Check size={10} className="text-emerald-400" />
         : state === "fail" ? <X size={10} className="text-rose-400" /> : "TEST"}
      </button>
    );
  };

  const handleToggleOfflineMode = async () => {
    const next = settings.offline_mode === "true" ? "false" : "true";
    await saveSetting("offline_mode", next);
    window.dispatchEvent(new CustomEvent("offline-mode-changed", { detail: next === "true" }));
  };

  const handleToggleAutoAv1 = async () => {
    const next = settings.auto_av1_legacy_convert === "true" ? "false" : "true";
    await saveSetting("auto_av1_legacy_convert", next);
    showToast(
      next === "true"
        ? "Idle 10-bit AV1 conversion enabled — runs automatically when not broadcasting"
        : "Idle 10-bit AV1 conversion paused",
      "info"
    );
  };

  const handleToggleAv1KeepOriginal = async () => {
    const next = settings.av1_keep_original === "true" ? "false" : "true";
    await saveSetting("av1_keep_original", next);
    showToast(
      next === "true"
        ? "Keep Original File enabled — source files will be preserved alongside AV1 outputs"
        : "Replace Original mode enabled — source files will be removed after verified AV1 conversion",
      "info"
    );
  };

  const handleCacheAllArtwork = async () => {
    if (isCachingArtwork) return;
    setIsCachingArtwork(true);
    try {
      const res = await invoke<{ cached_posters: number; cached_backdrops: number; failed: number }>("cache_all_remote_artwork");
      const total = (res.cached_posters || 0) + (res.cached_backdrops || 0);
      if (total > 0) {
        showToast(
          `Cached ${res.cached_posters} poster(s) & ${res.cached_backdrops} backdrop(s) locally${res.failed > 0 ? ` (${res.failed} unavailable)` : ""}`,
          "success"
        );
        useLibraryStore.getState().fetchItems(true);
      } else {
        showToast("All library posters & backdrops are already cached locally!", "info");
      }
    } catch (e) {
      showToast(`Artwork caching failed: ${e}`, "error");
    } finally {
      setIsCachingArtwork(false);
    }
  };

  const removePath = async (path: string) => {
    try {
      await invoke("remove_watched_path", { path });
      setWatchedPaths(p => p.filter(x => x !== path));
      showToast("Directory removed", "success");
    } catch (e) { showToast(`Failed: ${e}`, "error"); }
  };

  const handleAddWatchedFolder = async () => {
    try {
      const selected = await invoke<string | null>("select_directory");
      if (!selected) return;
      setIsScanningPaths(true);
      showToast(`Scanning & watching: ${selected}`, "info");
      await useLibraryStore.getState().scanLibrary(selected);
      const updated = await invoke<string[]>("get_watched_paths").catch(() => []);
      setWatchedPaths(updated);
      showToast("Folder added — auto-scanned on startup & watched live", "success");
    } catch (e) {
      showToast(`Failed to add folder: ${e}`, "error");
    } finally {
      setIsScanningPaths(false);
    }
  };

  const handleScanAllWatchedPaths = async () => {
    if (watchedPaths.length === 0 || isScanningPaths) return;
    setIsScanningPaths(true);
    try {
      for (const path of watchedPaths) {
        await useLibraryStore.getState().scanLibrary(path);
      }
      showToast(`Rescanned ${watchedPaths.length} watched folder(s)`, "success");
    } catch (e) {
      showToast(`Scan failed: ${e}`, "error");
    } finally {
      setIsScanningPaths(false);
    }
  };

  const purgeDatabase = async (target: "library" | "schedule" | "all_keep_settings" | "all") => {
    setIsPurging(true);
    try {
      const msg = await invoke<string>("purge_database", { target });
      if (target === "all") {
        setWatchedPaths([]);
      }
      await useLibraryStore.getState().fetchItems();
      const chId = useChannelStore.getState().activeChannelId || "chan_default";
      await useChannelStore.getState().fetchPlayoutState(chId, new Date().toISOString());
      setConfirmPurgeTarget(null);
      showToast(msg || "Database purged successfully", "success");
    } catch (e) { showToast(`Purge failed: ${e}`, "error"); }
    finally { setIsPurging(false); }
  };

  const handleSeasonalThemeModeChange = async (mode: string) => {
    setSettings(s => ({ ...s, seasonal_theme_mode: mode }));
    const { theme } = resolveActiveSeasonalTheme(mode);
    applySeasonalTheme(theme);
    await saveSetting("seasonal_theme_mode", mode);
  };

  const uiLang = settings.app_language || "en";
  const tabs = [
    { id: "apis" as SettingsTab,       label: t("tab_apis", uiLang).toUpperCase(),       icon: <Key size={12} /> },
    { id: "broadcast" as SettingsTab,  label: t("tab_broadcast", uiLang).toUpperCase(),  icon: <Radio size={12} /> },
    { id: "appearance" as SettingsTab, label: t("tab_appearance", uiLang).toUpperCase(), icon: <Palette size={12} /> },
    { id: "shortcuts" as SettingsTab,  label: t("tab_shortcuts", uiLang).toUpperCase(),  icon: <Keyboard size={12} /> },
    { id: "library" as SettingsTab,    label: t("tab_library", uiLang).toUpperCase(),    icon: <BookOpen size={12} /> },
    { id: "tutorials" as SettingsTab,  label: t("tab_tutorials", uiLang).toUpperCase(),  icon: <GraduationCap size={12} /> },
    { id: "about" as SettingsTab,      label: t("tab_about", uiLang).toUpperCase(),      icon: <Info size={12} /> },
  ];

  return (
    <div className="flex-1 h-screen flex flex-col p-6 bg-background text-gray-200 font-mono overflow-hidden">
      <div className="shrink-0 border-b border-gray-800 pb-4 mb-4">
        <div className="flex items-center justify-between">
          <div className="flex items-center space-x-3">
            <div className="w-8 h-8 rounded-lg bg-accent/10 border border-accent/30 flex items-center justify-center text-accent">
              <Settings2 size={18} />
            </div>
            <div>
              <h1 className="text-sm font-bold tracking-widest text-accent uppercase">SETTINGS</h1>
              <p className="text-[10px] text-gray-500">Station configuration &amp; integrations</p>
            </div>
          </div>
          <button onClick={loadSettings} disabled={isLoading}
            className="flex items-center space-x-1 text-[10px] font-bold text-gray-400 hover:text-accent border border-gray-800 hover:border-accent/40 rounded px-2 py-1 transition-all disabled:opacity-50">
            <RefreshCw size={11} className={isLoading ? "animate-spin" : ""} /><span>RELOAD</span>
          </button>
        </div>
        <div className="flex mt-4 bg-gray-900 border border-gray-800 rounded p-0.5 w-fit gap-0.5">
          {tabs.map(tab => (
            <button key={tab.id} onClick={() => setActiveTab(tab.id)}
              className={`flex items-center space-x-1.5 px-3 py-1.5 rounded text-[10px] font-bold transition-all ${activeTab === tab.id ? "bg-accent text-background shadow" : "text-gray-400 hover:text-gray-200"}`}>
              {tab.icon}<span>{tab.label}</span>
            </button>
          ))}
        </div>
      </div>

      <div className="flex-1 overflow-y-auto">
        {isLoading ? (
          <div className="flex items-center justify-center h-32 text-xs text-gray-500">
            <RefreshCw size={14} className="animate-spin mr-2 text-accent" /> Loading settings…
          </div>
        ) : (
          <>
            {activeTab === "apis" && (
              <div className="space-y-8 max-w-2xl">
                <ApiKeyRow label="TMDb API Key" desc="The Movie Database — poster art, synopsis, director & cast"
                  docsUrl="https://www.themoviedb.org/settings/api"
                  placeholder="Paste API Read Access Token (eyJ…) or 32-char API Key…"
                  tooltip="Both formats are auto-detected: paste either the long 'API Read Access Token' (v4 JWT starting with eyJ…, recommended) or the short 32-character 'API Key' (v3) from TMDb → Settings → API."
                  value={settings.tmdb_api_key}
                  onChange={v => { setSettings(s => ({ ...s, tmdb_api_key: v })); setApiTest(t => ({ ...t, tmdb: "idle" })); }}
                  onSave={() => saveSetting("tmdb_api_key", settings.tmdb_api_key)} saving={!!isSaving["tmdb_api_key"]}
                  extra={renderTestButton("tmdb", settings.tmdb_api_key)} />
                <ApiKeyRow label="OMDb API Key" desc="Open Movie Database — IMDB ratings & additional metadata"
                  docsUrl="https://www.omdbapi.com/apikey.aspx"
                  placeholder="Paste 8-character OMDb API Key…"
                  tooltip="Use the standard OMDb 'API Key' (short ~8-character key emailed to you after requesting a free key at omdbapi.com/apikey.aspx). Make sure to click the activation link in the email first."
                  value={settings.omdb_api_key}
                  onChange={v => { setSettings(s => ({ ...s, omdb_api_key: v })); setApiTest(t => ({ ...t, omdb: "idle" })); }}
                  onSave={() => saveSetting("omdb_api_key", settings.omdb_api_key)} saving={!!isSaving["omdb_api_key"]}
                  extra={renderTestButton("omdb", settings.omdb_api_key)} />
                <ApiKeyRow label="TheTVDB API Key (v4)" desc="TheTVDB — documentaries, TV series, specials & archival films"
                  docsUrl="https://thetvdb.com/api-information"
                  placeholder="Paste TheTVDB v4 Project API Key…"
                  tooltip="Get a free personal v4 API key from thetvdb.com → Dashboard → API Keys. Used as an automatic metadata & poster fallback when TMDb doesn't cover a documentary or series."
                  value={settings.thetvdb_api_key}
                  onChange={v => { setSettings(s => ({ ...s, thetvdb_api_key: v })); setApiTest(t => ({ ...t, thetvdb: "idle" })); }}
                  onSave={() => saveSetting("thetvdb_api_key", settings.thetvdb_api_key)} saving={!!isSaving["thetvdb_api_key"]}
                  extra={renderTestButton("thetvdb", settings.thetvdb_api_key)} />
                <ApiKeyRow label="AniList API Key" desc="Anime metadata, season/episode data, artwork (optional)"
                  docsUrl="https://anilist.co/settings/developer"
                  placeholder="Optional — leave blank for public anime lookups…"
                  tooltip="Optional: AniList public metadata queries work without a key. Only needed if you want to link a personal AniList OAuth Access Token from anilist.co/settings/developer."
                  value={settings.anilist_api_key}
                  onChange={v => { setSettings(s => ({ ...s, anilist_api_key: v })); setApiTest(t => ({ ...t, anilist: "idle" })); }}
                  onSave={() => saveSetting("anilist_api_key", settings.anilist_api_key)} saving={!!isSaving["anilist_api_key"]}
                  extra={renderTestButton("anilist", settings.anilist_api_key, true)} />
                <ApiKeyRow label="OpenSubtitles API Key" desc="OpenSubtitles.com — automatic subtitle search & download"
                  docsUrl="https://www.opensubtitles.com/consumers"
                  placeholder="Paste OpenSubtitles Consumer API Key…"
                  tooltip="Use the 'API Key' (not your account password or token) generated after creating a Consumer App at opensubtitles.com/consumers. Sent via the Api-Key header."
                  value={settings.opensubtitles_api_key}
                  onChange={v => { setSettings(s => ({ ...s, opensubtitles_api_key: v })); setApiTest(t => ({ ...t, opensubtitles: "idle" })); }}
                  onSave={() => saveSetting("opensubtitles_api_key", settings.opensubtitles_api_key)} saving={!!isSaving["opensubtitles_api_key"]}
                  extra={renderTestButton("opensubtitles", settings.opensubtitles_api_key)} />

                <CustomRestDbBuilder />
              </div>
            )}

            {activeTab === "broadcast" && (
              <div className="space-y-6 max-w-2xl">
                <div>
                  <p className="text-[10px] font-bold text-gray-400 uppercase tracking-wider mb-3">HLS TRANSCODE QUALITY</p>
                  <div className="grid grid-cols-2 gap-3">
                    {QUALITY_PRESETS.map(p => (
                      <button key={p.id} onClick={() => saveSetting("hls_quality", p.id)}
                        className={`p-3 rounded-lg border text-left transition-all ${settings.hls_quality === p.id ? "bg-accent/10 border-accent/50 text-accent" : "bg-gray-900/50 border-gray-800 text-gray-400 hover:border-gray-600"}`}>
                        <div className="flex items-center justify-between text-xs font-bold">
                          <span>{p.label}</span>
                          {settings.hls_quality === p.id && <Check size={12} className="text-accent" />}
                        </div>
                        <div className="text-[9px] mt-0.5 opacity-70">{p.desc}</div>
                      </button>
                    ))}
                  </div>
                </div>
                <div className="grid grid-cols-2 gap-4">
                  {(["default_subtitle_lang","default_audio_lang"] as (keyof AppSettings)[]).map(key => (
                    <div key={key}>
                      <p className="text-[10px] font-bold text-gray-400 uppercase tracking-wider mb-2">
                        {key === "default_subtitle_lang" ? "Default Subtitle Language" : "Default Audio Language"}
                      </p>
                      <select value={settings[key]}
                        onChange={e => { const v = e.target.value; setSettings(s => ({ ...s, [key]: v })); saveSetting(key, v); }}
                        className="w-full bg-gray-900 border border-gray-800 rounded px-3 py-2 text-[11px] font-mono text-gray-300 focus:outline-none focus:border-accent/50">
                        {COMMON_LANGS.map(l => <option key={l} value={l}>{l.toUpperCase()}</option>)}
                      </select>
                    </div>
                  ))}
                </div>

                {/* Subtitle Appearance Controls */}
                <div className="pt-4 border-t border-gray-800/80 space-y-4">
                  <p className="text-[10px] font-bold text-gray-400 uppercase tracking-wider">SUBTITLE APPEARANCE (ALL PLAYERS)</p>

                  <div className="grid grid-cols-2 gap-4">
                    <div>
                      <p className="text-[10px] font-bold text-gray-500 uppercase tracking-wider mb-2">Font Size</p>
                      <div className="grid grid-cols-4 gap-1.5">
                        {([
                          { id: "small", label: "S" },
                          { id: "medium", label: "M" },
                          { id: "large", label: "L" },
                          { id: "xl", label: "XL" },
                        ] as { id: SubtitleSize; label: string }[]).map((opt) => (
                          <button
                            key={opt.id}
                            type="button"
                            onClick={() => {
                              const next = { ...settings, sub_font_size: opt.id };
                              setSettings(next);
                              saveSetting("sub_font_size", opt.id);
                              broadcastSubtitleStyle({ size: opt.id, position: next.sub_position, color: next.sub_color, bgEnabled: next.sub_bg_enabled !== "false" });
                            }}
                            className={`py-1.5 rounded border text-[10px] font-bold transition-all ${
                              settings.sub_font_size === opt.id
                                ? "bg-accent/15 border-accent/60 text-accent"
                                : "bg-gray-900/60 border-gray-800 text-gray-400 hover:border-gray-600"
                            }`}
                          >
                            {opt.label}
                          </button>
                        ))}
                      </div>
                    </div>

                    <div>
                      <p className="text-[10px] font-bold text-gray-500 uppercase tracking-wider mb-2">Position</p>
                      <div className="grid grid-cols-3 gap-1.5">
                        {([
                          { id: "bottom", label: "Bottom" },
                          { id: "lower_mid", label: "Mid" },
                          { id: "top", label: "Top" },
                        ] as { id: SubtitlePosition; label: string }[]).map((opt) => (
                          <button
                            key={opt.id}
                            type="button"
                            onClick={() => {
                              const next = { ...settings, sub_position: opt.id };
                              setSettings(next);
                              saveSetting("sub_position", opt.id);
                              broadcastSubtitleStyle({ size: next.sub_font_size, position: opt.id, color: next.sub_color, bgEnabled: next.sub_bg_enabled !== "false" });
                            }}
                            className={`py-1.5 rounded border text-[10px] font-bold transition-all ${
                              settings.sub_position === opt.id
                                ? "bg-accent/15 border-accent/60 text-accent"
                                : "bg-gray-900/60 border-gray-800 text-gray-400 hover:border-gray-600"
                            }`}
                          >
                            {opt.label}
                          </button>
                        ))}
                      </div>
                    </div>
                  </div>

                  <div className="grid grid-cols-2 gap-4">
                    <div>
                      <p className="text-[10px] font-bold text-gray-500 uppercase tracking-wider mb-2">Text Color</p>
                      <div className="flex items-center gap-2">
                        {([
                          { id: "#ffffff", label: "White" },
                          { id: "#fde047", label: "Yellow" },
                          { id: "#67e8f9", label: "Cyan" },
                          { id: "#86efac", label: "Green" },
                        ] as { id: SubtitleColor; label: string }[]).map((opt) => (
                          <button
                            key={opt.id}
                            type="button"
                            onClick={() => {
                              const next = { ...settings, sub_color: opt.id };
                              setSettings(next);
                              saveSetting("sub_color", opt.id);
                              broadcastSubtitleStyle({ size: next.sub_font_size, position: next.sub_position, color: opt.id, bgEnabled: next.sub_bg_enabled !== "false" });
                            }}
                            className={`flex items-center space-x-1.5 px-2.5 py-1.5 rounded border text-[10px] font-bold transition-all ${
                              settings.sub_color === opt.id
                                ? "bg-accent/15 border-accent/60 text-white"
                                : "bg-gray-900/60 border-gray-800 text-gray-400 hover:border-gray-600"
                            }`}
                          >
                            <span className="w-2.5 h-2.5 rounded-full border border-white/30" style={{ backgroundColor: opt.id }} />
                            <span>{opt.label}</span>
                          </button>
                        ))}
                      </div>
                    </div>

                    <div>
                      <p className="text-[10px] font-bold text-gray-500 uppercase tracking-wider mb-2">Background</p>
                      <div className="grid grid-cols-2 gap-1.5">
                        {[
                          { id: "true", label: "Dark Box" },
                          { id: "false", label: "No Background" },
                        ].map((opt) => (
                          <button
                            key={opt.id}
                            type="button"
                            onClick={() => {
                              const next = { ...settings, sub_bg_enabled: opt.id };
                              setSettings(next);
                              saveSetting("sub_bg_enabled", opt.id);
                              broadcastSubtitleStyle({ size: next.sub_font_size, position: next.sub_position, color: next.sub_color, bgEnabled: opt.id !== "false" });
                            }}
                            className={`py-1.5 rounded border text-[10px] font-bold transition-all ${
                              settings.sub_bg_enabled === opt.id
                                ? "bg-accent/15 border-accent/60 text-accent"
                                : "bg-gray-900/60 border-gray-800 text-gray-400 hover:border-gray-600"
                            }`}
                          >
                            {opt.label}
                          </button>
                        ))}
                      </div>
                    </div>
                  </div>

                  {/* Live Subtitle Style Preview */}
                  <div className="relative h-24 rounded-lg border border-gray-800 bg-gradient-to-br from-slate-900 via-gray-950 to-zinc-900 overflow-hidden flex items-center justify-center">
                    <span className="absolute top-1.5 left-2.5 text-[8px] font-bold uppercase tracking-widest text-gray-600">
                      LIVE PREVIEW
                    </span>
                    <div
                      className="absolute left-1/2 -translate-x-1/2 font-sans font-extrabold rounded-lg max-w-[90%] text-center leading-snug whitespace-nowrap"
                      style={getSubtitleOverlayStyle(
                        {
                          size: settings.sub_font_size,
                          position: settings.sub_position,
                          color: settings.sub_color,
                          bgEnabled: settings.sub_bg_enabled !== "false",
                        },
                        { compact: true }
                      )}
                    >
                      This is how your subtitles will look.
                    </div>
                  </div>
                </div>
              </div>
            )}

            {activeTab === "appearance" && (() => {
              const mode = settings.seasonal_theme_mode || "auto";
              const isHidden = mode === "off";
              const { theme: resolvedToday, matchingToday } = resolveActiveSeasonalTheme(mode);
              return (
                <div className="space-y-6 max-w-3xl">
                  {/* Interface Language Selector (English default / Français) */}
                  <div className="bg-panel border border-gray-800 rounded-lg p-4 flex items-center justify-between gap-4">
                    <div>
                      <p className="text-[10px] font-bold text-gray-300 uppercase tracking-wider">
                        {t("ui_language", uiLang)}
                      </p>
                      <p className="text-[10px] text-gray-500 mt-0.5">
                        {t("ui_language_desc", uiLang)}
                      </p>
                    </div>
                    <div className="flex items-center space-x-2 shrink-0">
                      {([
                        { id: "en", label: "🇬🇧 English" },
                        { id: "fr", label: "🇫🇷 Français" },
                      ] as { id: AppLanguage; label: string }[]).map((opt) => (
                        <button
                          key={opt.id}
                          type="button"
                          onClick={() => {
                            setSettings(s => ({ ...s, app_language: opt.id }));
                            broadcastAppLanguage(opt.id);
                            saveSetting("app_language", opt.id);
                          }}
                          className={`px-3 py-1.5 rounded border text-[10px] font-bold transition-all ${
                            settings.app_language === opt.id
                              ? "bg-accent/15 border-accent/60 text-accent"
                              : "bg-gray-900/60 border-gray-800 text-gray-400 hover:border-gray-600"
                          }`}
                        >
                          {opt.label}
                        </button>
                      ))}
                    </div>
                  </div>

                  {/* Hide / Auto Toggle Card */}
                  <div className="bg-panel border border-gray-800 rounded-lg p-4 space-y-4">
                    <div className="flex items-start justify-between gap-4">
                      <div>
                        <p className="text-xs font-bold text-gray-200 uppercase tracking-wider flex items-center space-x-2">
                          <Sparkles size={13} className="text-accent" />
                          <span>Seasonal Celebration Themes</span>
                        </p>
                        <p className="text-[10px] text-gray-500 mt-1 leading-relaxed">
                          Automatically adapts the studio palette on global celebrations throughout the year.
                        </p>
                      </div>
                      <button
                        type="button"
                        onClick={() => handleSeasonalThemeModeChange(isHidden ? "auto" : "off")}
                        className={`shrink-0 flex items-center space-x-1.5 px-3 py-2 rounded-lg border text-[10px] font-bold transition-all ${
                          isHidden
                            ? "bg-accent/15 border-accent/50 text-accent"
                            : "bg-gray-900 border-gray-700 text-gray-400 hover:text-gray-200 hover:border-gray-500"
                        }`}
                      >
                        <EyeOff size={12} />
                        <span>{isHidden ? "THEMES HIDDEN (NORMAL)" : "HIDE SEASONAL THEMES"}</span>
                      </button>
                    </div>

                    <div className="flex flex-wrap items-center gap-2 pt-2 border-t border-gray-800/80 text-[10px]">
                      <button
                        type="button"
                        onClick={() => handleSeasonalThemeModeChange("auto")}
                        className={`px-3 py-1.5 rounded border font-bold transition-all ${
                          mode === "auto"
                            ? "bg-accent text-background border-accent"
                            : "bg-gray-900 border-gray-800 text-gray-400 hover:text-gray-200"
                        }`}
                      >
                        AUTO (CALENDAR)
                      </button>
                      <button
                        type="button"
                        onClick={() => handleSeasonalThemeModeChange("off")}
                        className={`px-3 py-1.5 rounded border font-bold transition-all flex items-center space-x-1.5 ${
                          mode === "off"
                            ? "bg-accent text-background border-accent"
                            : "bg-gray-900 border-gray-800 text-gray-400 hover:text-gray-200"
                        }`}
                      >
                        <span className="flex space-x-0.5">
                          {DEFAULT_STUDIO_PALETTE.swatches.map((hex, i) => (
                            <span key={i} className="w-2 h-2 rounded-full border border-white/20" style={{ backgroundColor: hex }} />
                          ))}
                        </span>
                        <span>NORMAL STUDIO ONLY</span>
                      </button>
                      <span className="text-gray-500 ml-auto">
                        {isHidden
                          ? "Seasonal themes hidden — using Default Studio Theme."
                          : resolvedToday
                          ? `Active: ${resolvedToday.emoji} ${resolvedToday.name}${matchingToday.length > 1 && mode === "auto" ? ` (random from ${matchingToday.length} today)` : ""}`
                          : "Today: Default Studio Theme (no celebration today)"}
                      </span>
                    </div>
                  </div>
                </div>
              );
            })()}

            {activeTab === "shortcuts" && (
              <div className="space-y-6 max-w-2xl">
                <div className="flex items-center justify-between">
                  <div>
                    <p className="text-[10px] font-bold text-gray-300 uppercase tracking-wider flex items-center space-x-1.5">
                      <Keyboard size={12} className="text-accent" />
                      <span>KEYBOARD SHORTCUTS</span>
                    </p>
                    <p className="text-[10px] text-gray-500 mt-0.5">
                      Click any shortcut key below, then press a new key on your keyboard to rebind it.
                    </p>
                  </div>
                  <button
                    type="button"
                    onClick={async () => {
                      setCapturingAction(null);
                      await resetKeyBindings();
                      showToast("Shortcuts reset to defaults", "success");
                    }}
                    className="flex items-center space-x-1.5 px-3 py-1.5 rounded border border-gray-700 bg-gray-900 hover:border-accent/50 hover:text-accent text-[10px] font-bold text-gray-300 transition-colors"
                  >
                    <RotateCcw size={11} />
                    <span>RESET TO DEFAULTS</span>
                  </button>
                </div>

                {(["On Air", "The Grid", "General"] as const).map((category) => (
                  <div key={category} className="space-y-2">
                    <div className="text-[10px] font-bold text-gray-500 uppercase tracking-widest border-b border-gray-800 pb-1">
                      {category}
                    </div>
                    <div className="space-y-1.5">
                      {KEY_BINDING_SPECS.filter((s) => s.category === category).map((spec) => {
                        const isCapturing = capturingAction === spec.action;
                        const currentKey = keyBindings[spec.action];
                        const isModified = currentKey !== spec.defaultKey;
                        return (
                          <div
                            key={spec.action}
                            className={`flex items-center justify-between p-2.5 rounded-lg border transition-colors ${
                              isCapturing
                                ? "bg-accent/10 border-accent"
                                : "bg-gray-900/70 border-gray-800 hover:border-gray-700"
                            }`}
                          >
                            <div>
                              <div className="text-xs font-bold text-gray-200">{spec.label}</div>
                              {isModified && (
                                <div className="text-[9px] text-gray-500 mt-0.5">
                                  Default: {formatKeyLabel(spec.defaultKey)}
                                </div>
                              )}
                            </div>
                            <div className="flex items-center space-x-2">
                              {isCapturing && (
                                <button
                                  type="button"
                                  onClick={() => setCapturingAction(null)}
                                  className="text-[10px] text-gray-400 hover:text-gray-200 px-2 py-1 rounded border border-gray-700"
                                >
                                  CANCEL
                                </button>
                              )}
                              <button
                                type="button"
                                onClick={() => setCapturingAction(isCapturing ? null : spec.action)}
                                className={`min-w-[88px] px-3 py-1.5 rounded text-[11px] font-bold font-mono border transition-all text-center ${
                                  isCapturing
                                    ? "bg-accent text-background border-accent animate-pulse"
                                    : "bg-gray-950 text-accent border-gray-700 hover:border-accent/60"
                                }`}
                              >
                                {isCapturing ? "PRESS KEY…" : formatKeyLabel(currentKey)}
                              </button>
                            </div>
                          </div>
                        );
                      })}
                    </div>
                  </div>
                ))}
              </div>
            )}

            {activeTab === "library" && (
              <div className="space-y-6 max-w-2xl">
                {/* Offline / Air-Gapped Mode + Local Artwork Cacher */}
                <div className={`rounded-lg border p-4 space-y-3 transition-colors ${
                  settings.offline_mode === "true"
                    ? "bg-emerald-950/25 border-emerald-700/50"
                    : "bg-gray-900/60 border-gray-800"
                }`}>
                  <div className="flex items-start justify-between gap-4">
                    <div className="flex items-start space-x-2.5">
                      <WifiOff size={15} className={settings.offline_mode === "true" ? "text-emerald-400 shrink-0 mt-0.5" : "text-gray-400 shrink-0 mt-0.5"} />
                      <div>
                        <div className="text-[10px] font-bold tracking-wider uppercase text-gray-200">
                          OFFLINE / AIR-GAPPED MODE
                        </div>
                        <p className="text-[10px] text-gray-400 mt-0.5 leading-relaxed">
                          Stops all outbound internet traffic (auto-updater, TMDb/OMDb/AniList/OpenSubtitles pings &amp; background backfills) once your library is established.
                        </p>
                      </div>
                    </div>
                    <button
                      type="button"
                      onClick={handleToggleOfflineMode}
                      className={`shrink-0 px-3 py-1.5 rounded border text-[10px] font-bold transition-all ${
                        settings.offline_mode === "true"
                          ? "bg-emerald-500/20 border-emerald-500/60 text-emerald-300"
                          : "bg-gray-950 border-gray-700 text-gray-400 hover:text-gray-200"
                      }`}
                    >
                      {settings.offline_mode === "true" ? "● OFFLINE ENABLED" : "ONLINE (NORMAL)"}
                    </button>
                  </div>
                  <div className="flex items-center justify-between pt-2 border-t border-gray-800/80 gap-3">
                    <span className="text-[9px] text-gray-500">
                      Before going offline, cache any remaining remote posters &amp; backdrops to local disk.
                    </span>
                    <button
                      type="button"
                      onClick={handleCacheAllArtwork}
                      disabled={isCachingArtwork || settings.offline_mode === "true"}
                      title={settings.offline_mode === "true" ? "Disable Offline Mode temporarily to download remote artwork" : "Download all remote poster & backdrop URLs to local disk"}
                      className="shrink-0 flex items-center space-x-1.5 px-3 py-1.5 rounded border border-accent/40 bg-accent/10 hover:bg-accent/20 text-accent text-[10px] font-bold transition-colors disabled:opacity-40"
                    >
                      <HardDriveDownload size={12} className={isCachingArtwork ? "animate-bounce" : ""} />
                      <span>{isCachingArtwork ? "CACHING ARTWORK…" : "CACHE ALL ARTWORK LOCALLY"}</span>
                    </button>
                  </div>
                </div>

                {/* Idle 10-bit AV1 Legacy Codec Converter */}
                <div className={`rounded-lg border p-4 space-y-2 transition-colors ${
                  settings.auto_av1_legacy_convert === "true"
                    ? "bg-amber-950/20 border-amber-600/50"
                    : "bg-gray-900/60 border-gray-800"
                }`}>
                  <div className="flex items-start justify-between gap-4">
                    <div className="flex items-start space-x-2.5">
                      <Film size={15} className={settings.auto_av1_legacy_convert === "true" ? "text-amber-400 shrink-0 mt-0.5" : "text-gray-400 shrink-0 mt-0.5"} />
                      <div>
                        <div className="text-[10px] font-bold tracking-wider uppercase text-gray-200">
                          IDLE 10-BIT AV1 LEGACY CONVERTER
                        </div>
                        <p className="text-[10px] text-gray-400 mt-0.5 leading-relaxed">
                          Automatically converts legacy codecs (AVI, XviD, DivX, MPEG-2, WMV, MPEG-4) to 10-bit SVT-AV1 MKV when the app is idle (never touches H.264, H.265/HEVC, VP9, or AV1). Yields immediately during live broadcast; progress is shown in the system tray.
                        </p>
                      </div>
                    </div>
                    <button
                      type="button"
                      onClick={handleToggleAutoAv1}
                      className={`shrink-0 px-3 py-1.5 rounded border text-[10px] font-bold transition-all ${
                        settings.auto_av1_legacy_convert === "true"
                          ? "bg-amber-500/20 border-amber-500/60 text-amber-300"
                          : "bg-gray-950 border-gray-700 text-gray-400 hover:text-gray-200"
                      }`}
                    >
                      {settings.auto_av1_legacy_convert === "true" ? "● AV1 IDLE ACTIVE" : "DISABLED"}
                    </button>
                  </div>
                  <div className="flex items-center justify-between pt-2 border-t border-gray-800/80 gap-3">
                    <span className="text-[9.5px] text-gray-400">
                      <strong className="text-gray-200">Keep Original File:</strong> Preserve the original file on disk alongside the new AV1 <code className="text-gray-300">.mkv</code> (saves as <code className="text-gray-300">.av1.mkv</code> if source is already <code className="text-gray-300">.mkv</code>).
                    </span>
                    <button
                      type="button"
                      onClick={handleToggleAv1KeepOriginal}
                      className={`shrink-0 px-3 py-1 rounded border text-[9.5px] font-bold transition-all ${
                        settings.av1_keep_original === "true"
                          ? "bg-emerald-500/15 border-emerald-500/50 text-emerald-300"
                          : "bg-rose-950/30 border-rose-700/50 text-rose-300 hover:bg-rose-950/50"
                      }`}
                    >
                      {settings.av1_keep_original === "true" ? "✓ KEEP ORIGINAL" : "DELETE ORIGINAL"}
                    </button>
                  </div>
                </div>

                <div>
                  <div className="flex items-center justify-between mb-2">
                    <div>
                      <p className="text-[10px] font-bold text-gray-400 uppercase tracking-wider">WATCHED &amp; AUTO-SCANNED DIRECTORIES</p>
                      <p className="text-[9px] text-gray-500 mt-0.5">
                        Automatically scanned on app startup &amp; monitored live by the OS for new or modified media files.
                      </p>
                    </div>
                    <div className="flex items-center space-x-2 shrink-0">
                      {watchedPaths.length > 0 && (
                        <button
                          type="button"
                          onClick={handleScanAllWatchedPaths}
                          disabled={isScanningPaths}
                          className="flex items-center space-x-1.5 px-2.5 py-1.5 rounded border border-gray-700 bg-gray-900 hover:border-accent/50 hover:text-accent text-[10px] font-bold text-gray-300 transition-colors disabled:opacity-50"
                        >
                          <RefreshCw size={11} className={isScanningPaths ? "animate-spin" : ""} />
                          <span>{isScanningPaths ? "SCANNING…" : "SCAN ALL NOW"}</span>
                        </button>
                      )}
                      <button
                        type="button"
                        onClick={handleAddWatchedFolder}
                        disabled={isScanningPaths}
                        className="flex items-center space-x-1.5 px-3 py-1.5 rounded bg-accent text-background hover:bg-accent/90 text-[10px] font-bold transition-colors disabled:opacity-50"
                      >
                        <FolderPlus size={12} />
                        <span>ADD FOLDER</span>
                      </button>
                    </div>
                  </div>
                  <div className="flex items-center justify-between mb-2.5 px-2.5 py-1.5 rounded bg-emerald-950/30 border border-emerald-800/40 text-[9px] text-emerald-300">
                    <span>● AUTO-SCAN ON STARTUP &amp; LIVE OS WATCHER ACTIVE</span>
                    <span className="text-emerald-400/80">{watchedPaths.length} folder(s)</span>
                  </div>
                  {watchedPaths.length === 0 ? (
                    <div className="text-xs text-gray-500 py-6 text-center border border-gray-800 rounded-lg">
                      No directories configured yet. Click <span className="text-accent font-bold">ADD FOLDER</span> above to start watching a media folder.
                    </div>
                  ) : watchedPaths.map(path => (
                    <div key={path} className="flex items-center justify-between p-2.5 mb-2 bg-gray-900 border border-gray-800 rounded-lg">
                      <span className="text-[10px] text-gray-300 font-mono truncate flex-1 mr-2">{path}</span>
                      <button onClick={() => removePath(path)} className="shrink-0 text-rose-500/60 hover:text-rose-400 transition-colors" title="Remove watched folder">
                        <Trash2 size={12} />
                      </button>
                    </div>
                  ))}
                </div>
                {/* LIBRARY FILTERS EDITOR */}
                <div className="bg-panel border border-gray-800 rounded-lg p-4 space-y-3">
                  <div className="flex items-center justify-between">
                    <div className="flex items-center space-x-2">
                      <Filter size={13} className="text-accent" />
                      <div>
                        <p className="text-[11px] font-bold text-gray-200 uppercase tracking-wider">LIBRARY FILTERS &amp; TABS</p>
                        <p className="text-[10px] text-gray-500">Show, hide, rename, or create custom category filters in the Library bar.</p>
                      </div>
                    </div>
                    <button
                      type="button"
                      onClick={async () => {
                        await saveLibraryFilters(DEFAULT_LIBRARY_FILTERS);
                        showToast("Library filters reset to defaults", "info");
                      }}
                      className="flex items-center space-x-1 text-[10px] font-bold text-gray-400 hover:text-accent border border-gray-800 hover:border-accent/40 rounded px-2 py-1"
                    >
                      <RotateCcw size={10} /><span>RESET</span>
                    </button>
                  </div>

                  <div className="space-y-1.5 max-h-48 overflow-y-auto pr-1">
                    {libraryFilters.map((f) => (
                      <div key={f.id} className="flex items-center justify-between bg-gray-900/70 border border-gray-800 rounded px-2.5 py-1.5 text-[10px] gap-2">
                        <label className="flex items-center space-x-2 cursor-pointer shrink-0">
                          <input
                            type="checkbox"
                            checked={f.enabled}
                            disabled={f.id === "All"}
                            onChange={async (e) => {
                              const next = libraryFilters.map((x) =>
                                x.id === f.id ? { ...x, enabled: e.target.checked } : x
                              );
                              await saveLibraryFilters(next);
                            }}
                            className="accent-cyan-400"
                          />
                        </label>
                        <input
                          type="text"
                          value={f.label}
                          disabled={f.id === "All"}
                          onChange={async (e) => {
                            const next = libraryFilters.map((x) =>
                              x.id === f.id ? { ...x, label: e.target.value } : x
                            );
                            await saveLibraryFilters(next);
                          }}
                          className="bg-transparent text-gray-200 font-bold focus:outline-none focus:text-accent flex-1 min-w-0"
                        />
                        <span className="text-[9px] text-gray-500 truncate max-w-[180px]">
                          {f.kind === "custom"
                            ? [
                                f.tags?.length ? `tags:${f.tags.join(",")}` : "",
                                f.genres?.length ? `genres:${f.genres.join(",")}` : "",
                                f.maxDurationMin ? `≤${f.maxDurationMin}m` : "",
                              ].filter(Boolean).join(" · ") || "custom"
                            : f.kind}
                        </span>
                        {!f.builtIn && (
                          <button
                            type="button"
                            onClick={async () => {
                              await saveLibraryFilters(libraryFilters.filter((x) => x.id !== f.id));
                              showToast(`Removed filter "${f.label}"`, "info");
                            }}
                            className="text-gray-500 hover:text-rose-400 p-0.5"
                            title="Delete custom filter"
                          >
                            <Trash2 size={11} />
                          </button>
                        )}
                      </div>
                    ))}
                  </div>

                  {/* Add Custom Filter */}
                  <div className="pt-2 border-t border-gray-800/80 grid grid-cols-2 sm:grid-cols-4 gap-2">
                    <input
                      type="text"
                      placeholder="Filter name (e.g. Short Docs)"
                      value={newFilterLabel}
                      onChange={(e) => setNewFilterLabel(e.target.value)}
                      className="bg-gray-900 border border-gray-800 rounded px-2 py-1.5 text-[10px] text-gray-200 focus:outline-none focus:border-accent"
                    />
                    <input
                      type="text"
                      placeholder="Tags (comma-sep)"
                      value={newFilterTags}
                      onChange={(e) => setNewFilterTags(e.target.value)}
                      className="bg-gray-900 border border-gray-800 rounded px-2 py-1.5 text-[10px] text-gray-200 focus:outline-none focus:border-accent"
                    />
                    <input
                      type="text"
                      placeholder="Genres (comma-sep)"
                      value={newFilterGenres}
                      onChange={(e) => setNewFilterGenres(e.target.value)}
                      className="bg-gray-900 border border-gray-800 rounded px-2 py-1.5 text-[10px] text-gray-200 focus:outline-none focus:border-accent"
                    />
                    <div className="flex space-x-1">
                      <input
                        type="number"
                        min={0}
                        placeholder="Max min"
                        value={newFilterMaxMin}
                        onChange={(e) => setNewFilterMaxMin(e.target.value)}
                        className="w-20 bg-gray-900 border border-gray-800 rounded px-2 py-1.5 text-[10px] text-gray-200 focus:outline-none focus:border-accent"
                      />
                      <button
                        type="button"
                        onClick={async () => {
                          const label = newFilterLabel.trim();
                          if (!label) {
                            showToast("Enter a filter name first", "error");
                            return;
                          }
                          const parseList = (s: string) => s.split(",").map((x) => x.trim()).filter(Boolean);
                          const nextFilter: LibraryFilterConfig = {
                            id: `custom_${Date.now()}`,
                            label,
                            enabled: true,
                            builtIn: false,
                            kind: "custom",
                            tags: parseList(newFilterTags),
                            genres: parseList(newFilterGenres),
                            maxDurationMin: newFilterMaxMin ? Number(newFilterMaxMin) : null,
                          };
                          await saveLibraryFilters([...libraryFilters, nextFilter]);
                          setNewFilterLabel("");
                          setNewFilterTags("");
                          setNewFilterGenres("");
                          setNewFilterMaxMin("");
                          showToast(`Created filter "${label}"`, "success");
                        }}
                        className="flex-1 flex items-center justify-center space-x-1 bg-accent/15 hover:bg-accent hover:text-background border border-accent/40 text-accent text-[10px] font-bold px-2 py-1.5 rounded transition-colors"
                      >
                        <Plus size={11} /><span>ADD</span>
                      </button>
                    </div>
                  </div>
                </div>

                {/* AUTOMATIC MEDIA RENAMING */}
                <div className="bg-panel border border-gray-800 rounded-lg p-4 space-y-3">
                  <div className="flex items-center space-x-2">
                    <FileEdit size={13} className="text-accent" />
                    <div>
                      <p className="text-[11px] font-bold text-gray-200 uppercase tracking-wider">AUTOMATIC MEDIA RENAMING</p>
                      <p className="text-[10px] text-gray-500">Standardize filenames on disk &amp; sync co-located `.srt` subtitles using a naming template.</p>
                    </div>
                  </div>

                  <div className="flex flex-wrap gap-1.5">
                    {[
                      { name: "Plex / Jellyfin", tpl: "{Title} ({Year}).{ext}" },
                      { name: "Broadcast Archive", tpl: "[{Year}] {Title} [{Resolution} {Codec}].{ext}" },
                      { name: "Clean Dots", tpl: "{Title}.{Year}.{Resolution}.{ext}" },
                      { name: "Type + Title", tpl: "[{MediaType}] {Title} ({Year}).{ext}" },
                    ].map((preset) => (
                      <button
                        key={preset.name}
                        type="button"
                        onClick={() => { setRenameTemplate(preset.tpl); setRenamePreview([]); }}
                        className={`text-[9px] font-bold px-2.5 py-1 rounded border transition-colors ${
                          renameTemplate === preset.tpl
                            ? "bg-accent/15 border-accent/40 text-accent"
                            : "bg-gray-900 border-gray-800 text-gray-400 hover:text-gray-200"
                        }`}
                      >
                        {preset.name}
                      </button>
                    ))}
                  </div>

                  <div className="flex space-x-2">
                    <input
                      type="text"
                      value={renameTemplate}
                      onChange={(e) => { setRenameTemplate(e.target.value); setRenamePreview([]); }}
                      placeholder="{Title} ({Year}).{ext}"
                      className="flex-1 bg-gray-900 border border-gray-800 rounded px-3 py-1.5 text-[11px] font-mono text-gray-200 focus:outline-none focus:border-accent"
                    />
                    <button
                      type="button"
                      disabled={isPreviewingRename || !renameTemplate.trim()}
                      onClick={async () => {
                        setIsPreviewingRename(true);
                        try {
                          const list = await invoke<Array<{ file_id: string; old_name: string; new_name: string; status: string }>>(
                            "preview_auto_rename_media",
                            { template: renameTemplate }
                          );
                          setRenamePreview(list);
                          const readyCount = list.filter((x) => x.status === "ready").length;
                          showToast(`Preview ready: ${readyCount} file(s) will be renamed`, "info");
                        } catch (e) {
                          showToast(`Preview failed: ${e}`, "error");
                        } finally {
                          setIsPreviewingRename(false);
                        }
                      }}
                      className="px-3 py-1.5 bg-gray-900 hover:bg-gray-800 border border-gray-700 text-gray-200 text-[10px] font-bold rounded transition-colors disabled:opacity-40"
                    >
                      {isPreviewingRename ? "PREVIEWING…" : "PREVIEW"}
                    </button>
                    <button
                      type="button"
                      disabled={isApplyingRename || readyRenameCount === 0}
                      onClick={async () => {
                        setIsApplyingRename(true);
                        try {
                          const res = await invoke<{ renamed: number; skipped: number; failed: number }>(
                            "apply_auto_rename_media",
                            { template: renameTemplate }
                          );
                          showToast(`Renamed ${res.renamed} file(s) (${res.skipped} skipped, ${res.failed} failed)`, "success");
                          setRenamePreview([]);
                          await useLibraryStore.getState().fetchItems(true);
                        } catch (e) {
                          showToast(`Rename failed: ${e}`, "error");
                        } finally {
                          setIsApplyingRename(false);
                        }
                      }}
                      className="px-3 py-1.5 bg-accent/15 hover:bg-accent hover:text-background border border-accent/40 text-accent text-[10px] font-bold rounded transition-colors disabled:opacity-40"
                    >
                      {isApplyingRename ? "RENAMING…" : `APPLY (${readyRenameCount})`}
                    </button>
                  </div>

                  <p className="text-[9px] text-gray-500">
                    Tokens: <code className="text-gray-400">{"{Title}"}</code> <code className="text-gray-400">{"{Year}"}</code> <code className="text-gray-400">{"{Resolution}"}</code> <code className="text-gray-400">{"{Codec}"}</code> <code className="text-gray-400">{"{MediaType}"}</code> <code className="text-gray-400">{"{ext}"}</code>
                  </p>

                  {renamePreview.length > 0 && (
                    <div className="max-h-40 overflow-y-auto bg-gray-950 border border-gray-800 rounded p-2 space-y-1 text-[9.5px] font-mono">
                      {changedRenameItems.slice(0, 50).map((item) => (
                        <div key={item.file_id} className="flex items-center justify-between gap-2 border-b border-gray-900 pb-1">
                          <span className="text-gray-500 truncate flex-1">{item.old_name}</span>
                          <span className="text-accent shrink-0">→</span>
                          <span className="text-gray-200 truncate flex-1">{item.new_name}</span>
                          <span className={`text-[8px] font-bold uppercase px-1.5 py-0.5 rounded shrink-0 ${
                            item.status === "ready" ? "bg-emerald-500/15 text-emerald-400"
                              : item.status === "conflict" ? "bg-amber-500/15 text-amber-400"
                              : "bg-rose-500/15 text-rose-400"
                          }`}>{item.status}</span>
                        </div>
                      ))}
                      {changedRenameItems.length === 0 && (
                        <p className="text-emerald-400 text-center py-1">All library files already match this naming template.</p>
                      )}
                    </div>
                  )}
                </div>

                <div className="bg-rose-950/20 border border-rose-900/40 rounded-lg p-4 space-y-3">
                  <div className="flex items-start space-x-2">
                    <AlertTriangle size={14} className="text-rose-400 shrink-0 mt-0.5" />
                    <div>
                      <div className="text-[10px] font-bold text-rose-400">DANGER ZONE</div>
                      <div className="text-[10px] text-gray-500 mt-0.5 leading-relaxed">
                        Permanently removes records from SQLite (your physical media files on disk are never deleted).
                      </div>
                    </div>
                  </div>

                  {!confirmPurgeTarget ? (
                    <div className="grid grid-cols-2 gap-2">
                      <button
                        type="button"
                        onClick={() => setConfirmPurgeTarget("library")}
                        disabled={isPurging}
                        className="flex items-center justify-center space-x-1.5 bg-rose-950/50 hover:bg-rose-900/60 border border-rose-800/60 text-rose-300 text-[10px] font-bold px-3 py-2 rounded-lg transition-colors disabled:opacity-50"
                      >
                        <Trash2 size={11} />
                        <span>PURGE LIBRARY</span>
                      </button>
                      <button
                        type="button"
                        onClick={() => setConfirmPurgeTarget("schedule")}
                        disabled={isPurging}
                        className="flex items-center justify-center space-x-1.5 bg-rose-950/50 hover:bg-rose-900/60 border border-rose-800/60 text-rose-300 text-[10px] font-bold px-3 py-2 rounded-lg transition-colors disabled:opacity-50"
                      >
                        <Trash2 size={11} />
                        <span>PURGE SCHEDULES</span>
                      </button>
                      <button
                        type="button"
                        onClick={() => setConfirmPurgeTarget("all_keep_settings")}
                        disabled={isPurging}
                        className="flex items-center justify-center space-x-1.5 bg-rose-950/50 hover:bg-rose-900/60 border border-rose-800/60 text-rose-300 text-[10px] font-bold px-3 py-2 rounded-lg transition-colors disabled:opacity-50"
                      >
                        <Trash2 size={11} />
                        <span>PURGE ALL (KEEP SETTINGS)</span>
                      </button>
                      <button
                        type="button"
                        onClick={() => setConfirmPurgeTarget("all")}
                        disabled={isPurging}
                        className="flex items-center justify-center space-x-1.5 bg-rose-700 hover:bg-rose-600 text-white text-[10px] font-bold px-3 py-2 rounded-lg transition-colors disabled:opacity-50"
                      >
                        <Trash2 size={11} />
                        <span>FULL DATABASE RESET</span>
                      </button>
                    </div>
                  ) : (
                    <div className="bg-black/40 border border-rose-500/40 rounded-lg p-3 space-y-2.5">
                      <p className="text-[10px] text-rose-200 leading-relaxed">
                        Confirm permanently deleting{" "}
                        <strong className="text-rose-400">
                          {confirmPurgeTarget === "library" && "all library media items & files"}
                          {confirmPurgeTarget === "schedule" && "all scheduled EPG entries"}
                          {confirmPurgeTarget === "all_keep_settings" && "all library items, schedules & history (keeping settings)"}
                          {confirmPurgeTarget === "all" && "ALL library data, schedules, history, and watched folder paths"}
                        </strong>
                        ? This cannot be undone.
                      </p>
                      <div className="flex items-center space-x-2">
                        <button
                          type="button"
                          onClick={() => setConfirmPurgeTarget(null)}
                          disabled={isPurging}
                          className="px-3 py-1.5 bg-gray-900 hover:bg-gray-800 border border-gray-700 text-gray-300 text-[10px] font-bold rounded transition-colors"
                        >
                          CANCEL
                        </button>
                        <button
                          type="button"
                          onClick={() => purgeDatabase(confirmPurgeTarget)}
                          disabled={isPurging}
                          className="flex items-center space-x-1.5 bg-rose-600 hover:bg-rose-500 disabled:opacity-50 text-white text-[10px] font-extrabold px-4 py-1.5 rounded transition-colors"
                        >
                          {isPurging ? <RefreshCw size={11} className="animate-spin" /> : <Trash2 size={11} />}
                          <span>{isPurging ? "PURGING…" : "YES, CONFIRM PURGE"}</span>
                        </button>
                      </div>
                    </div>
                  )}
                </div>
              </div>
            )}

            {activeTab === "about" && (() => {
              const { theme: activeCelebration } = resolveActiveSeasonalTheme(settings.seasonal_theme_mode || "auto");
              const celebrationRef = activeCelebration ? CELEBRATION_REFERENCES[activeCelebration.id] : null;
              return (
              <div className={activeCelebration ? "grid grid-cols-1 lg:grid-cols-12 gap-5 max-w-6xl items-start" : "max-w-xl space-y-4"}>
                {/* Left Column: Application Version & Software Updates */}
                <div className={activeCelebration ? "lg:col-span-5 space-y-4" : "space-y-4"}>
                  <div className="bg-panel border border-gray-800 rounded-lg p-4 space-y-3">
                    {[["Application","Szklana Skryznka"],["Version",`v${appVersion} (${__GIT_SHA__})`],["Framework","Tauri 2 · Rust · React"],
                      ["Database","SQLite (sqlx)"],["Streaming","FFmpeg HLS + WebKit Playout"],
                      ["Subtitles","OpenSubtitles.com API"],["Metadata","TMDb · OMDb · TheTVDB · AniList · TVmaze"]].map(([label, value]) => (
                      <div key={label} className="flex items-center justify-between text-[10px]">
                        <span className="text-gray-500 font-bold">{label}</span>
                        <span className="text-gray-300 font-mono">{value}</span>
                      </div>
                    ))}
                  </div>
                  <div className="bg-panel border border-gray-800 rounded-lg p-4 space-y-3">
                    <div className="flex items-center justify-between">
                      <div>
                        <p className="text-[10px] font-bold text-gray-300 uppercase tracking-wider">SOFTWARE UPDATES (macOS &amp; Windows)</p>
                        <p className="text-[9px] text-gray-500 mt-0.5">Signed automatic updates via GitHub Releases</p>
                      </div>
                      <button
                        type="button"
                        onClick={handleCheckForUpdates}
                        disabled={updateState === "checking" || updateState === "downloading"}
                        className="flex items-center space-x-1.5 px-3 py-1.5 text-[10px] font-bold rounded border bg-accent/10 border-accent/30 text-accent hover:bg-accent hover:text-background transition-all disabled:opacity-50"
                      >
                        <RefreshCw size={10} className={updateState === "checking" ? "animate-spin" : ""} />
                        <span>{updateState === "checking" ? "CHECKING…" : "CHECK FOR UPDATES"}</span>
                      </button>
                    </div>

                    {updateState === "up-to-date" && (
                      <div className="text-[10px] text-emerald-400 flex items-center space-x-1.5 pt-1">
                        <Check size={11} />
                        <span>You are running the latest version (v{appVersion}).</span>
                      </div>
                    )}

                    {updateState === "available" && availableUpdate && (
                      <div className="bg-cyan-950/40 border border-accent/30 rounded p-3 space-y-2">
                        <div className="flex items-center justify-between">
                          <span className="text-xs font-bold text-accent">Version v{availableUpdate.version} available</span>
                          <button
                            type="button"
                            onClick={handleInstallUpdate}
                            className="flex items-center space-x-1 bg-accent hover:bg-cyan-400 text-background text-[10px] font-extrabold px-3 py-1 rounded transition-colors"
                          >
                            <Download size={10} />
                            <span>INSTALL &amp; RELAUNCH</span>
                          </button>
                        </div>
                        {availableUpdate.body && (
                          <p className="text-[10px] text-gray-400 whitespace-pre-line leading-relaxed">{availableUpdate.body}</p>
                        )}
                      </div>
                    )}

                    {updateState === "downloading" && (
                      <div className="space-y-1.5 pt-1">
                        <div className="flex justify-between text-[10px] text-accent font-bold">
                          <span>Downloading &amp; verifying signature…</span>
                          <span>{updateProgress}%</span>
                        </div>
                        <div className="w-full h-1.5 bg-gray-900 rounded-full overflow-hidden border border-gray-800">
                          <div className="h-full bg-accent transition-all duration-200" style={{ width: `${updateProgress}%` }} />
                        </div>
                      </div>
                    )}

                    {updateState === "error" && (
                      <div className="text-[10px] text-rose-400 pt-1">
                        Could not check for updates: {updateError}
                      </div>
                    )}
                  </div>

                  {/* Diagnostic Logs (Open folder or Copy last 150 lines) */}
                  <div className="pt-3 border-t border-gray-800 space-y-2">
                    <div className="text-[9px] font-bold uppercase tracking-widest text-gray-500">
                      DIAGNOSTIC LOGS
                    </div>
                    <div className="flex gap-2">
                      <button
                        type="button"
                        onClick={async () => {
                          try {
                            await invoke("open_logs_folder");
                          } catch (e) {
                            showToast(`Failed to open logs folder: ${e}`, "error");
                          }
                        }}
                        className="flex-1 px-2.5 py-1.5 rounded border border-gray-700 bg-gray-900 hover:border-accent/50 hover:text-accent text-gray-300 text-[10px] font-bold transition-colors"
                      >
                        OPEN LOGS FOLDER
                      </button>
                      <button
                        type="button"
                        onClick={async () => {
                          try {
                            const text = await invoke<string>("get_recent_logs", { lines: 150 });
                            await navigator.clipboard.writeText(text);
                            showToast("Copied last 150 log lines to clipboard", "success");
                          } catch (e) {
                            showToast(`Failed to copy logs: ${e}`, "error");
                          }
                        }}
                        className="flex-1 px-2.5 py-1.5 rounded border border-accent/40 bg-accent/10 hover:bg-accent hover:text-background text-accent text-[10px] font-bold transition-colors"
                      >
                        COPY RECENT LOGS
                      </button>
                    </div>
                  </div>
                  <p className="text-[9px] text-gray-600 text-center">Personal broadcast station — local-first, self-hosted, always-on.</p>
                </div>

                {/* Right Column: Expanded Ongoing Celebration Cultural Guide & References */}
                {activeCelebration && (
                  <div className="lg:col-span-7 bg-panel border border-accent/40 rounded-lg p-5 space-y-4 shadow-[0_0_24px_-8px_rgb(var(--color-accent)/0.38)]">
                    <div className="flex items-start justify-between gap-3">
                      <div className="flex items-center space-x-3">
                        <img
                          src={getSeasonalIconUrl(activeCelebration.id)}
                          alt={activeCelebration.name}
                          className="w-10 h-10 shrink-0 object-contain drop-shadow-[0_0_8px_rgb(var(--color-accent)/0.45)]"
                        />
                        <div>
                          <div className="text-[9px] font-bold uppercase tracking-widest text-accent">
                            ONGOING CELEBRATION THEME
                          </div>
                          <div className="text-sm font-extrabold text-gray-100 mt-0.5">
                            {activeCelebration.emoji} {activeCelebration.name}
                          </div>
                          <div className="text-[10px] text-accent/80 font-bold mt-0.5">
                            {activeCelebration.region} · {activeCelebration.dateLabel}
                          </div>
                        </div>
                      </div>
                      <div className="flex items-center space-x-1.5 shrink-0 pt-1">
                        {activeCelebration.palette.swatches.map((hex, i) => (
                          <span key={i} className="w-3 h-3 rounded-full border border-white/25" style={{ backgroundColor: hex }} />
                        ))}
                      </div>
                    </div>

                    <div className="space-y-2">
                      <p className="text-[11px] text-gray-200 leading-relaxed font-sans">
                        {celebrationRef?.extendedDetails ?? activeCelebration.details}
                      </p>
                      {celebrationRef && (
                        <p className="text-[10px] text-gray-400 leading-relaxed font-sans">
                          {activeCelebration.details}
                        </p>
                      )}
                    </div>

                    {celebrationRef && (
                      <div className="grid grid-cols-1 md:grid-cols-2 gap-3 pt-3 border-t border-gray-800/80">
                        <div className="bg-surface/60 border border-gray-800/70 rounded-md p-3 space-y-2">
                          <div className="flex items-center space-x-1.5 text-[9px] font-bold uppercase tracking-wider text-accent">
                            <Film size={11} />
                            <span>MOVIES</span>
                          </div>
                          <ul className="space-y-1 text-[10px] text-gray-300 font-sans list-disc list-inside">
                            {celebrationRef.movies.map((m) => (
                              <li key={m} className="leading-snug">{m}</li>
                            ))}
                          </ul>
                          {celebrationRef.series.length > 0 && (
                            <div className="pt-2 border-t border-gray-800/60 space-y-1.5">
                              <div className="flex items-center space-x-1.5 text-[9px] font-bold uppercase tracking-wider text-accent">
                                <Tv size={11} />
                                <span>SERIES &amp; DOCUMENTARIES</span>
                              </div>
                              <ul className="space-y-1 text-[10px] text-gray-300 font-sans list-disc list-inside">
                                {celebrationRef.series.map((s) => (
                                  <li key={s} className="leading-snug">{s}</li>
                                ))}
                              </ul>
                            </div>
                          )}
                        </div>

                        <div className="bg-surface/60 border border-gray-800/70 rounded-md p-3 space-y-2">
                          <div className="flex items-center space-x-1.5 text-[9px] font-bold uppercase tracking-wider text-accent">
                            <BookOpen size={11} />
                            <span>BOOKS</span>
                          </div>
                          <ul className="space-y-1 text-[10px] text-gray-300 font-sans list-disc list-inside">
                            {celebrationRef.books.map((b) => (
                              <li key={b} className="leading-snug">{b}</li>
                            ))}
                          </ul>

                          <div className="pt-2 border-t border-gray-800/60 space-y-1.5">
                            <div className="flex items-center space-x-1.5 text-[9px] font-bold uppercase tracking-wider text-accent">
                              <ExternalLink size={11} />
                              <span>SOURCES &amp; FURTHER READING</span>
                            </div>
                            <div className="flex flex-col space-y-1">
                              {celebrationRef.sources.map((src) => (
                                <button
                                  key={src.url}
                                  type="button"
                                  onClick={() => openUrl(src.url).catch(() => {})}
                                  className="text-left text-[10px] text-cyan-400 hover:text-cyan-300 hover:underline flex items-center space-x-1 transition-colors"
                                >
                                  <span className="truncate">{src.label}</span>
                                  <ExternalLink size={9} className="shrink-0 opacity-75" />
                                </button>
                              ))}
                            </div>
                          </div>
                        </div>
                      </div>
                    )}

                    <div className="pt-2.5 border-t border-gray-800/80 text-[9px] text-gray-400">
                      🖼️ Background Artwork: <span className="text-gray-200 font-bold">{activeCelebration.artwork.artist}</span> — <em>{activeCelebration.artwork.title}</em> ({activeCelebration.artwork.date}) · {activeCelebration.artwork.museum}
                    </div>

                    <div className="pt-1 flex justify-end">
                      <button
                        type="button"
                        onClick={() => setActiveTab("appearance")}
                        className="text-[9px] font-bold text-accent/80 hover:text-accent transition-colors"
                      >
                        MANAGE OR HIDE IN APPEARANCE →
                      </button>
                    </div>
                  </div>
                )}
              </div>
              );
            })()}

            {activeTab === "tutorials" && (
              <TutorialsTab
                onNavigateTab={setActiveTab}
                readiness={{
                  hasApiKey: Boolean(settings.tmdb_api_key.trim() || settings.omdb_api_key.trim()),
                  watchedFolderCount: watchedPaths.length,
                  libraryItemCount: useLibraryStore.getState().items.length,
                  channelCount: useChannelStore.getState().channels.length,
                  offlineMode: settings.offline_mode === "true",
                }}
              />
            )}
          </>
        )}
      </div>
      <div className="mt-3 pt-3 border-t border-gray-800 text-[10px] text-gray-500 shrink-0">SETTINGS STORAGE: SQLITE LOCAL DB</div>
    </div>
  );
};

interface ApiKeyRowProps {
  label: string; desc: string; docsUrl: string; tooltip: string; placeholder: string;
  value: string; onChange: (v: string) => void;
  onSave: () => void; saving: boolean; extra?: React.ReactNode;
}
const ApiKeyRow: React.FC<ApiKeyRowProps> = ({ label, desc, docsUrl, tooltip, placeholder, value, onChange, onSave, saving, extra }) => (
  <div className="space-y-1.5">
    <div className="flex items-center justify-between">
      <div className="flex items-center space-x-1.5">
        <p className="text-[10px] font-bold text-gray-300 uppercase tracking-wider">{label}</p>
        <div className="relative group inline-flex items-center">
          <button
            type="button"
            aria-label={`Help for ${label}`}
            className="text-gray-500 hover:text-accent focus:text-accent focus:outline-none transition-colors"
          >
            <HelpCircle size={12} />
          </button>
          <div className="pointer-events-none opacity-0 group-hover:opacity-100 group-focus-within:opacity-100 transition-opacity duration-150 absolute left-0 top-full mt-1.5 z-50 w-72 p-2.5 rounded-lg bg-gray-900 border border-accent/30 shadow-xl text-[10px] text-gray-300 leading-relaxed font-normal normal-case tracking-normal">
            {tooltip}
          </div>
        </div>
      </div>
      <button
        type="button"
        onClick={() => openUrl(docsUrl).catch(() => window.open(docsUrl, "_blank", "noopener,noreferrer"))}
        className="flex items-center space-x-1 text-[9px] text-accent/60 hover:text-accent transition-colors"
      >
        <ExternalLink size={9} /><span>GET KEY</span>
      </button>
    </div>
    <p className="text-[9px] text-gray-600 leading-relaxed">{desc}</p>
    <div className="flex items-center space-x-2">
      <input type="password" value={value} onChange={e => onChange(e.target.value)} placeholder={placeholder}
        className="flex-1 bg-gray-950 border border-gray-800 rounded px-3 py-2 text-[11px] font-mono text-gray-300 focus:outline-none focus:border-accent/50 transition-colors" />
      {extra}
      <button onClick={onSave} disabled={saving}
        className="shrink-0 flex items-center space-x-1 px-3 py-2 text-[10px] font-bold rounded border bg-accent/10 border-accent/30 text-accent hover:bg-accent hover:text-background transition-all disabled:opacity-50">
        {saving ? <RefreshCw size={10} className="animate-spin" /> : <Save size={10} />}
        <span>SAVE</span>
      </button>
    </div>
  </div>
);
