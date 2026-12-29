import React from "react";

interface SeasonalAmbientObjectsProps {
  themeId: string;
}

const LANTERN_LANES = [
  { left: "8%", delay: "0s", dur: "19s", scale: 0.9 },
  { left: "24%", delay: "-6.5s", dur: "22s", scale: 1.15 },
  { left: "44%", delay: "-12.2s", dur: "18s", scale: 0.8 },
  { left: "66%", delay: "-3.8s", dur: "21s", scale: 1.05 },
  { left: "84%", delay: "-9.4s", dur: "20s", scale: 0.95 },
];

const FIREFLY_SPOTS = [
  { left: "12%", top: "68%", delay: "0s", dur: "6.2s" },
  { left: "26%", top: "54%", delay: "-2.1s", dur: "7.4s" },
  { left: "42%", top: "76%", delay: "-4.3s", dur: "6.8s" },
  { left: "58%", top: "62%", delay: "-1.5s", dur: "7.9s" },
  { left: "74%", top: "72%", delay: "-3.6s", dur: "6.5s" },
  { left: "88%", top: "58%", delay: "-5.2s", dur: "7.2s" },
  { left: "34%", top: "40%", delay: "-2.8s", dur: "8.1s" },
  { left: "78%", top: "38%", delay: "-4.7s", dur: "7.5s" },
  { left: "18%", top: "24%", delay: "-1.1s", dur: "6.9s" },
  { left: "64%", top: "22%", delay: "-3.9s", dur: "7.3s" },
];

const PETAL_LANES = [
  { left: "5%", delay: "-1.2s", dur: "13.5s", scale: 1.0 },
  { left: "15%", delay: "-6.4s", dur: "16s", scale: 1.25 },
  { left: "26%", delay: "-3.8s", dur: "12.5s", scale: 0.85 },
  { left: "38%", delay: "-9.1s", dur: "15s", scale: 1.1 },
  { left: "50%", delay: "-2.5s", dur: "14s", scale: 0.95 },
  { left: "62%", delay: "-7.6s", dur: "15.5s", scale: 1.2 },
  { left: "74%", delay: "-4.9s", dur: "13s", scale: 0.9 },
  { left: "85%", delay: "-10.3s", dur: "14.5s", scale: 1.05 },
  { left: "94%", delay: "-1.9s", dur: "12.8s", scale: 0.85 },
];

/**
 * Crisp, custom-illustrated animated themed particles floating over the
 * full-bleed background images (snowflakes, sakura blossoms, rising Kongming
 * lanterns, Monarch butterflies, fireflies, maple leaves, water droplets,
 * sparkler stars, and colorful blossom petals).
 */
export const SeasonalAmbientObjects: React.FC<SeasonalAmbientObjectsProps> = ({ themeId }) => {
  switch (themeId) {
    case "christmas":
    case "hanukkah": {
      const tint = themeId === "christmas" ? "#e0f2fe" : "#bae6fd";
      const accent = themeId === "christmas" ? "#fde047" : "#facc15";
      return (
        <>
          {PETAL_LANES.map((p, i) => (
            <svg
              key={i}
              className="anim-fall absolute top-0"
              style={{ left: p.left, width: 26 * p.scale, height: 26 * p.scale, animationDelay: p.delay, animationDuration: p.dur }}
              viewBox="0 0 32 32"
            >
              <g stroke={tint} strokeWidth="1.2" strokeLinecap="round" opacity="0.85">
                {[0, 60, 120].map((deg) => (
                  <g key={deg} transform={`rotate(${deg} 16 16)`}>
                    <line x1="16" y1="2" x2="16" y2="30" />
                    <polyline points="13,6 16,9 19,6" fill="none" />
                    <polyline points="13,26 16,23 19,26" fill="none" />
                    <polyline points="14,11 16,13 18,11" fill="none" />
                    <polyline points="14,21 16,19 18,21" fill="none" />
                  </g>
                ))}
                <circle cx="16" cy="16" r="2.2" fill={accent} stroke="none" opacity="0.7" />
              </g>
            </svg>
          ))}
        </>
      );
    }

    case "chinese_new_year":
    case "mid_autumn":
      return (
        <>
          {LANTERN_LANES.map((l, i) => (
            <svg
              key={i}
              className="anim-rise absolute bottom-0"
              style={{ left: l.left, width: 34 * l.scale, height: 46 * l.scale, animationDelay: l.delay, animationDuration: l.dur }}
              viewBox="0 0 36 48"
            >
              <defs>
                <radialGradient id={`kl-${i}`} cx="50%" cy="68%" r="55%">
                  <stop offset="0%" stopColor="#fef9c3" />
                  <stop offset="45%" stopColor="#fb923c" />
                  <stop offset="100%" stopColor={themeId === "chinese_new_year" ? "#b91c1c" : "#d97706"} />
                </radialGradient>
              </defs>
              <path d="M8,34 C4,22 6,8 18,4 C30,8 32,22 28,34 Z" fill={`url(#kl-${i})`} stroke="#fde047" strokeOpacity="0.65" strokeWidth="1" />
              <ellipse cx="18" cy="34" rx="10" ry="3" fill="#7c2d12" stroke="#facc15" strokeWidth="0.9" />
              <ellipse className="anim-flicker" cx="18" cy="32" rx="3.2" ry="5" fill="#fef08a" />
            </svg>
          ))}
        </>
      );

    case "dia_de_los_muertos":
      return (
        <>
          {LANTERN_LANES.map((l, i) => (
            <svg
              key={i}
              className="anim-rise absolute bottom-0"
              style={{ left: l.left, width: 32 * l.scale, height: 28 * l.scale, animationDelay: l.delay, animationDuration: l.dur }}
              viewBox="0 0 40 34"
            >
              <g className="anim-flicker" style={{ animationDelay: `${i * 0.35}s` }}>
                <path d="M20,17 C12,5 2,6 4,16 C6,22 14,22 20,17 Z" fill="#f97316" stroke="#18181b" strokeWidth="1.4" />
                <path d="M20,17 C28,5 38,6 36,16 C34,22 26,22 20,17 Z" fill="#f97316" stroke="#18181b" strokeWidth="1.4" />
                <path d="M20,18 C13,22 9,29 14,30 C18,30 20,24 20,18 Z" fill="#fb923c" stroke="#18181b" strokeWidth="1.2" />
                <path d="M20,18 C27,22 31,29 26,30 C22,30 20,24 20,18 Z" fill="#fb923c" stroke="#18181b" strokeWidth="1.2" />
                <circle cx="9" cy="12" r="1.3" fill="#fef3c7" />
                <circle cx="31" cy="12" r="1.3" fill="#fef3c7" />
                <line x1="20" y1="10" x2="20" y2="26" stroke="#18181b" strokeWidth="2" strokeLinecap="round" />
              </g>
            </svg>
          ))}
          {PETAL_LANES.slice(0, 6).map((p, i) => (
            <svg
              key={`p-${i}`}
              className="anim-fall absolute top-0"
              style={{ left: p.left, width: 16 * p.scale, height: 16 * p.scale, animationDelay: p.delay, animationDuration: p.dur }}
              viewBox="0 0 20 20"
            >
              <path d="M10,2 C15,5 16,13 10,18 C4,13 5,5 10,2 Z" fill={i % 2 === 0 ? "#f97316" : "#facc15"} opacity="0.82" />
            </svg>
          ))}
        </>
      );

    case "hanami":
      return (
        <>
          {PETAL_LANES.map((p, i) => (
            <svg
              key={i}
              className="anim-fall absolute top-0"
              style={{ left: p.left, width: 24 * p.scale, height: 24 * p.scale, animationDelay: p.delay, animationDuration: p.dur }}
              viewBox="0 0 28 28"
            >
              <g transform="translate(14,14)">
                {[0, 72, 144, 216, 288].map((deg) => (
                  <path key={deg} d="M0,0 C-4,-4 -5,-10 -1,-12 L0,-10 L1,-12 C5,-10 4,-4 0,0 Z" fill={deg % 144 === 0 ? "#fbcfe8" : "#f9a8d4"} stroke="#db2777" strokeOpacity="0.35" strokeWidth="0.6" transform={`rotate(${deg})`} />
                ))}
                <circle cx="0" cy="0" r="2.2" fill="#fde047" />
              </g>
            </svg>
          ))}
        </>
      );

    case "noc_kupaly":
    case "obon": {
      const core = themeId === "noc_kupaly" ? "#fde047" : "#fb923c";
      const halo = themeId === "noc_kupaly" ? "rgba(74,222,128,0.65)" : "rgba(251,146,60,0.75)";
      return (
        <>
          {FIREFLY_SPOTS.map((f, i) => (
            <span
              key={i}
              className="anim-twinkle absolute rounded-full"
              style={{
                left: f.left,
                top: f.top,
                width: i % 2 === 0 ? 8 : 6,
                height: i % 2 === 0 ? 8 : 6,
                backgroundColor: core,
                boxShadow: `0 0 16px 4px ${halo}`,
                animationDelay: f.delay,
                animationDuration: f.dur,
              }}
            />
          ))}
        </>
      );
    }

    case "thanksgiving":
      return (
        <>
          {PETAL_LANES.map((p, i) => {
            const fill = i % 3 === 0 ? "#ea580c" : i % 3 === 1 ? "#d97706" : "#b91c1c";
            return (
              <svg
                key={i}
                className="anim-fall absolute top-0"
                style={{ left: p.left, width: 26 * p.scale, height: 26 * p.scale, animationDelay: p.delay, animationDuration: p.dur }}
                viewBox="0 0 28 28"
              >
                <path d="M14,2 L16.5,8 L23,6.5 L19,12.5 L24,16.5 L17.5,17 L16,22 L14,19 L12,22 L10.5,17 L4,16.5 L9,12.5 L5,6.5 L11.5,8 Z" fill={fill} stroke="#7c2d12" strokeWidth="0.9" />
                <path d="M14,6 V25 M14,13 L9,10 M14,13 L19,10" stroke="#fef08a" strokeOpacity="0.45" strokeWidth="0.9" />
              </svg>
            );
          })}
        </>
      );

    case "songkran":
      return (
        <>
          {PETAL_LANES.map((p, i) => (
            <svg
              key={i}
              className="anim-fall absolute top-0"
              style={{ left: p.left, width: 20 * p.scale, height: 24 * p.scale, animationDelay: p.delay, animationDuration: p.dur }}
              viewBox="0 0 20 24"
            >
              <path d="M10,2 C10,2 17,11 17,15.5 A7,7 0 1,1 3,15.5 C3,11 10,2 10,2 Z" fill="#38bdf8" fillOpacity="0.72" stroke="#bae6fd" strokeWidth="1" />
              <ellipse cx="7.5" cy="14" rx="1.6" ry="3.2" fill="#ffffff" opacity="0.72" />
            </svg>
          ))}
        </>
      );

    case "diwali":
    case "eid_al_fitr":
    case "vesak_poya":
    case "matariki":
    case "inti_raymi":
    case "bastille_day": {
      const palette =
        themeId === "bastille_day"
          ? ["#3b82f6", "#f8fafc", "#ef4444", "#fde047"]
          : themeId === "matariki"
          ? ["#bae6fd", "#38bdf8", "#c4b5fd", "#fef08a"]
          : ["#fde047", "#fb923c", "#fef9c3"];
      return (
        <>
          {FIREFLY_SPOTS.map((f, i) => (
            <svg
              key={i}
              className="anim-twinkle absolute"
              style={{ left: f.left, top: f.top, width: 22, height: 22, animationDelay: f.delay, animationDuration: f.dur }}
              viewBox="0 0 24 24"
            >
              <path d="M12,1 L14,9 L22,12 L14,15 L12,23 L10,15 L2,12 L10,9 Z" fill={palette[i % palette.length]} opacity="0.82" />
            </svg>
          ))}
        </>
      );
    }

    case "psychedelic_60s": {
      const palette = ["#ec4899", "#22d3ee", "#facc15", "#f97316", "#a855f7"];
      return (
        <>
          {FIREFLY_SPOTS.map((f, i) => {
            const stroke = palette[i % palette.length];
            const accent = palette[(i + 2) % palette.length];
            return (
              <svg
                key={i}
                className="anim-twinkle absolute"
                style={{ left: f.left, top: f.top, width: 28, height: 28, animationDelay: f.delay, animationDuration: f.dur }}
                viewBox="0 0 32 32"
              >
                {i % 2 === 0 ? (
                  <g fill="none" stroke={stroke} strokeWidth="1.6" strokeLinecap="round" opacity="0.82">
                    <path d="M16,16 C16,13 19,12 20,15 C22,19 17,23 13,21 C8,18 9,10 15,8 C22,6 27,13 24,20" />
                    <circle cx="16" cy="16" r="2" fill={accent} stroke="none" />
                  </g>
                ) : (
                  <g opacity="0.84">
                    <circle cx="16" cy="16" r="10" fill="none" stroke={stroke} strokeWidth="1.4" strokeDasharray="3 3" />
                    <circle cx="16" cy="16" r="5" fill="none" stroke={accent} strokeWidth="1.5" />
                    <circle cx="16" cy="16" r="2" fill={stroke} />
                  </g>
                )}
              </svg>
            );
          })}
        </>
      );
    }

    default:
      // Holi, Nowruz, Enkutatash, Kukur Tihar — drifting colorful blossom petals
      return (
        <>
          {PETAL_LANES.map((p, i) => {
            const palette =
              themeId === "holi"
                ? ["#ec4899", "#facc15", "#22d3ee", "#a855f7", "#4ade80"]
                : themeId === "nowruz"
                ? ["#fbcfe8", "#5eead4", "#fde047"]
                : themeId === "enkutatash"
                ? ["#fde047", "#facc15", "#4ade80"]
                : ["#fb923c", "#facc15", "#f43f5e"];
            const fill = palette[i % palette.length];
            return (
              <svg
                key={i}
                className="anim-fall absolute top-0"
                style={{ left: p.left, width: 18 * p.scale, height: 18 * p.scale, animationDelay: p.delay, animationDuration: p.dur }}
                viewBox="0 0 20 20"
              >
                <path d="M10,2 C15,5 16,13 10,18 C4,13 5,5 10,2 Z" fill={fill} opacity="0.85" />
              </svg>
            );
          })}
        </>
      );
  }
};
