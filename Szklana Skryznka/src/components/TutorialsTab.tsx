import React, { useMemo, useState } from "react";
import {
  GraduationCap,
  CalendarDays,
  Database,
  FileEdit,
  Cpu,
  WifiOff,
  ShieldCheck,
  Tv,
  ChevronDown,
  ChevronRight,
  Search,
  Compass,
  FolderSearch,
  Sparkles,
  Radio,
  ArrowRight,
  Film,
  BarChart3,
  Lightbulb,
  Bookmark,
  Layers,
  Keyboard,
  CheckCircle2,
  Circle,
  HelpCircle,
  Rocket,
  FileText,
  Gauge,
  Subtitles,
} from "lucide-react";
import { useAppLanguage } from "../utils/i18n";
import {
  KEY_BINDING_SPECS,
  useKeyBindings,
  formatKeyLabel,
} from "../utils/keybindings";
import {
  FLOW_STAGES,
  WORKSPACE_MAP,
  UNDER_THE_HOOD,
  TUTORIALS_CATALOG,
  FAQ_ITEMS,
  UI_COPY,
  L,
  type SettingsTabId,
  type TutorialCategory,
} from "../data/tutorialsData";

export interface StationReadiness {
  hasApiKey: boolean;
  watchedFolderCount: number;
  libraryItemCount: number;
  channelCount: number;
  offlineMode: boolean;
}

interface TutorialsTabProps {
  onNavigateTab?: (tab: SettingsTabId) => void;
  readiness?: StationReadiness;
}

const getTutorialIcon = (id: string): React.ReactNode => {
  switch (id) {
    case "quick-start":
      return <Rocket size={15} className="text-accent" />;
    case "naming-conventions":
      return <FileText size={15} className="text-accent" />;
    case "schedule-templates":
      return <CalendarDays size={15} className="text-amber-400" />;
    case "grid-scheduling":
      return <Layers size={15} className="text-amber-400" />;
    case "tv-broadcast":
      return <Tv size={15} className="text-rose-400" />;
    case "subtitles-audio":
      return <Subtitles size={15} className="text-rose-400" />;
    case "library-filters":
      return <Film size={15} className="text-emerald-400" />;
    case "custom-rest-db":
      return <Database size={15} className="text-emerald-400" />;
    case "vqs-explained":
      return <Gauge size={15} className="text-emerald-400" />;
    case "auto-rename":
      return <FileEdit size={15} className="text-sky-400" />;
    case "av1-converter":
      return <Cpu size={15} className="text-sky-400" />;
    case "integrity-audit":
      return <ShieldCheck size={15} className="text-sky-400" />;
    case "offline-mode":
      return <WifiOff size={15} className="text-sky-400" />;
    default:
      return <GraduationCap size={15} className="text-accent" />;
  }
};

const getStageIcon = (step: string): React.ReactNode => {
  switch (step) {
    case "01":
      return <FolderSearch size={15} className="text-accent" />;
    case "02":
      return <Sparkles size={15} className="text-emerald-400" />;
    case "03":
      return <CalendarDays size={15} className="text-amber-400" />;
    case "04":
      return <Radio size={15} className="text-rose-400" />;
    default:
      return <WifiOff size={15} className="text-sky-400" />;
  }
};

const getWorkspaceIcon = (id: string): React.ReactNode => {
  switch (id) {
    case "onair":
      return <Tv size={13} className="text-accent" />;
    case "library":
      return <Film size={13} className="text-accent" />;
    case "grid":
      return <CalendarDays size={13} className="text-accent" />;
    case "database":
      return <Database size={13} className="text-accent" />;
    case "health":
      return <BarChart3 size={13} className="text-accent" />;
    case "suggestions":
      return <Lightbulb size={13} className="text-accent" />;
    default:
      return <Bookmark size={13} className="text-accent" />;
  }
};

const CATEGORIES: TutorialCategory[] = [
  "all",
  "getting-started",
  "library",
  "broadcast",
  "maintenance",
];

export const TutorialsTab: React.FC<TutorialsTabProps> = ({
  onNavigateTab,
  readiness,
}) => {
  const lang = useAppLanguage();
  const keyBindings = useKeyBindings();

  const [mode, setMode] = useState<"overview" | "guides" | "shortcuts">("overview");
  const [category, setCategory] = useState<TutorialCategory>("all");
  const [openIds, setOpenIds] = useState<Record<string, boolean>>({
    "schedule-templates": true,
  });
  const [query, setQuery] = useState("");

  const toggle = (id: string) =>
    setOpenIds((prev) => ({ ...prev, [id]: !prev[id] }));

  const jumpToTutorial = (id: string) => {
    setQuery("");
    setCategory("all");
    setOpenIds((prev) => ({ ...prev, [id]: true }));
    setMode("guides");
  };

  const categoryCounts = useMemo(() => {
    const counts: Record<TutorialCategory, number> = {
      all: TUTORIALS_CATALOG.length,
      "getting-started": 0,
      library: 0,
      broadcast: 0,
      maintenance: 0,
    };
    for (const t of TUTORIALS_CATALOG) {
      counts[t.category] += 1;
    }
    return counts;
  }, []);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    return TUTORIALS_CATALOG.filter((item) => {
      if (category !== "all" && item.category !== category) return false;
      if (!q) return true;
      return (
        L(item.title, lang).toLowerCase().includes(q) ||
        L(item.summary, lang).toLowerCase().includes(q) ||
        L(item.badge, lang).toLowerCase().includes(q) ||
        item.keywords.includes(q)
      );
    });
  }, [category, query, lang]);

  const allExpanded =
    filtered.length > 0 && filtered.every((item) => openIds[item.id]);

  const readinessItems = useMemo(() => {
    if (!readiness) return [];
    return [
      {
        label: L(UI_COPY.checkApi, lang),
        done: readiness.hasApiKey,
        meta: readiness.hasApiKey ? L(UI_COPY.readyLabel, lang) : L(UI_COPY.configureBtn, lang),
        tab: "apis" as SettingsTabId,
      },
      {
        label: L(UI_COPY.checkFolder, lang),
        done: readiness.watchedFolderCount > 0,
        meta:
          readiness.watchedFolderCount > 0
            ? `${readiness.watchedFolderCount}`
            : L(UI_COPY.configureBtn, lang),
        tab: "library" as SettingsTabId,
      },
      {
        label: L(UI_COPY.checkLibrary, lang),
        done: readiness.libraryItemCount > 0,
        meta: `${readiness.libraryItemCount}`,
        tab: "library" as SettingsTabId,
      },
      {
        label: L(UI_COPY.checkChannel, lang),
        done: readiness.channelCount > 0,
        meta: `${readiness.channelCount}`,
        tab: "broadcast" as SettingsTabId,
      },
      {
        label: L(UI_COPY.checkOffline, lang),
        done: readiness.offlineMode,
        meta: readiness.offlineMode
          ? L(UI_COPY.activeLabel, lang)
          : L(UI_COPY.optionalLabel, lang),
        tab: "library" as SettingsTabId,
        optional: true,
      },
    ];
  }, [readiness, lang]);

  const shortcutGroups = useMemo(() => {
    const groups: Record<string, typeof KEY_BINDING_SPECS> = {};
    for (const spec of KEY_BINDING_SPECS) {
      if (!groups[spec.category]) groups[spec.category] = [];
      groups[spec.category].push(spec);
    }
    return groups;
  }, []);

  return (
    <div className="space-y-5 max-w-4xl pb-8">
      {/* Header & 3-Mode Switcher */}
      <div className="flex items-center justify-between gap-3 flex-wrap">
        <div className="flex items-center space-x-2.5">
          <div className="w-7 h-7 rounded-lg bg-accent/10 border border-accent/30 flex items-center justify-center text-accent">
            <GraduationCap size={15} />
          </div>
          <div>
            <h2 className="text-xs font-bold tracking-wider uppercase text-gray-100">
              {L(UI_COPY.headerTitle, lang)}
            </h2>
            <p className="text-[10px] text-gray-500">
              {L(UI_COPY.headerSub, lang)}
            </p>
          </div>
        </div>

        <div className="flex bg-gray-900 border border-gray-800 rounded p-0.5 gap-0.5">
          <button
            type="button"
            onClick={() => setMode("overview")}
            className={`flex items-center space-x-1.5 px-2.5 py-1.5 rounded text-[10px] font-bold transition-all cursor-pointer ${
              mode === "overview"
                ? "bg-accent text-background shadow"
                : "text-gray-400 hover:text-gray-200"
            }`}
          >
            <Compass size={11} />
            <span>{L(UI_COPY.modeOverview, lang)}</span>
          </button>
          <button
            type="button"
            onClick={() => setMode("guides")}
            className={`flex items-center space-x-1.5 px-2.5 py-1.5 rounded text-[10px] font-bold transition-all cursor-pointer ${
              mode === "guides"
                ? "bg-accent text-background shadow"
                : "text-gray-400 hover:text-gray-200"
            }`}
          >
            <GraduationCap size={11} />
            <span>
              {L(UI_COPY.modeGuides, lang)} ({TUTORIALS_CATALOG.length})
            </span>
          </button>
          <button
            type="button"
            onClick={() => setMode("shortcuts")}
            className={`flex items-center space-x-1.5 px-2.5 py-1.5 rounded text-[10px] font-bold transition-all cursor-pointer ${
              mode === "shortcuts"
                ? "bg-accent text-background shadow"
                : "text-gray-400 hover:text-gray-200"
            }`}
          >
            <Keyboard size={11} />
            <span>{L(UI_COPY.modeShortcuts, lang)}</span>
          </button>
        </div>
      </div>

      {/* ── MODE 1: HOW IT WORKS (PRESENTATION & NATURAL FLOW) ── */}
      {mode === "overview" && (
        <div className="space-y-5">
          {/* Hero Presentation Card */}
          <div className="p-4 rounded-lg bg-gradient-to-br from-gray-900 via-gray-950 to-gray-950 border border-accent/30 space-y-2.5">
            <div className="flex items-center justify-between gap-2 flex-wrap">
              <span className="text-[9px] font-mono font-bold uppercase tracking-widest px-2 py-0.5 rounded bg-accent/15 text-accent border border-accent/30">
                {L(UI_COPY.heroBadge, lang)}
              </span>
              <span className="text-[9px] font-mono text-gray-500">
                {L(UI_COPY.heroMeta, lang)}
              </span>
            </div>
            <h3 className="text-sm font-bold text-gray-100 tracking-wide">
              {L(UI_COPY.heroTitle, lang)}
            </h3>
            <p className="text-[11px] text-gray-400 leading-relaxed">
              {L(UI_COPY.heroBody, lang)}
            </p>
          </div>

          {/* Live Station Readiness Checklist */}
          {readinessItems.length > 0 && (
            <div className="p-3.5 rounded-lg bg-gray-950 border border-gray-800 space-y-2.5">
              <div className="flex items-center justify-between">
                <p className="text-[10px] font-bold uppercase tracking-wider text-accent">
                  {L(UI_COPY.readinessTitle, lang)}
                </p>
                <span className="text-[9px] font-mono text-gray-500">
                  {L(UI_COPY.readinessSub, lang)}
                </span>
              </div>
              <div className="grid grid-cols-2 sm:grid-cols-5 gap-2">
                {readinessItems.map((item) => (
                  <button
                    key={item.label}
                    type="button"
                    onClick={() => onNavigateTab?.(item.tab)}
                    className={`p-2 rounded border text-left transition-colors cursor-pointer ${
                      item.done
                        ? "bg-emerald-950/20 border-emerald-500/40 hover:border-emerald-400/70"
                        : item.optional
                        ? "bg-gray-900/40 border-gray-800 hover:border-gray-700"
                        : "bg-amber-950/15 border-amber-500/30 hover:border-amber-400/60"
                    }`}
                  >
                    <div className="flex items-center justify-between gap-1 mb-1">
                      {item.done ? (
                        <CheckCircle2 size={12} className="text-emerald-400 shrink-0" />
                      ) : (
                        <Circle
                          size={12}
                          className={
                            item.optional ? "text-gray-600 shrink-0" : "text-amber-400 shrink-0"
                          }
                        />
                      )}
                      <span
                        className={`text-[9px] font-mono font-bold uppercase ${
                          item.done
                            ? "text-emerald-300"
                            : item.optional
                            ? "text-gray-500"
                            : "text-amber-300"
                        }`}
                      >
                        {item.meta}
                      </span>
                    </div>
                    <p className="text-[10px] font-bold text-gray-200 leading-tight">
                      {item.label}
                    </p>
                  </button>
                ))}
              </div>
            </div>
          )}

          {/* Visual Horizontal Signal-Flow Strip */}
          <div className="space-y-3">
            <div className="flex items-center justify-between">
              <p className="text-[10px] font-bold uppercase tracking-wider text-accent">
                {L(UI_COPY.flowTitle, lang)}
              </p>
              <span className="text-[9px] text-gray-500 font-mono">
                {L(UI_COPY.flowStagesLabel, lang)}
              </span>
            </div>

            <div className="flex items-center justify-between gap-1.5 overflow-x-auto pb-1">
              {FLOW_STAGES.map((stage, idx) => (
                <React.Fragment key={stage.step}>
                  <button
                    type="button"
                    onClick={() => jumpToTutorial(stage.tutorialId)}
                    className="flex-1 min-w-[115px] p-2.5 rounded-lg bg-gray-900/70 border border-gray-800 hover:border-accent/50 transition-colors text-left cursor-pointer"
                  >
                    <div className="flex items-center justify-between mb-1">
                      <span className={`text-[9px] font-mono font-bold ${stage.accentClass}`}>
                        {stage.step}
                      </span>
                      {getStageIcon(stage.step)}
                    </div>
                    <p className="text-[10px] font-bold text-gray-100 truncate">
                      {L(stage.shortLabel, lang)}
                    </p>
                  </button>
                  {idx < FLOW_STAGES.length - 1 && (
                    <ArrowRight size={12} className="text-gray-600 shrink-0" />
                  )}
                </React.Fragment>
              ))}
            </div>

            {/* Detailed 5-Stage Breakdown */}
            <div className="space-y-2">
              {FLOW_STAGES.map((stage) => (
                <div
                  key={stage.step}
                  className="p-3.5 rounded-lg bg-gray-950/70 border border-gray-800 hover:border-gray-700 transition-colors"
                >
                  <div className="flex items-start justify-between gap-3">
                    <div className="flex items-start space-x-3 min-w-0">
                      <div className="w-8 h-8 rounded-lg bg-gray-900 border border-gray-800 flex items-center justify-center shrink-0 mt-0.5">
                        {getStageIcon(stage.step)}
                      </div>
                      <div className="min-w-0 space-y-1">
                        <div className="flex items-center gap-2 flex-wrap">
                          <span className={`text-[10px] font-mono font-bold ${stage.accentClass}`}>
                            {stage.step}
                          </span>
                          <span className="text-xs font-bold text-gray-100">
                            {L(stage.title, lang)}
                          </span>
                          <span className="text-[9px] font-mono text-gray-500 bg-gray-900 border border-gray-800 px-1.5 py-0.5 rounded">
                            {L(stage.where, lang)}
                          </span>
                        </div>
                        <p className="text-[11px] text-gray-400 leading-relaxed">
                          {L(stage.desc, lang)}
                        </p>
                      </div>
                    </div>

                    <button
                      type="button"
                      onClick={() => jumpToTutorial(stage.tutorialId)}
                      className="shrink-0 flex items-center space-x-1 text-[9px] font-bold text-accent/80 hover:text-accent border border-accent/25 hover:border-accent/60 bg-accent/5 px-2 py-1 rounded transition-colors cursor-pointer"
                    >
                      <span>{L(UI_COPY.guideBtn, lang)}</span>
                      <ArrowRight size={10} />
                    </button>
                  </div>
                </div>
              ))}
            </div>
          </div>

          {/* Map of Every View */}
          <div className="space-y-2.5">
            <div className="flex items-center space-x-1.5">
              <Layers size={13} className="text-accent" />
              <p className="text-[10px] font-bold uppercase tracking-wider text-accent">
                {L(UI_COPY.workspacesTitle, lang)}
              </p>
            </div>
            <div className="grid grid-cols-1 sm:grid-cols-2 gap-2">
              {WORKSPACE_MAP.map((ws) => (
                <div
                  key={ws.id}
                  className="p-3 rounded-lg bg-gray-950/60 border border-gray-800 space-y-1"
                >
                  <div className="flex items-center space-x-1.5">
                    {getWorkspaceIcon(ws.id)}
                    <span className="text-[11px] font-bold text-gray-200">
                      {L(ws.name, lang)}
                    </span>
                  </div>
                  <p className="text-[10px] text-gray-400 leading-relaxed">
                    {L(ws.role, lang)}
                  </p>
                </div>
              ))}
            </div>
          </div>

          {/* Under the Hood */}
          <div className="p-3.5 rounded-lg bg-gray-950 border border-gray-800 space-y-2">
            <p className="text-[10px] font-bold uppercase tracking-wider text-gray-300">
              {L(UI_COPY.underHoodTitle, lang)}
            </p>
            <div className="grid grid-cols-1 sm:grid-cols-3 gap-2.5 text-[10px] text-gray-400 leading-relaxed">
              {UNDER_THE_HOOD.map((card) => (
                <div
                  key={card.title.en}
                  className="p-2.5 rounded bg-gray-900/60 border border-gray-800/80"
                >
                  <p className="font-bold text-gray-200 mb-0.5">
                    {L(card.title, lang)}
                  </p>
                  {L(card.body, lang)}
                </div>
              ))}
            </div>
          </div>

          <div className="flex justify-end">
            <button
              type="button"
              onClick={() => setMode("guides")}
              className="flex items-center space-x-1.5 px-3 py-1.5 rounded text-[10px] font-bold bg-accent/15 hover:bg-accent text-accent hover:text-background border border-accent/40 transition-colors cursor-pointer"
            >
              <span>{L(UI_COPY.browseAllBtn, lang)}</span>
              <ArrowRight size={11} />
            </button>
          </div>
        </div>
      )}

      {/* ── MODE 2: CATEGORIZED STEP-BY-STEP GUIDES (13) ── */}
      {mode === "guides" && (
        <div className="space-y-4">
          {/* Category Pills */}
          <div className="flex items-center gap-1.5 flex-wrap">
            {CATEGORIES.map((cat) => {
              const active = category === cat;
              return (
                <button
                  key={cat}
                  type="button"
                  onClick={() => setCategory(cat)}
                  className={`px-2.5 py-1 rounded text-[10px] font-bold border transition-colors cursor-pointer ${
                    active
                      ? "bg-accent/15 border-accent/50 text-accent"
                      : "bg-gray-950 border-gray-800 text-gray-400 hover:text-gray-200 hover:border-gray-700"
                  }`}
                >
                  {L(UI_COPY.categories[cat], lang)} ({categoryCounts[cat]})
                </button>
              );
            })}
          </div>

          {/* Search & Expand/Collapse */}
          <div className="flex items-center justify-between gap-2.5">
            <div className="relative flex-1">
              <Search
                size={13}
                className="absolute left-3 top-1/2 -translate-y-1/2 text-gray-500"
              />
              <input
                type="text"
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                placeholder={L(UI_COPY.searchPlaceholder, lang)}
                className="w-full bg-gray-950 border border-gray-800 rounded pl-8 pr-3 py-2 text-[11px] font-mono text-gray-200 placeholder-gray-600 focus:outline-none focus:border-accent/50"
              />
            </div>
            <button
              type="button"
              onClick={() => {
                const nextVal = !allExpanded;
                const next: Record<string, boolean> = {};
                for (const item of filtered) next[item.id] = nextVal;
                setOpenIds(next);
              }}
              className="shrink-0 text-[10px] font-bold text-gray-400 hover:text-accent border border-gray-800 hover:border-accent/40 rounded px-2.5 py-2 transition-colors cursor-pointer"
            >
              {allExpanded ? L(UI_COPY.collapseAll, lang) : L(UI_COPY.expandAll, lang)}
            </button>
          </div>

          {/* Guide Accordions */}
          <div className="space-y-2.5">
            {filtered.length === 0 ? (
              <div className="p-6 text-center text-xs text-gray-500 border border-gray-800 rounded-lg bg-gray-950/40">
                {L(UI_COPY.noMatches, lang)}
              </div>
            ) : (
              filtered.map((item) => {
                const isOpen = !!openIds[item.id];
                return (
                  <div
                    key={item.id}
                    className={`rounded-lg border transition-colors ${
                      isOpen
                        ? "bg-gray-900/60 border-accent/40"
                        : "bg-gray-950/60 border-gray-800 hover:border-gray-700"
                    }`}
                  >
                    <button
                      type="button"
                      onClick={() => toggle(item.id)}
                      className="w-full p-3.5 text-left flex items-start justify-between gap-3 cursor-pointer"
                    >
                      <div className="flex items-start space-x-2.5 min-w-0">
                        <div className="mt-0.5 shrink-0">{getTutorialIcon(item.id)}</div>
                        <div className="min-w-0">
                          <div className="flex items-center gap-2 flex-wrap">
                            <span className="text-xs font-bold text-gray-100">
                              {L(item.title, lang)}
                            </span>
                            <span className="text-[9px] font-mono px-1.5 py-0.5 rounded bg-accent/10 border border-accent/30 text-accent uppercase">
                              {L(item.badge, lang)}
                            </span>
                          </div>
                          <p className="text-[10px] text-gray-400 mt-0.5 leading-snug">
                            {L(item.summary, lang)}
                          </p>
                        </div>
                      </div>
                      <div className="mt-0.5 shrink-0 text-gray-500">
                        {isOpen ? (
                          <ChevronDown size={14} className="text-accent" />
                        ) : (
                          <ChevronRight size={14} />
                        )}
                      </div>
                    </button>

                    {isOpen && (
                      <div className="px-4 pb-4 pt-2.5 border-t border-gray-800/80 space-y-3 text-[11px] text-gray-300 leading-relaxed">
                        {item.intro && (
                          <p className="text-gray-400">{L(item.intro, lang)}</p>
                        )}

                        {item.blocks.map((block, bIdx) => (
                          <div key={bIdx} className="space-y-1.5">
                            {block.heading && (
                              <p className="text-[10px] font-bold uppercase tracking-wider text-accent">
                                {L(block.heading, lang)}
                              </p>
                            )}
                            <ol className="list-decimal list-inside space-y-1.5 text-gray-300">
                              {block.steps.map((step, sIdx) => (
                                <li key={sIdx} className="leading-relaxed">
                                  {L(step, lang)}
                                </li>
                              ))}
                            </ol>
                          </div>
                        ))}

                        {item.exampleTable && (
                          <div className="p-2.5 rounded bg-gray-950 border border-gray-800 space-y-1.5">
                            <p className="text-[10px] font-bold text-amber-400 uppercase tracking-wider">
                              {L(item.exampleTable.title, lang)}
                            </p>
                            <div className="grid grid-cols-4 gap-2 text-[9px] font-mono text-gray-500 border-b border-gray-800 pb-1">
                              {item.exampleTable.headers.map((h, i) => (
                                <span key={i}>{L(h, lang)}</span>
                              ))}
                            </div>
                            <div className="space-y-1">
                              {item.exampleTable.rows.map((row, rIdx) => (
                                <div
                                  key={rIdx}
                                  className="grid grid-cols-4 gap-2 text-[10px] font-mono text-gray-200"
                                >
                                  {row.map((cell, cIdx) => (
                                    <span key={cIdx}>{cell}</span>
                                  ))}
                                </div>
                              ))}
                            </div>
                          </div>
                        )}

                        {item.tip && (
                          <div className="p-2.5 rounded bg-accent/5 border border-accent/20 text-[10px] text-gray-300">
                            <span className="font-bold text-accent uppercase mr-1.5">
                              {lang === "fr" ? "Astuce :" : "Tip:"}
                            </span>
                            {L(item.tip, lang)}
                          </div>
                        )}

                        {item.actionTab && onNavigateTab && (
                          <div className="pt-1 flex justify-end">
                            <button
                              type="button"
                              onClick={() => onNavigateTab(item.actionTab!.tab)}
                              className="flex items-center space-x-1.5 px-2.5 py-1 rounded text-[10px] font-bold bg-accent/10 hover:bg-accent text-accent hover:text-background border border-accent/35 transition-colors cursor-pointer"
                            >
                              <span>{L(item.actionTab.label, lang)}</span>
                              <ArrowRight size={10} />
                            </button>
                          </div>
                        )}
                      </div>
                    )}
                  </div>
                );
              })
            )}
          </div>
        </div>
      )}

      {/* ── MODE 3: LIVE SHORTCUTS & TROUBLESHOOTING FAQ ── */}
      {mode === "shortcuts" && (
        <div className="space-y-5">
          {/* Live Keyboard Shortcuts */}
          <div className="p-4 rounded-lg bg-gray-950 border border-gray-800 space-y-3">
            <div className="flex items-center justify-between gap-2 flex-wrap">
              <div className="flex items-center space-x-2">
                <Keyboard size={14} className="text-accent" />
                <div>
                  <p className="text-[10px] font-bold uppercase tracking-wider text-gray-200">
                    {L(UI_COPY.shortcutsTitle, lang)}
                  </p>
                  <p className="text-[9px] text-gray-500">
                    {L(UI_COPY.shortcutsSub, lang)}
                  </p>
                </div>
              </div>
              {onNavigateTab && (
                <button
                  type="button"
                  onClick={() => onNavigateTab("shortcuts")}
                  className="flex items-center space-x-1 text-[10px] font-bold text-accent hover:text-background bg-accent/10 hover:bg-accent border border-accent/35 px-2.5 py-1 rounded transition-colors cursor-pointer"
                >
                  <span>{L(UI_COPY.customizeShortcuts, lang)}</span>
                  <ArrowRight size={10} />
                </button>
              )}
            </div>

            <div className="grid grid-cols-1 sm:grid-cols-3 gap-3">
              {Object.entries(shortcutGroups).map(([groupName, specs]) => (
                <div
                  key={groupName}
                  className="p-3 rounded bg-gray-900/50 border border-gray-800/80 space-y-2"
                >
                  <p className="text-[9px] font-mono font-bold uppercase tracking-wider text-accent border-b border-gray-800 pb-1">
                    {groupName}
                  </p>
                  <div className="space-y-1.5">
                    {specs.map((spec) => (
                      <div
                        key={spec.action}
                        className="flex items-center justify-between gap-2 text-[10px]"
                      >
                        <span className="text-gray-300 truncate">{spec.label}</span>
                        <kbd className="shrink-0 px-1.5 py-0.5 rounded bg-gray-950 border border-gray-700 font-mono text-[9px] font-bold text-accent">
                          {formatKeyLabel(keyBindings[spec.action] || spec.defaultKey)}
                        </kbd>
                      </div>
                    ))}
                  </div>
                </div>
              ))}
            </div>
          </div>

          {/* Troubleshooting & FAQ */}
          <div className="space-y-2.5">
            <div className="flex items-center space-x-1.5">
              <HelpCircle size={13} className="text-accent" />
              <p className="text-[10px] font-bold uppercase tracking-wider text-accent">
                {L(UI_COPY.faqTitle, lang)}
              </p>
            </div>
            <div className="space-y-2">
              {FAQ_ITEMS.map((faq) => (
                <div
                  key={faq.id}
                  className="p-3.5 rounded-lg bg-gray-950/70 border border-gray-800 space-y-1.5"
                >
                  <p className="text-xs font-bold text-gray-100">{L(faq.q, lang)}</p>
                  <p className="text-[11px] text-gray-400 leading-relaxed">
                    {L(faq.a, lang)}
                  </p>
                  {faq.actionTab && onNavigateTab && (
                    <div className="pt-1">
                      <button
                        type="button"
                        onClick={() => onNavigateTab(faq.actionTab!.tab)}
                        className="inline-flex items-center space-x-1 text-[9px] font-bold text-accent/80 hover:text-accent transition-colors cursor-pointer"
                      >
                        <span>{L(faq.actionTab.label, lang)}</span>
                        <ArrowRight size={9} />
                      </button>
                    </div>
                  )}
                </div>
              ))}
            </div>
          </div>
        </div>
      )}
    </div>
  );
};
