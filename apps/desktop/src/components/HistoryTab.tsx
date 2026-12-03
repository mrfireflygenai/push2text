import { TRANSLATIONS, type UiLang } from "../i18n";
import type { HistoryEntry } from "../types";

interface HistoryTabProps {
  lang: UiLang;
  entries: HistoryEntry[];
  saveHistory: boolean;
  onToggleSaveHistory: (enabled: boolean) => void;
  onCopy: (text: string) => void;
  onClear: () => void;
}

export function HistoryTab({
  lang,
  entries,
  saveHistory,
  onToggleSaveHistory,
  onCopy,
  onClear,
}: HistoryTabProps) {
  const t = TRANSLATIONS[lang].history;
  const locale = lang === "ru" ? "ru-RU" : "en-US";

  return (
    <section className="space-y-4">
      <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-slate-800 bg-slate-900/60 p-4">
        <label className="flex items-center gap-2.5 text-sm cursor-pointer">
          <input
            type="checkbox"
            checked={saveHistory}
            onChange={(e) => onToggleSaveHistory(e.target.checked)}
            className="rounded border-slate-600 bg-slate-950"
          />
          <span>{t.saveHistoryLabel}</span>
        </label>

        <button
          type="button"
          onClick={onClear}
          disabled={entries.length === 0}
          className="rounded-lg border border-rose-500/40 bg-rose-500/10 hover:bg-rose-500/20 disabled:opacity-40 px-3 py-1.5 text-xs font-medium text-rose-300"
        >
          {t.clearBtn}
        </button>
      </div>

      {entries.length === 0 ? (
        <div className="rounded-xl border border-dashed border-slate-800 p-8 text-center text-sm text-slate-500">
          {t.empty}
        </div>
      ) : (
        <div className="space-y-2.5">
          {entries.map((entry) => {
            const dt = new Date(entry.timestamp_unix * 1000).toLocaleString(locale);
            const speedup = entry.rtf > 0 ? (1 / entry.rtf).toFixed(1) : "—";
            return (
              <div
                key={entry.id}
                className="rounded-xl border border-slate-800 bg-slate-900/60 p-3.5 flex items-start justify-between gap-4"
              >
                <div className="space-y-1.5 min-w-0">
                  <p className="text-sm text-slate-100 whitespace-pre-wrap break-words">
                    {entry.text}
                  </p>
                  <p className="text-xs text-slate-400">
                    {dt} · {(entry.audio_duration_ms / 1000).toFixed(1)} {t.audioSecSuffix} ·{" "}
                    {entry.processing_ms} {t.msUnit} ({speedup}x)
                  </p>
                </div>
                <button
                  type="button"
                  onClick={() => onCopy(entry.text)}
                  className="shrink-0 rounded-lg border border-slate-700 bg-slate-950 hover:border-sky-400 px-3 py-1.5 text-xs text-slate-200"
                >
                  {t.copyBtn}
                </button>
              </div>
            );
          })}
        </div>
      )}
    </section>
  );
}
