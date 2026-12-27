import React, { useEffect, useState } from "react";
import { Clock } from "lucide-react";

/**
 * Isolated 1-second studio wall clock so its tick never triggers re-renders
 * of the parent OnAir monitor or playout state tree.
 */
export const BroadcastClock: React.FC = React.memo(() => {
  const [timeStr, setTimeStr] = useState(() =>
    new Date().toLocaleTimeString("en-US", { hour12: false })
  );

  useEffect(() => {
    const id = setInterval(() => {
      setTimeStr(new Date().toLocaleTimeString("en-US", { hour12: false }));
    }, 1000);
    return () => clearInterval(id);
  }, []);

  return (
    <div className="flex items-center space-x-2 bg-gray-900/90 border border-gray-800 px-3 py-1 rounded shadow-inner">
      <Clock size={14} className="text-accent" />
      <span className="text-xs text-accent font-bold tracking-wider">{timeStr}</span>
    </div>
  );
});

BroadcastClock.displayName = "BroadcastClock";
