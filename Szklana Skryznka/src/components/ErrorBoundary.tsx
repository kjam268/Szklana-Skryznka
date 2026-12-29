import React from "react";
import { invoke } from "@tauri-apps/api/core";

interface ErrorBoundaryState {
  hasError: boolean;
  errorMessage: string;
}

export class ErrorBoundary extends React.Component<
  { children: React.ReactNode },
  ErrorBoundaryState
> {
  constructor(props: { children: React.ReactNode }) {
    super(props);
    this.state = { hasError: false, errorMessage: "" };
  }

  static getDerivedStateFromError(error: Error): ErrorBoundaryState {
    return {
      hasError: true,
      errorMessage: error?.message || "An unexpected rendering error occurred.",
    };
  }

  componentDidCatch(error: Error, info: React.ErrorInfo): void {
    console.error("UI ErrorBoundary caught:", error, info);
    invoke("log_frontend_error", {
      level: "error",
      source: "ErrorBoundary",
      message: error?.message || String(error),
      stack: info?.componentStack || error?.stack || null,
    }).catch(() => {});
  }

  render() {
    if (this.state.hasError) {
      return (
        <div className="flex-1 h-full flex flex-col items-center justify-center p-8 bg-background text-gray-200 font-mono text-center space-y-4">
          <div className="text-sm font-bold text-rose-400 tracking-widest uppercase">
            DISPLAY RECOVERY MODE
          </div>
          <p className="text-xs text-gray-400 max-w-md">{this.state.errorMessage}</p>
          <button
            type="button"
            onClick={() => this.setState({ hasError: false, errorMessage: "" })}
            className="px-4 py-2 rounded bg-accent text-background text-xs font-bold hover:bg-accent/90 transition-colors"
          >
            RELOAD VIEW
          </button>
        </div>
      );
    }
    return this.props.children;
  }
}
