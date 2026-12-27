import React, { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  Database, HelpCircle, Plus, Trash2, Check, RefreshCw, BookOpen, ChevronDown, ChevronUp, Sparkles
} from "lucide-react";
import { useNotificationStore } from "../store";

export interface CustomRestProvider {
  id: string;
  name: string;
  enabled: boolean;
  media_types: string[];
  url_template: string;
  auth_header_name: string;
  auth_header_value: string;
  api_key: string;
  results_path: string;
  title_path: string;
  synopsis_path: string;
  poster_path: string;
  poster_prefix: string;
  rating_path: string;
}

const PRESETS: Array<{ label: string; sample: string; data: Omit<CustomRestProvider, "id" | "enabled"> }> = [
  {
    label: "TVmaze (Free TV)",
    sample: "Twin Peaks",
    data: {
      name: "TVmaze",
      media_types: ["TVShow", "Episode", "Documentary"],
      url_template: "https://api.tvmaze.com/search/shows?q={query}",
      auth_header_name: "",
      auth_header_value: "",
      api_key: "",
      results_path: "",
      title_path: "show.name",
      synopsis_path: "show.summary",
      poster_path: "show.image.original",
      poster_prefix: "",
      rating_path: "show.rating.average",
    },
  },
  {
    label: "Jikan / MyAnimeList (Free)",
    sample: "Perfect Blue",
    data: {
      name: "Jikan (MyAnimeList)",
      media_types: ["Anime", "Movie"],
      url_template: "https://api.jikan.moe/v4/anime?q={query}&limit=3",
      auth_header_name: "",
      auth_header_value: "",
      api_key: "",
      results_path: "data",
      title_path: "title",
      synopsis_path: "synopsis",
      poster_path: "images.jpg.large_image_url",
      poster_prefix: "",
      rating_path: "score",
    },
  },
  {
    label: "Blank HTTPS JSON API",
    sample: "City Lights",
    data: {
      name: "My Custom DB",
      media_types: ["All"],
      url_template: "https://api.example.com/search?q={query}&year={year}&apikey={api_key}",
      auth_header_name: "",
      auth_header_value: "Bearer {api_key}",
      api_key: "",
      results_path: "results",
      title_path: "title",
      synopsis_path: "overview",
      poster_path: "poster_url",
      poster_prefix: "",
      rating_path: "rating",
    },
  },
];

const MEDIA_TYPE_OPTIONS = ["All", "Movie", "TVShow", "Episode", "Documentary", "Anime"];

const FieldTip: React.FC<{ text: string }> = ({ text }) => (
  <span className="relative group inline-flex items-center ml-1 align-middle">
    <HelpCircle size={11} className="text-gray-500 hover:text-accent cursor-help" />
    <span className="pointer-events-none opacity-0 group-hover:opacity-100 transition-opacity duration-150 absolute left-5 top-1/2 -translate-y-1/2 z-50 w-64 p-2.5 rounded-lg bg-gray-950 border border-accent/40 text-[10px] text-gray-200 font-sans font-normal normal-case tracking-normal shadow-2xl leading-relaxed">
      {text}
    </span>
  </span>
);

export const CustomRestDbBuilder: React.FC = () => {
  const showToast = useNotificationStore((s) => s.showToast);
  const [providers, setProviders] = useState<CustomRestProvider[]>([]);
  const [showTutorial, setShowTutorial] = useState(false);
  const [showBuilder, setShowBuilder] = useState(false);
  const [draft, setDraft] = useState<CustomRestProvider>({
    id: "",
    enabled: true,
    ...PRESETS[0].data,
  });
  const [testQuery, setTestQuery] = useState("Twin Peaks");
  const [isTesting, setIsTesting] = useState(false);
  const [testResult, setTestResult] = useState<{ title?: string; synopsis?: string; poster_path?: string; rating?: number } | null>(null);

  useEffect(() => {
    invoke<string | null>("get_setting", { key: "custom_metadata_providers" })
      .then((raw) => {
        if (!raw) return;
        const parsed = JSON.parse(raw);
        if (Array.isArray(parsed)) setProviders(parsed);
      })
      .catch(() => {});
  }, []);

  const persistProviders = async (next: CustomRestProvider[]) => {
    setProviders(next);
    try {
      await invoke("set_setting", { key: "custom_metadata_providers", value: JSON.stringify(next) });
    } catch (e) {
      showToast(`Failed to save custom databases: ${e}`, "error");
    }
  };

  const applyPreset = (idx: number) => {
    const p = PRESETS[idx];
    setDraft((prev) => ({
      ...prev,
      ...p.data,
    }));
    setTestQuery(p.sample);
    setTestResult(null);
  };

  const handleTest = async () => {
    setIsTesting(true);
    setTestResult(null);
    try {
      const res = await invoke<{ title: string; synopsis: string; poster_path?: string; rating?: number }>(
        "test_custom_rest_provider",
        { provider: draft, sampleQuery: testQuery }
      );
      setTestResult(res);
      showToast(`Connected! Matched "${res.title}"`, "success");
    } catch (e) {
      showToast(`Test failed: ${e}`, "error");
    } finally {
      setIsTesting(false);
    }
  };

  const handleSaveDraft = async () => {
    if (!draft.name.trim() || !draft.url_template.trim()) {
      showToast("Provide both a Name and an https:// Search URL Template", "error");
      return;
    }
    const finalItem: CustomRestProvider = {
      ...draft,
      id: draft.id || `custom_db_${Date.now()}`,
      name: draft.name.trim(),
    };
    const exists = providers.some((p) => p.id === finalItem.id);
    const next = exists
      ? providers.map((p) => (p.id === finalItem.id ? finalItem : p))
      : [...providers, finalItem];
    await persistProviders(next);
    showToast(`Saved custom database "${finalItem.name}"`, "success");
    setShowBuilder(false);
    setTestResult(null);
  };

  return (
    <div className="pt-6 border-t border-gray-800/80 space-y-4">
      <div className="flex items-center justify-between">
        <div className="flex items-center space-x-2">
          <Database size={14} className="text-accent" />
          <div>
            <p className="text-xs font-bold text-gray-200 uppercase tracking-wider">
              Custom Metadata Databases (REST / JSON)
            </p>
            <p className="text-[10px] text-gray-500">
              Plug in any external HTTPS JSON movie/TV/documentary API as an automatic metadata fallback.
            </p>
          </div>
        </div>
        <div className="flex items-center space-x-2">
          <button
            type="button"
            onClick={() => setShowTutorial((p) => !p)}
            className="flex items-center space-x-1 text-[10px] font-bold px-2.5 py-1.5 rounded border border-gray-700 bg-gray-900 text-gray-300 hover:border-accent/50 hover:text-accent transition-colors"
          >
            <BookOpen size={11} />
            <span>TUTORIAL</span>
            {showTutorial ? <ChevronUp size={10} /> : <ChevronDown size={10} />}
          </button>
          <button
            type="button"
            onClick={() => {
              setDraft({ id: "", enabled: true, ...PRESETS[0].data });
              setTestQuery(PRESETS[0].sample);
              setTestResult(null);
              setShowBuilder((p) => !p);
            }}
            className="flex items-center space-x-1 text-[10px] font-bold px-2.5 py-1.5 rounded border border-accent/40 bg-accent/15 text-accent hover:bg-accent hover:text-background transition-colors"
          >
            <Plus size={11} />
            <span>{showBuilder ? "CLOSE" : "ADD DATABASE"}</span>
          </button>
        </div>
      </div>

      {/* Built-in 60-Second Tutorial */}
      {showTutorial && (
        <div className="bg-cyan-950/20 border border-accent/30 rounded-lg p-4 space-y-2.5 text-[10px] font-sans text-gray-300 leading-relaxed">
          <div className="flex items-center space-x-1.5 text-accent font-mono font-bold uppercase tracking-wider">
            <Sparkles size={12} />
            <span>Quick Tutorial — Connect Any JSON Database in 3 Steps</span>
          </div>
          <ol className="list-decimal list-inside space-y-1.5 text-gray-300">
            <li>
              <strong className="text-gray-100">Pick a Starter Preset or paste your Search URL:</strong> Use{" "}
              <code className="bg-black/50 px-1 rounded text-accent">{"{query}"}</code> where the movie/show title goes (and optional{" "}
              <code className="bg-black/50 px-1 rounded text-accent">{"{year}"}</code> /{" "}
              <code className="bg-black/50 px-1 rounded text-accent">{"{api_key}"}</code>). Must use <code className="text-emerald-400">https://</code>.
            </li>
            <li>
              <strong className="text-gray-100">Map JSON fields using dot-paths:</strong> If the API returns{" "}
              <code className="bg-black/50 px-1 rounded text-gray-200">{`{"data": [{"title": "City Lights", "images": {"poster": "https://..."}}]}`}</code>,
              set <em>Results Path</em> to <code className="text-accent">data</code>, <em>Title</em> to <code className="text-accent">title</code>, and{" "}
              <em>Poster</em> to <code className="text-accent">images.poster</code>. Leave <em>Results Path</em> blank if the API returns a top-level array <code>[...]</code>.
            </li>
            <li>
              <strong className="text-gray-100">Click TEST QUERY, then SAVE:</strong> You’ll see the extracted title, poster, and synopsis immediately before adding it to your station.
            </li>
          </ol>
        </div>
      )}

      {/* Existing Custom Databases */}
      {providers.length > 0 && (
        <div className="space-y-1.5">
          {providers.map((p) => (
            <div
              key={p.id}
              className="flex items-center justify-between bg-gray-900/70 border border-gray-800 rounded-lg px-3 py-2 text-[10px] gap-2"
            >
              <label className="flex items-center space-x-2 cursor-pointer min-w-0 flex-1">
                <input
                  type="checkbox"
                  checked={p.enabled}
                  onChange={(e) =>
                    persistProviders(
                      providers.map((x) => (x.id === p.id ? { ...x, enabled: e.target.checked } : x))
                    )
                  }
                  className="accent-cyan-400"
                />
                <span className="font-bold text-gray-200 truncate">{p.name}</span>
                <span className="text-[9px] text-gray-500 truncate">
                  ({(p.media_types || ["All"]).join(", ")})
                </span>
              </label>
              <div className="flex items-center space-x-1.5 shrink-0">
                <button
                  type="button"
                  onClick={() => {
                    setDraft(p);
                    setTestResult(null);
                    setShowBuilder(true);
                  }}
                  className="px-2 py-1 rounded bg-gray-800 hover:bg-gray-700 text-gray-300 font-bold text-[9px]"
                >
                  EDIT
                </button>
                <button
                  type="button"
                  onClick={() => persistProviders(providers.filter((x) => x.id !== p.id))}
                  className="p-1 text-gray-500 hover:text-rose-400"
                  title="Delete custom database"
                >
                  <Trash2 size={12} />
                </button>
              </div>
            </div>
          ))}
        </div>
      )}

      {/* Builder Form */}
      {showBuilder && (
        <div className="bg-panel border border-gray-800 rounded-lg p-4 space-y-3.5">
          <div className="flex flex-wrap items-center gap-1.5">
            <span className="text-[9px] font-bold text-gray-500 uppercase tracking-wider mr-1">Starter Presets:</span>
            {PRESETS.map((preset, idx) => (
              <button
                key={preset.label}
                type="button"
                onClick={() => applyPreset(idx)}
                className="text-[9px] font-bold px-2 py-1 rounded bg-gray-900 border border-gray-800 text-gray-300 hover:border-accent/50 hover:text-accent transition-colors"
              >
                {preset.label}
              </button>
            ))}
          </div>

          <div className="grid grid-cols-1 sm:grid-cols-2 gap-3 text-[10px]">
            <div>
              <label className="text-gray-400 font-bold uppercase tracking-wider block mb-1">
                Database Name
                <FieldTip text="A friendly label for this database (e.g. 'Jikan Anime', 'TVmaze', or 'Trakt')." />
              </label>
              <input
                type="text"
                value={draft.name}
                onChange={(e) => setDraft({ ...draft, name: e.target.value })}
                className="w-full bg-gray-900 border border-gray-800 rounded px-2.5 py-1.5 text-gray-200 focus:outline-none focus:border-accent"
              />
            </div>

            <div>
              <label className="text-gray-400 font-bold uppercase tracking-wider block mb-1">
                API Key (Optional)
                <FieldTip text="Optional secret injected wherever you place {api_key} in the URL or Auth Header." />
              </label>
              <input
                type="password"
                value={draft.api_key}
                onChange={(e) => setDraft({ ...draft, api_key: e.target.value })}
                placeholder="Leave blank for public APIs…"
                className="w-full bg-gray-900 border border-gray-800 rounded px-2.5 py-1.5 text-gray-200 focus:outline-none focus:border-accent"
              />
            </div>
          </div>

          <div className="text-[10px]">
            <label className="text-gray-400 font-bold uppercase tracking-wider block mb-1">
              Search URL Template (HTTPS)
              <FieldTip text="Use {query} for the title, {year} for the release year, and {api_key} if passed in the query string. Example: https://api.tvmaze.com/search/shows?q={query}" />
            </label>
            <input
              type="text"
              value={draft.url_template}
              onChange={(e) => setDraft({ ...draft, url_template: e.target.value })}
              className="w-full bg-gray-900 border border-gray-800 rounded px-2.5 py-1.5 font-mono text-gray-200 focus:outline-none focus:border-accent"
            />
          </div>

          <div className="grid grid-cols-1 sm:grid-cols-2 gap-3 text-[10px]">
            <div>
              <label className="text-gray-400 font-bold uppercase tracking-wider block mb-1">
                Auth Header Name (Optional)
                <FieldTip text="Optional HTTP header name such as 'Authorization' or 'X-API-Key'. Leave blank if not needed." />
              </label>
              <input
                type="text"
                value={draft.auth_header_name}
                onChange={(e) => setDraft({ ...draft, auth_header_name: e.target.value })}
                placeholder="e.g. Authorization or X-API-Key"
                className="w-full bg-gray-900 border border-gray-800 rounded px-2.5 py-1.5 text-gray-200 focus:outline-none focus:border-accent"
              />
            </div>
            <div>
              <label className="text-gray-400 font-bold uppercase tracking-wider block mb-1">
                Auth Header Value (Optional)
                <FieldTip text="Header value template, e.g. 'Bearer {api_key}' or '{api_key}'." />
              </label>
              <input
                type="text"
                value={draft.auth_header_value}
                onChange={(e) => setDraft({ ...draft, auth_header_value: e.target.value })}
                placeholder="e.g. Bearer {api_key}"
                className="w-full bg-gray-900 border border-gray-800 rounded px-2.5 py-1.5 text-gray-200 focus:outline-none focus:border-accent"
              />
            </div>
          </div>

          {/* Media Types */}
          <div className="text-[10px]">
            <label className="text-gray-400 font-bold uppercase tracking-wider block mb-1.5">
              Use For Media Types
              <FieldTip text="Choose which media types should query this database as a fallback." />
            </label>
            <div className="flex flex-wrap gap-1.5">
              {MEDIA_TYPE_OPTIONS.map((mt) => {
                const active = draft.media_types.includes(mt);
                return (
                  <button
                    key={mt}
                    type="button"
                    onClick={() => {
                      const next = active
                        ? draft.media_types.filter((x) => x !== mt)
                        : [...draft.media_types, mt];
                      setDraft({ ...draft, media_types: next.length ? next : ["All"] });
                    }}
                    className={`px-2 py-0.5 rounded border text-[9px] font-bold transition-colors ${
                      active
                        ? "bg-accent/15 border-accent/40 text-accent"
                        : "bg-gray-900 border-gray-800 text-gray-500 hover:text-gray-300"
                    }`}
                  >
                    {mt}
                  </button>
                );
              })}
            </div>
          </div>

          {/* JSON Field Mapping */}
          <div className="grid grid-cols-2 sm:grid-cols-3 gap-2.5 text-[10px] pt-2 border-t border-gray-800/80">
            <div>
              <label className="text-gray-400 font-bold uppercase block mb-1">
                Results Path
                <FieldTip text="Dot-path to the results array (e.g. 'results' or 'data'). Leave blank if the JSON root is already an array." />
              </label>
              <input
                type="text"
                value={draft.results_path}
                onChange={(e) => setDraft({ ...draft, results_path: e.target.value })}
                placeholder="(blank for root array)"
                className="w-full bg-gray-900 border border-gray-800 rounded px-2 py-1 font-mono text-gray-200 focus:outline-none focus:border-accent"
              />
            </div>
            <div>
              <label className="text-gray-400 font-bold uppercase block mb-1">
                Title Path
                <FieldTip text="Dot-path inside each result item to the title (e.g. 'title' or 'show.name')." />
              </label>
              <input
                type="text"
                value={draft.title_path}
                onChange={(e) => setDraft({ ...draft, title_path: e.target.value })}
                className="w-full bg-gray-900 border border-gray-800 rounded px-2 py-1 font-mono text-gray-200 focus:outline-none focus:border-accent"
              />
            </div>
            <div>
              <label className="text-gray-400 font-bold uppercase block mb-1">
                Synopsis Path
                <FieldTip text="Dot-path to the description/overview (e.g. 'overview', 'synopsis', or 'show.summary')." />
              </label>
              <input
                type="text"
                value={draft.synopsis_path}
                onChange={(e) => setDraft({ ...draft, synopsis_path: e.target.value })}
                className="w-full bg-gray-900 border border-gray-800 rounded px-2 py-1 font-mono text-gray-200 focus:outline-none focus:border-accent"
              />
            </div>
            <div>
              <label className="text-gray-400 font-bold uppercase block mb-1">
                Poster Path
                <FieldTip text="Dot-path to the poster image URL (e.g. 'poster_url' or 'show.image.original')." />
              </label>
              <input
                type="text"
                value={draft.poster_path}
                onChange={(e) => setDraft({ ...draft, poster_path: e.target.value })}
                className="w-full bg-gray-900 border border-gray-800 rounded px-2 py-1 font-mono text-gray-200 focus:outline-none focus:border-accent"
              />
            </div>
            <div>
              <label className="text-gray-400 font-bold uppercase block mb-1">
                Poster Prefix
                <FieldTip text="Optional base URL prepended if the API returns relative image paths (e.g. 'https://image.tmdb.org/t/p/w500')." />
              </label>
              <input
                type="text"
                value={draft.poster_prefix}
                onChange={(e) => setDraft({ ...draft, poster_prefix: e.target.value })}
                placeholder="Optional https://…"
                className="w-full bg-gray-900 border border-gray-800 rounded px-2 py-1 font-mono text-gray-200 focus:outline-none focus:border-accent"
              />
            </div>
            <div>
              <label className="text-gray-400 font-bold uppercase block mb-1">
                Rating Path
                <FieldTip text="Dot-path to the numeric score (e.g. 'score' or 'show.rating.average')." />
              </label>
              <input
                type="text"
                value={draft.rating_path}
                onChange={(e) => setDraft({ ...draft, rating_path: e.target.value })}
                className="w-full bg-gray-900 border border-gray-800 rounded px-2 py-1 font-mono text-gray-200 focus:outline-none focus:border-accent"
              />
            </div>
          </div>

          {/* Live Test + Save Bar */}
          <div className="flex items-center space-x-2 pt-2 border-t border-gray-800/80">
            <input
              type="text"
              value={testQuery}
              onChange={(e) => setTestQuery(e.target.value)}
              placeholder="Sample title to test (e.g. Twin Peaks)…"
              className="flex-1 bg-gray-900 border border-gray-800 rounded px-2.5 py-1.5 text-[10px] text-gray-200 focus:outline-none focus:border-accent"
            />
            <button
              type="button"
              onClick={handleTest}
              disabled={isTesting}
              className="flex items-center space-x-1 px-3 py-1.5 rounded bg-gray-900 hover:bg-gray-800 border border-gray-700 text-gray-200 text-[10px] font-bold transition-colors disabled:opacity-40"
            >
              {isTesting ? <RefreshCw size={10} className="animate-spin" /> : <Check size={10} className="text-emerald-400" />}
              <span>TEST QUERY</span>
            </button>
            <button
              type="button"
              onClick={handleSaveDraft}
              className="flex items-center space-x-1 px-3 py-1.5 rounded bg-accent hover:bg-cyan-400 text-background text-[10px] font-extrabold transition-colors"
            >
              <span>SAVE DATABASE</span>
            </button>
          </div>

          {testResult && (
            <div className="flex items-start space-x-3 bg-gray-950 border border-emerald-500/30 rounded-lg p-3 text-[10px]">
              {testResult.poster_path && (
                <img
                  src={testResult.poster_path}
                  alt={testResult.title || "Poster preview"}
                  className="w-12 h-16 object-cover rounded border border-gray-800 shrink-0"
                />
              )}
              <div className="min-w-0 space-y-1">
                <div className="font-bold text-emerald-400">
                  {testResult.title || "(no title)"}{" "}
                  {testResult.rating ? <span className="text-gray-400 font-normal">· ★ {testResult.rating}</span> : null}
                </div>
                <p className="text-gray-400 line-clamp-2 font-sans">{testResult.synopsis || "No synopsis"}</p>
              </div>
            </div>
          )}
        </div>
      )}
    </div>
  );
};
