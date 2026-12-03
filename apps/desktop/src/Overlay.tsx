import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { normalizeUiLang, TRANSLATIONS, type UiLang } from "./i18n";
import type { OverlayStatePayload } from "./types";

const BAR_WEIGHTS = [0.45, 0.7, 0.95, 1.0, 0.85, 0.65, 0.9, 1.0, 0.75, 0.55, 0.8, 0.5];

export default function Overlay() {
  const [lang, setLang] = useState<UiLang>("en");
  const [payload, setPayload] = useState<OverlayStatePayload>({
    status: "idle",
    rms: 0,
  });

  useEffect(() => {
    document.documentElement.style.background = "transparent";
    document.body.style.background = "transparent";
    void invoke<string>("get_resolved_language")
      .then((code) => setLang(normalizeUiLang(code)))
      .catch(() => {});
    const unlistenState = listen<OverlayStatePayload>("overlay-state", (ev) => {
      setPayload(ev.payload);
    });
    const unlistenLang = listen<string>("language-changed", (ev) => {
      setLang(normalizeUiLang(ev.payload));
    });
    return () => {
      void unlistenState.then((fn) => fn());
      void unlistenLang.then((fn) => fn());
    };
  }, []);

  if (payload.status === "idle") {
    return null;
  }

  const t = TRANSLATIONS[lang].overlay;
  const isProcessing = payload.status === "processing";
  const level = Math.min(1, Math.sqrt(Math.max(0, payload.rms)) * 2.4);

  return (
    <div className="h-screen w-screen flex items-center justify-center bg-transparent select-none overflow-hidden">
      <div className="flex items-center gap-3 rounded-full bg-slate-900/95 border border-slate-700/80 px-4 py-2 shadow-lg">
        <span
          className={`h-2.5 w-2.5 rounded-full ${
            isProcessing ? "bg-amber-400 animate-pulse" : "bg-rose-500 animate-pulse"
          }`}
        />
        <span className="text-xs font-medium text-slate-100 whitespace-nowrap">
          {isProcessing ? t.processing : t.recording}
        </span>
        <div className="flex items-center gap-0.5 h-5">
          {BAR_WEIGHTS.map((w, idx) => {
            const hPct = isProcessing
              ? 35
              : Math.max(18, Math.min(100, Math.round((0.18 + level * w * 0.9) * 100)));
            return (
              <span
                key={idx}
                className={`w-1 rounded-full transition-all duration-75 ${
                  isProcessing ? "bg-amber-400/80" : "bg-sky-400"
                }`}
                style={{ height: `${hPct}%` }}
              />
            );
          })}
        </div>
      </div>
    </div>
  );
}
