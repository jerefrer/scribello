import { Component, type ReactNode } from "react";

/**
 * Last-resort screen if rendering fails, instead of a blank window. It sits
 * outside the i18n provider, so it carries both languages.
 */
export class ErrorBoundary extends Component<{ children: ReactNode }, { error: Error | null }> {
  state = { error: null as Error | null };

  static getDerivedStateFromError(error: Error) {
    return { error };
  }

  render() {
    if (!this.state.error) return this.props.children;
    return (
      <div className="flex h-full items-center justify-center bg-paper p-10">
        <div className="max-w-[460px] rounded-[18px] bg-panel p-8 shadow-[var(--shadow-card)]">
          <h1 className="font-serif text-[22px] font-medium">Un problème est survenu · Something went wrong</h1>
          <p className="mt-3 text-sm text-ink-soft">
            Vos transcriptions sont enregistrées. Rechargez la fenêtre pour continuer.
            <br />
            Your transcripts are saved. Reload the window to continue.
          </p>
          <pre className="mt-4 max-h-40 overflow-auto rounded-lg bg-sunk p-3 text-xs text-ink-soft">{String(this.state.error)}</pre>
          <button
            onClick={() => location.reload()}
            className="mt-5 h-9 rounded-lg bg-accent px-4 text-sm font-medium text-white hover:bg-accent-strong"
          >
            Recharger · Reload
          </button>
        </div>
      </div>
    );
  }
}
