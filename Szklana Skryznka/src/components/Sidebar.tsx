import React, { useState, useEffect } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  Tv, Film, CalendarDays, Database, BarChart3, Lightbulb,
  ChevronLeft, Settings, Bookmark
} from "lucide-react";
import { SEASONAL_THEMES, getSeasonalIconUrl, type SeasonalTheme } from "../themes/seasonalThemes";
import { useAppLanguage, t } from "../utils/i18n";
import { useChannelStore } from "../store";

interface SidebarProps {
  activeTab: string;
  setActiveTab: (tab: string) => void;
}

export const Sidebar: React.FC<SidebarProps> = ({ activeTab, setActiveTab }) => {
  const uiLang = useAppLanguage();
  const isOnAirPlaying = useChannelStore((s) => Boolean(s.playoutState?.active_entry));
  const [isCollapsed, setIsCollapsed] = useState(true);
  const [tmdbStatus, setTmdbStatus] = useState<"checking" | "connected" | "disconnected" | "none">("checking");
  const [omdbStatus, setOmdbStatus] = useState<"checking" | "connected" | "disconnected" | "none">("checking");
  const [activeSeasonalTheme, setActiveSeasonalTheme] = useState<SeasonalTheme | null>(() => {
    const id = document.documentElement.dataset.seasonalTheme;
    return id ? SEASONAL_THEMES.find((t) => t.id === id) || null : null;
  });

  useEffect(() => {
    const onThemeChange = (e: Event) => {
      const custom = e as CustomEvent<SeasonalTheme | null>;
      setActiveSeasonalTheme(custom.detail ?? null);
    };
    window.addEventListener("seasonal-theme-changed", onThemeChange);
    return () => window.removeEventListener("seasonal-theme-changed", onThemeChange);
  }, []);

  useEffect(() => {
    let cancelled = false;
    let unlistenPurge: (() => void) | null = null;
    let unlistenKey: (() => void) | null = null;
    const setupMenuListeners = async () => {
      try {
        const u1 = await listen("menu-purge-database", () => {
          setActiveTab("settings");
        });
        if (cancelled) { u1(); return; }
        unlistenPurge = u1;
        const u2 = await listen("menu-set-api-key", () => {
          setActiveTab("settings");
        });
        if (cancelled) { u2(); return; }
        unlistenKey = u2;
      } catch (e) {
        console.error("Failed to setup menu listeners:", e);
      }
    };
    setupMenuListeners();
    return () => {
      cancelled = true;
      if (unlistenPurge) unlistenPurge();
      if (unlistenKey) unlistenKey();
    };
  }, [setActiveTab]);

  const checkConnection = async () => {
    setTmdbStatus("checking");
    try {
      const key = await invoke<string | null>("get_setting", { key: "tmdb_api_key" });
      if (!key || key.trim() === "") {
        setTmdbStatus("none");
        return;
      }
      await invoke<string>("test_api_key", { provider: "tmdb", apiKey: key.trim() });
      setTmdbStatus("connected");
    } catch {
      setTmdbStatus("disconnected");
    }
  };

  const checkOmdbConnection = async () => {
    setOmdbStatus("checking");
    try {
      const key = await invoke<string | null>("get_setting", { key: "omdb_api_key" });
      if (!key || key.trim() === "") {
        setOmdbStatus("none");
        return;
      }
      await invoke<string>("test_api_key", { provider: "omdb", apiKey: key.trim() });
      setOmdbStatus("connected");
    } catch {
      setOmdbStatus("disconnected");
    }
  };

  // Check API connectivity on mount, offline toggle, and whenever API keys are saved in Settings
  useEffect(() => {
    let cancelled = false;
    const syncConnectivity = async () => {
      const offline = await invoke<string | null>("get_setting", { key: "offline_mode" }).catch(() => null);
      if (cancelled) return;
      if (offline === "true") {
        setTmdbStatus("none");
        setOmdbStatus("none");
        return;
      }
      checkConnection();
      checkOmdbConnection();
    };
    syncConnectivity();
    const onRefresh = () => { syncConnectivity(); };
    window.addEventListener("offline-mode-changed", onRefresh);
    window.addEventListener("api-keys-changed", onRefresh);
    return () => {
      cancelled = true;
      window.removeEventListener("offline-mode-changed", onRefresh);
      window.removeEventListener("api-keys-changed", onRefresh);
    };
  }, []);

  const menuItems = [
    { id: "onair", label: t("nav_onair", uiLang), icon: Tv, highlight: true },
    { id: "library", label: t("nav_library", uiLang), icon: Film },
    { id: "grid", label: t("nav_grid", uiLang), icon: CalendarDays },
    { id: "database", label: t("nav_database", uiLang), icon: Database },
    { id: "health", label: t("nav_health", uiLang), icon: BarChart3 },
    { id: "suggestions", label: t("nav_suggestions", uiLang), icon: Lightbulb },
    { id: "watchlist", label: t("nav_watchlist", uiLang), icon: Bookmark },
    { id: "settings", label: t("nav_settings", uiLang), icon: Settings },
  ];

  const statuses = [tmdbStatus, omdbStatus];
  const isAnyChecking = statuses.some((s) => s === "checking");
  const isAnyConnected = statuses.some((s) => s === "connected");
  const isAnyDisconnected = statuses.some((s) => s === "disconnected");

  const aggregateColorClass = isAnyChecking
    ? "bg-amber-500 animate-pulse"
    : isAnyConnected && !isAnyDisconnected
    ? "bg-emerald-500 cyan-glow"
    : isAnyConnected && isAnyDisconnected
    ? "bg-amber-500 shadow-[0_0_8px_rgba(245,158,11,0.5)]"
    : isAnyDisconnected
    ? "bg-rose-500 shadow-[0_0_8px_rgba(239,68,68,0.5)]"
    : "bg-gray-600";

  const aggregateTitle = `Connections: TMDb ${tmdbStatus.toUpperCase()} | OMDb ${omdbStatus.toUpperCase()}`;

  return (
    <aside
      onMouseEnter={() => setIsCollapsed(false)}
      onMouseLeave={() => setIsCollapsed(true)}
      className={`absolute left-0 top-0 h-screen bg-panel/80 backdrop-blur-md border-r border-gray-800 flex flex-col justify-between transition-all duration-300 z-30 ${
        isCollapsed ? "w-16 shadow-none" : "w-64 shadow-[10px_0_30px_rgba(0,0,0,0.6)]"
      }`}
    >
      <div>
        {/* Header Branding */}
        <div className="flex items-center p-4 border-b border-gray-800 justify-between overflow-hidden">
          <button
            onClick={() => setActiveTab("onair")}
            className="flex items-center focus:outline-none text-left group transition-all cursor-pointer"
            title="Go to On Air"
          >
            <img
              src={getSeasonalIconUrl(activeSeasonalTheme?.id)}
              alt="App Icon"
              className="w-[30px] h-[30px] flex-shrink-0 rounded drop-shadow-[0_0_8px_rgba(6,182,212,0.4)] aspect-square object-contain hover:scale-[1.05] transition-transform"
            />
            <span className={`font-mono text-xs tracking-widest font-bold text-gray-200 group-hover:text-accent transition-all duration-300 origin-left overflow-hidden whitespace-nowrap ${
              isCollapsed ? "w-0 opacity-0 ml-0" : "w-auto opacity-100 ml-2.5"
            }`}>
              SZKLANA SKRYZNKA
            </span>
          </button>

          <div className={`transition-all duration-300 origin-right overflow-hidden ${
            isCollapsed ? "w-0 opacity-0 pointer-events-none" : "w-auto opacity-100 ml-2"
          }`}>
            <button
              onClick={() => setIsCollapsed(true)}
              className="text-gray-400 hover:text-accent focus:outline-none p-1 rounded hover:bg-gray-800 transition-colors"
              title="Collapse"
            >
              <ChevronLeft size={16} />
            </button>
          </div>
        </div>

        {/* Navigation Items */}
        <nav className="mt-4 px-2 space-y-1">
          {menuItems.map((item) => {
            const Icon = item.icon;
            const isActive = activeTab === item.id;

            return (
              <button
                key={item.id}
                onClick={() => setActiveTab(item.id)}
                className={`w-full flex items-center rounded-lg p-3 text-sm font-mono transition-all duration-200 ${
                  isActive
                    ? item.highlight
                      ? "bg-onair/10 text-onair border-l-4 border-onair font-bold orange-glow"
                      : "bg-accent/10 text-accent border-l-4 border-accent font-bold cyan-glow"
                    : "text-gray-400 hover:text-gray-100 hover:bg-gray-800 border-l-4 border-transparent"
                }`}
              >
                <div className="flex items-center space-x-3 w-full overflow-hidden">
                  <Icon size={18} className={`flex-shrink-0 ${isActive ? (item.highlight ? "text-onair" : "text-accent") : "text-gray-400"}`} />
                  <div className={`flex justify-between items-center w-full transition-all duration-300 origin-left ${
                    isCollapsed ? "opacity-0 scale-x-0 w-0 pointer-events-none" : "opacity-100 scale-x-100 w-auto"
                  }`}>
                    <span className="whitespace-nowrap">{item.label}</span>
                    {item.highlight && isOnAirPlaying && (
                      <span className="text-[9px] bg-onair/20 text-onair px-1.5 py-0.5 rounded font-sans tracking-wide animate-pulse flex-shrink-0">
                        ON AIR
                      </span>
                    )}
                  </div>
                </div>
              </button>
            );
          })}
        </nav>
      </div>

      {/* Footer / System status */}
      <div className="p-4 border-t border-gray-800 text-[10px] font-mono text-gray-500 space-y-3">
        {activeSeasonalTheme && (
          <button
            type="button"
            onClick={() => setActiveTab("settings")}
            title={`${activeSeasonalTheme.name} (${activeSeasonalTheme.region}) — ${activeSeasonalTheme.shortBlurb}`}
            className={`w-full flex items-center rounded-md border border-accent/30 bg-accent/10 hover:bg-accent/20 text-accent transition-all ${
              isCollapsed ? "justify-center p-1.5" : "px-2.5 py-1.5 space-x-2 text-left"
            }`}
          >
            <span className="text-sm leading-none flex-shrink-0">{activeSeasonalTheme.emoji}</span>
            {!isCollapsed && (
              <div className="min-w-0 flex-1">
                <div className="text-[9px] font-bold truncate leading-tight">{activeSeasonalTheme.name}</div>
                <div className="text-[8px] text-gray-400 truncate leading-tight">{activeSeasonalTheme.region}</div>
              </div>
            )}
          </button>
        )}
        <div className={`transition-all duration-300 overflow-hidden ${isCollapsed ? "opacity-0 max-h-0 pointer-events-none" : "opacity-100 max-h-20"}`}>
          <div className="space-y-1">
            <div className="flex justify-between">
              <span>SYS STATUS:</span>
              <span className="text-accent font-bold">ONLINE</span>
            </div>
            <div className="flex justify-between">
              <span>DB SYNC:</span>
              <span className="text-emerald-500 font-bold">STABLE</span>
            </div>
          </div>
        </div>

        <div className={`flex items-center justify-between transition-all duration-300 ${isCollapsed ? "justify-center flex-col space-y-2.5" : "flex-row"}`}>
          {isCollapsed ? (
            <span
              className={`w-2.5 h-2.5 rounded-full flex-shrink-0 transition-all duration-300 cursor-pointer ${aggregateColorClass}`}
              title={aggregateTitle}
              onClick={() => setActiveTab("settings")}
            />
          ) : (
            <div className="flex items-center space-x-3">
              <button
                type="button"
                onClick={checkConnection}
                className="flex items-center space-x-1.5 hover:opacity-80 transition-opacity cursor-pointer"
                title={`TMDb API Status: ${tmdbStatus.toUpperCase()} (click to re-check)`}
              >
                <span className={`w-2 h-2 rounded-full flex-shrink-0 ${
                  tmdbStatus === "connected" ? "bg-emerald-500 cyan-glow" :
                  tmdbStatus === "disconnected" ? "bg-rose-500 shadow-[0_0_8px_rgba(239,68,68,0.5)]" :
                  tmdbStatus === "checking" ? "bg-amber-500 animate-pulse" : "bg-gray-700"
                }`} />
                <span className="font-bold whitespace-nowrap">TMDB</span>
              </button>

              <button
                type="button"
                onClick={checkOmdbConnection}
                className="flex items-center space-x-1.5 hover:opacity-80 transition-opacity cursor-pointer"
                title={`OMDb API Status: ${omdbStatus.toUpperCase()} (click to re-check)`}
              >
                <span className={`w-2 h-2 rounded-full flex-shrink-0 ${
                  omdbStatus === "connected" ? "bg-emerald-500 cyan-glow" :
                  omdbStatus === "disconnected" ? "bg-rose-500 shadow-[0_0_8px_rgba(239,68,68,0.5)]" :
                  omdbStatus === "checking" ? "bg-amber-500 animate-pulse" : "bg-gray-700"
                }`} />
                <span className="font-bold whitespace-nowrap">OMDB</span>
              </button>
            </div>
          )}

          <button
            onClick={() => setActiveTab("settings")}
            title="Open Settings"
            className="text-gray-400 hover:text-accent p-1.5 rounded hover:bg-gray-800 transition-all focus:outline-none flex items-center space-x-1"
          >
            <Settings size={16} className="hover:rotate-45 transition-transform duration-300 flex-shrink-0" />
            <span className={`text-[9px] font-bold transition-all duration-300 origin-left overflow-hidden whitespace-nowrap ${
              isCollapsed ? "opacity-0 w-0 scale-x-0" : "opacity-100 w-auto scale-x-100"
            }`}>
              SETTINGS
            </span>
          </button>
        </div>
      </div>
    </aside>
  );
};
