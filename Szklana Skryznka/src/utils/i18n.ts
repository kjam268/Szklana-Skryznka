import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";

export type AppLanguage = "en" | "fr";

const TRANSLATIONS: Record<AppLanguage, Record<string, string>> = {
  en: {
    // Sidebar
    nav_onair: "Szklana Skryznka",
    nav_library: "The Library",
    nav_grid: "The Grid",
    nav_database: "Database Viewer",
    nav_health: "Statistics",
    nav_suggestions: "Smart Suggestions",
    nav_watchlist: "Watchlist",
    nav_settings: "Settings",
    // Settings tabs & headers
    settings_title: "SETTINGS & CONFIGURATION",
    settings_subtitle: "API keys, broadcast quality, appearance, and library management",
    tab_apis: "API Keys",
    tab_broadcast: "Broadcast",
    tab_appearance: "Appearance",
    tab_shortcuts: "Shortcuts",
    tab_library: "Library & DB",
    tab_tutorials: "Tutorials",
    tab_about: "About",
    ui_language: "INTERFACE LANGUAGE",
    ui_language_desc: "Choose the display language for the application and web player",
    sub_appearance: "SUBTITLE APPEARANCE (ALL PLAYERS)",
    // Players / Overlays
    now_playing: "NOW PLAYING",
    pause: "Pause",
    play: "Play",
    live: "Live",
    audio: "Audio",
    subtitles: "Subtitles",
    subtitles_off: "Off",
    fullscreen: "Fullscreen",
    click_for_sound: "Click anywhere to enable sound",
    click_for_sound_sub: "Tap or press any key to unmute",
  },
  fr: {
    // Sidebar
    nav_onair: "Szklana Skryznka",
    nav_library: "Bibliothèque",
    nav_grid: "La Grille",
    nav_database: "Base de données",
    nav_health: "Statistiques",
    nav_suggestions: "Suggestions",
    nav_watchlist: "À regarder",
    nav_settings: "Paramètres",
    // Settings tabs & headers
    settings_title: "PARAMÈTRES & CONFIGURATION",
    settings_subtitle: "Clés API, qualité de diffusion, apparence et gestion de la bibliothèque",
    tab_apis: "Clés API",
    tab_broadcast: "Diffusion",
    tab_appearance: "Apparence",
    tab_shortcuts: "Raccourcis",
    tab_library: "Bibliothèque & BDD",
    tab_tutorials: "Tutoriels",
    tab_about: "À propos",
    ui_language: "LANGUE DE L'INTERFACE",
    ui_language_desc: "Choisissez la langue d'affichage du logiciel et du lecteur web",
    sub_appearance: "APPARENCE DES SOUS-TITRES (TOUS LECTEURS)",
    // Players / Overlays
    now_playing: "EN COURS DE DIFFUSION",
    pause: "Pause",
    play: "Lecture",
    live: "Direct",
    audio: "Audio",
    subtitles: "Sous-titres",
    subtitles_off: "Désactivés",
    fullscreen: "Plein écran",
    click_for_sound: "Cliquez n'importe où pour activer le son",
    click_for_sound_sub: "Touchez l'écran ou appuyez sur une touche",
  },
};

let cachedAppLang: AppLanguage = "en";

export function normalizeAppLanguage(raw: string | null | undefined): AppLanguage {
  return raw?.trim().toLowerCase() === "fr" ? "fr" : "en";
}

export function t(key: string, lang: AppLanguage = cachedAppLang): string {
  return TRANSLATIONS[lang]?.[key] ?? TRANSLATIONS.en[key] ?? key;
}

export function broadcastAppLanguage(lang: AppLanguage): void {
  cachedAppLang = lang;
  document.documentElement.lang = lang;
  window.dispatchEvent(new CustomEvent("app-language-changed", { detail: lang }));
}

export async function loadAppLanguage(): Promise<AppLanguage> {
  try {
    const val = await invoke<string | null>("get_setting", { key: "app_language" });
    const lang = normalizeAppLanguage(val);
    cachedAppLang = lang;
    document.documentElement.lang = lang;
    return lang;
  } catch {
    return cachedAppLang;
  }
}

export function useAppLanguage(): AppLanguage {
  const [lang, setLang] = useState<AppLanguage>(cachedAppLang);
  useEffect(() => {
    loadAppLanguage().then(setLang);
    const onChange = (e: Event) => {
      const custom = e as CustomEvent<AppLanguage>;
      if (custom.detail) setLang(custom.detail);
    };
    window.addEventListener("app-language-changed", onChange);
    return () => window.removeEventListener("app-language-changed", onChange);
  }, []);
  return lang;
}
