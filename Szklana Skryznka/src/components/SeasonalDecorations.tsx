import React, { useEffect, useState } from "react";
import { SEASONAL_THEMES, type SeasonalTheme } from "../themes/seasonalThemes";
import { SeasonalAmbientObjects } from "./SeasonalAmbientObjects";

/**
 * Full-bleed themed background image + atmospheric vignette + animated themed
 * particles for all 20 global celebrations — strictly behind all UI buttons,
 * panels, and controls (z-0, pointer-events-none).
 */
export const SeasonalDecorations: React.FC = () => {
  const [activeTheme, setActiveTheme] = useState<SeasonalTheme | null>(() => {
    const id = document.documentElement.dataset.seasonalTheme;
    return id ? SEASONAL_THEMES.find((t) => t.id === id) || null : null;
  });

  useEffect(() => {
    const onChange = (e: Event) => {
      const custom = e as CustomEvent<SeasonalTheme | null>;
      setActiveTheme(custom.detail ?? null);
    };
    window.addEventListener("seasonal-theme-changed", onChange);
    return () => window.removeEventListener("seasonal-theme-changed", onChange);
  }, []);

  if (!activeTheme) return null;

  return (
    <div
      aria-hidden="true"
      className="pointer-events-none select-none absolute inset-0 overflow-hidden z-0"
    >
      {/* Shared Soft Bloom SVG Filter for Particles */}
      <svg className="absolute w-0 h-0">
        <defs>
          <filter id="paint-bloom" x="-40%" y="-40%" width="180%" height="180%">
            <feGaussianBlur stdDeviation="3.5" result="blur" />
            <feMerge>
              <feMergeNode in="blur" />
              <feMergeNode in="SourceGraphic" />
            </feMerge>
          </filter>
        </defs>
      </svg>

      {/* Layer 1: Full-Bleed Background Image with Gentle Ken Burns Motion */}
      <img
        key={activeTheme.id}
        src={`/themes/${activeTheme.id}.webp`}
        alt=""
        decoding="async"
        className="anim-ken-burns absolute inset-0 w-full h-full object-cover opacity-55 transition-opacity duration-700"
      />

      {/* Layer 2: Soft Atmospheric Color Wash & Legibility Vignette */}
      <div
        className="absolute inset-0 transition-opacity duration-700"
        style={{
          background: `${getAtmosphericWash(activeTheme.id)}, radial-gradient(ellipse at center, rgb(var(--color-background) / 0.12) 0%, rgb(var(--color-background) / 0.72) 100%)`,
        }}
      />

      {/* Layer 3: Nice Themed Animated Particles */}
      <SeasonalAmbientObjects themeId={activeTheme.id} />
    </div>
  );
};

function getAtmosphericWash(id: string): string {
  switch (id) {
    case "christmas":
      return "radial-gradient(ellipse at 85% 88%, rgba(234,179,8,0.16), transparent 50%), radial-gradient(ellipse at 18% 12%, rgba(34,197,94,0.16), transparent 52%)";
    case "chinese_new_year":
      return "radial-gradient(ellipse at 80% 10%, rgba(239,68,68,0.22), transparent 52%), radial-gradient(ellipse at 20% 85%, rgba(245,158,11,0.16), transparent 52%)";
    case "hanami":
      return "radial-gradient(ellipse at 85% 15%, rgba(244,114,182,0.22), transparent 55%), radial-gradient(ellipse at 12% 85%, rgba(251,207,232,0.15), transparent 50%)";
    case "diwali":
      return "radial-gradient(ellipse at 82% 82%, rgba(245,158,11,0.22), transparent 50%), radial-gradient(ellipse at 20% 15%, rgba(236,72,153,0.16), transparent 50%)";
    case "dia_de_los_muertos":
      return "radial-gradient(ellipse at 82% 84%, rgba(249,115,22,0.22), transparent 50%), radial-gradient(ellipse at 18% 20%, rgba(217,70,239,0.18), transparent 50%)";
    case "bastille_day":
      return "radial-gradient(ellipse at 80% 18%, rgba(59,130,246,0.20), transparent 50%), radial-gradient(ellipse at 20% 85%, rgba(239,68,68,0.16), transparent 50%)";
    case "matariki":
      return "radial-gradient(ellipse at 75% 20%, rgba(56,189,248,0.22), transparent 52%), radial-gradient(ellipse at 25% 85%, rgba(167,139,250,0.18), transparent 52%)";
    case "hanukkah":
      return "radial-gradient(ellipse at 84% 84%, rgba(250,204,21,0.18), transparent 48%), radial-gradient(ellipse at 20% 15%, rgba(96,165,250,0.20), transparent 52%)";
    case "eid_al_fitr":
      return "radial-gradient(ellipse at 82% 16%, rgba(234,179,8,0.18), transparent 50%), radial-gradient(ellipse at 20% 85%, rgba(52,211,153,0.16), transparent 50%)";
    case "nowruz":
      return "radial-gradient(ellipse at 82% 84%, rgba(16,185,129,0.20), transparent 52%), radial-gradient(ellipse at 18% 18%, rgba(45,212,191,0.16), transparent 50%)";
    case "holi":
      return "radial-gradient(ellipse at 82% 18%, rgba(236,72,153,0.22), transparent 50%), radial-gradient(ellipse at 18% 82%, rgba(250,204,21,0.18), transparent 50%)";
    case "songkran":
      return "radial-gradient(ellipse at 80% 18%, rgba(34,211,238,0.22), transparent 50%), radial-gradient(ellipse at 20% 85%, rgba(251,191,36,0.14), transparent 50%)";
    case "vesak_poya":
      return "radial-gradient(ellipse at 82% 18%, rgba(199,210,254,0.20), transparent 50%), radial-gradient(ellipse at 82% 84%, rgba(251,191,36,0.18), transparent 48%)";
    case "noc_kupaly":
      return "radial-gradient(ellipse at 84% 84%, rgba(245,158,11,0.22), transparent 48%), radial-gradient(ellipse at 20% 20%, rgba(74,222,128,0.15), transparent 52%)";
    case "inti_raymi":
      return "radial-gradient(ellipse at 82% 18%, rgba(250,204,21,0.22), transparent 50%), radial-gradient(ellipse at 18% 85%, rgba(234,88,12,0.18), transparent 50%)";
    case "obon":
      return "radial-gradient(ellipse at 80% 16%, rgba(251,146,60,0.20), transparent 48%), radial-gradient(ellipse at 82% 86%, rgba(248,113,113,0.18), transparent 48%)";
    case "enkutatash":
      return "radial-gradient(ellipse at 82% 82%, rgba(250,204,21,0.22), transparent 50%), radial-gradient(ellipse at 18% 20%, rgba(34,197,94,0.16), transparent 50%)";
    case "mid_autumn":
      return "radial-gradient(ellipse at 82% 18%, rgba(253,224,71,0.22), transparent 52%), radial-gradient(ellipse at 18% 84%, rgba(251,146,60,0.15), transparent 50%)";
    case "kukur_tihar":
      return "radial-gradient(ellipse at 82% 82%, rgba(251,146,60,0.22), transparent 50%), radial-gradient(ellipse at 18% 14%, rgba(244,63,94,0.16), transparent 50%)";
    case "thanksgiving":
      return "radial-gradient(ellipse at 82% 84%, rgba(217,119,6,0.20), transparent 50%), radial-gradient(ellipse at 18% 16%, rgba(234,88,12,0.16), transparent 50%)";
    default:
      return "none";
  }
}
