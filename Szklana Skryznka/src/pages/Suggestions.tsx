import React, { useEffect, useState, useMemo } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Lightbulb, RotateCw, Star, Film, CheckCircle, Database, Bookmark, BookmarkCheck } from "lucide-react";
import { useWatchlistStore } from "../store";

interface RecommendedItem {
  id: string;
  title: string;
  year: number;
  director: string;
  cast: string[];
  synopsis: string;
  rating: number;
  poster_path?: string;
  sourceEngine: string;
  affinityHit: boolean;
}

export const Suggestions: React.FC = () => {
  const [suggestions, setSuggestions] = useState<RecommendedItem[]>([]);
  const [isLoading, setIsLoading] = useState(false);
  const [minRating, setMinRating] = useState(7.5);
  const watchlistItems = useWatchlistStore((s) => s.items);
  const fetchWatchlist = useWatchlistStore((s) => s.fetchWatchlist);
  const addItem = useWatchlistStore((s) => s.addItem);
  const watchlistIdSet = useMemo(() => new Set(watchlistItems.map((w) => w.id)), [watchlistItems]);
  const [addingId, setAddingId] = useState<string | null>(null);

  const fetchSuggestions = async () => {
    setIsLoading(true);
    try {
      const res = await invoke<RecommendedItem[]>("get_smart_suggestions", { minRating });
      setSuggestions(res);
    } catch (e) {
      console.error("Failed to load suggestions:", e);
    } finally {
      setIsLoading(false);
    }
  };

  useEffect(() => {
    fetchSuggestions();
    fetchWatchlist();
  }, [fetchWatchlist]);

  const handleAddToWatchlist = async (item: RecommendedItem) => {
    if (watchlistIdSet.has(item.id)) return;
    setAddingId(item.id);
    try {
      await addItem({
        id: item.id,
        title: item.title,
        year: item.year,
        director: item.director,
        synopsis: item.synopsis,
        rating: item.rating,
        poster_path: item.poster_path,
      });
    } catch (e) {
      console.error(`Failed to add watchlist item: ${e}`);
    } finally {
      setAddingId(null);
    }
  };

  return (
    <div className="flex-1 h-screen flex flex-col justify-between p-6 bg-background text-gray-200 font-mono overflow-hidden">
      {/* HEADER CONTROLS */}
      <div className="space-y-4 shrink-0">
        <div className="flex items-center justify-between border-b border-gray-800 pb-3">
          <span className="text-sm font-bold tracking-widest text-accent flex items-center space-x-2">
            <Lightbulb size={16} />
            <span>WORLDWIDE TOP MOVIE SUGGESTIONS</span>
          </span>
          <div className="flex items-center space-x-2">
            <button
              onClick={() => window.dispatchEvent(new CustomEvent("switch-tab", { detail: "watchlist" }))}
              className="flex items-center space-x-1.5 bg-gray-800 border border-gray-700 text-gray-300 hover:text-accent hover:border-accent/40 font-bold text-xs rounded px-3 py-1.5 transition-colors"
            >
              <Bookmark size={12} />
              <span>WATCHLIST ({watchlistItems.length})</span>
            </button>
            <button onClick={fetchSuggestions} disabled={isLoading}
              className="bg-accent text-background font-bold text-xs rounded px-4 py-1.5 hover:bg-cyan-400 flex items-center space-x-1.5 transition-colors">
              <RotateCw size={12} className={isLoading ? "animate-spin" : ""} />
              <span>{isLoading ? "LOADING..." : "REFRESH"}</span>
            </button>
          </div>
        </div>
        <div className="flex items-center space-x-3 mt-3">
          <span className="text-[10px] text-gray-500 font-bold w-28 shrink-0">MIN RATING:</span>
          <input type="range" min={7.5} max={10} step={0.1} value={minRating}
            onChange={e => setMinRating(parseFloat(e.target.value))}
            onMouseUp={fetchSuggestions}
            className="flex-1 accent-cyan-400 h-1" />
          <span className="text-[10px] font-bold text-accent w-8 text-right">{minRating.toFixed(1)}</span>
        </div>
        <p className="text-[10px] text-gray-500 mt-1">
          Genre affinity engine — weights results by your most-played genres, filtered at rating ≥ {minRating.toFixed(1)}.
        </p>
      </div>

      {/* SUGGESTIONS LIST CARDS */}
      <div className="flex-1 mt-6 overflow-y-auto space-y-4 pr-2 scrollbar-thin">
        {isLoading ? (
          <div className="h-full flex items-center justify-center text-xs text-gray-500">
            Querying top 100k worldwide database...
          </div>
        ) : suggestions.length === 0 ? (
          <div className="h-full flex items-center justify-center text-xs text-gray-500">
            No suggestions available. Check if library catalog contains all matches.
          </div>
        ) : (
          suggestions.map((item) => {
            const inWatchlist = watchlistIdSet.has(item.id);
            const isAdding = addingId === item.id;

            return (
              <div 
                key={item.id} 
                className="bg-panel border border-gray-800 rounded-lg p-5 flex items-start space-x-5 hover:border-accent/40 transition-colors duration-200"
              >
                {/* Poster graphic image */}
                <div className="w-24 h-36 bg-gray-950 rounded border border-gray-800 overflow-hidden shrink-0 flex items-center justify-center relative">
                  {item.poster_path ? (
                    <img 
                      src={item.poster_path} 
                      alt={item.title} 
                      className="w-full h-full object-cover"
                      loading="lazy"
                    />
                  ) : (
                    <div className="flex flex-col items-center justify-center text-gray-700 text-center p-1">
                      <Film size={24} />
                      <span className="text-[8px] text-gray-600 font-bold mt-1">NO ART</span>
                    </div>
                  )}
                  {inWatchlist && (
                    <div className="absolute top-1 right-1 bg-accent/90 rounded-full p-0.5">
                      <BookmarkCheck size={10} className="text-background" />
                    </div>
                  )}
                </div>

                {/* Suggestions Info */}
                <div className="flex-1 flex flex-col justify-between h-36">
                  <div className="space-y-1">
                    <div className="flex justify-between items-start">
                      <span className="text-sm font-bold text-gray-200 hover:text-accent cursor-pointer">{item.title}</span>
                      <div className="flex items-center space-x-1.5">
                        {item.affinityHit && (
                          <span className="text-[8px] font-bold bg-accent/15 border border-accent/30 text-accent px-1.5 py-0.5 rounded uppercase tracking-wide">★ Affinity</span>
                        )}
                        <div className="flex items-center space-x-1 bg-gray-900 border border-gray-800 px-2 py-0.5 rounded text-[10px]">
                          <Star size={10} className="text-amber-500 fill-amber-500" />
                          <span className="text-gray-300 font-bold">{item.rating.toFixed(1)}</span>
                        </div>
                      </div>
                    </div>
                    <div className="text-[10px] text-gray-500 font-bold flex space-x-3">
                      <span>YEAR: {item.year}</span>
                      <span>DIRECTOR: {item.director}</span>
                    </div>
                    <div className="text-[9px] text-gray-500 truncate font-sans">
                      CAST: {Array.isArray(item.cast) ? item.cast.join(", ") : item.cast}
                    </div>
                    <p className="text-[11px] text-gray-400 font-sans leading-relaxed line-clamp-2 mt-2">
                      {item.synopsis}
                    </p>
                  </div>

                  {/* Inline Action Buttons */}
                  <div className="flex space-x-3 pt-2 border-t border-gray-950 text-[10px]">
                    <button
                      onClick={() => handleAddToWatchlist(item)}
                      disabled={inWatchlist || isAdding}
                      className={`flex items-center space-x-1 px-3 py-1 rounded transition-colors ${
                        inWatchlist 
                          ? "bg-emerald-500/10 border border-emerald-500/20 text-emerald-500" 
                          : isAdding
                          ? "bg-accent/10 border border-accent/20 text-accent opacity-60"
                          : "bg-gray-800 border border-gray-700 text-gray-400 hover:text-gray-200 hover:bg-gray-700"
                      }`}
                    >
                      <CheckCircle size={12} className={inWatchlist ? "text-emerald-500" : "text-gray-500"} />
                      <span>{inWatchlist ? "IN WATCHLIST" : isAdding ? "SAVING..." : "ADD TO WATCHLIST"}</span>
                    </button>
                    <span className="text-[9px] text-gray-600 self-center flex items-center space-x-1">
                      <Database size={10} />
                      <span>ID: {item.id}</span>
                    </span>
                  </div>
                </div>
              </div>
            );
          })
        )}
      </div>

      {/* FOOTER */}
      <div className="mt-4 pt-4 border-t border-gray-800 text-[10px] text-gray-500 flex justify-between select-none shrink-0">
        <span>ENGINE: {suggestions.some(s => s.affinityHit) ? "GENRE AFFINITY RESOLVER" : "CURATED DISCOVERY"}</span>
        <span className="text-accent">WATCHLIST: {watchlistItems.length} ITEMS · MIN RATING: {minRating.toFixed(1)}</span>
      </div>
    </div>
  );
};
