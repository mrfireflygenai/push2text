import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { TRANSLATIONS, type UiLang } from "../i18n";
import type { AppSettings, DiagnosticsReport, TranscriptionResultDto } from "../types";

interface HelpTabProps {
  lang: UiLang;
  settings: AppSettings;
  onCopyText: (text: string) => void;
}

export function HelpTab({ lang, settings, onCopyText }: HelpTabProps) {
  const t = TRANSLATIONS[lang].help;
  const [diagnostics, setDiagnostics] = useState<DiagnosticsReport | null>(null);
  const [licenses, setLicenses] = useState<string>("");
  const [showLicenses, setShowLicenses] = useState(false);

  const [sandboxRecording, setSandboxRecording] = useState(false);
  const [sandboxLoading, setSandboxLoading] = useState(false);
  const [sandboxText, setSandboxText] = useState("");
  const [sandboxStats, setSandboxStats] = useState<TranscriptionResultDto | null>(null);
  const [sandboxError, setSandboxError] = useState<string | null>(null);
  const [copiedNotice, setCopiedNotice] = useState<string | null>(null);

  const loadDiagnostics = async () => {
    try {
      const rep = await invoke<DiagnosticsReport>("run_diagnostics");
      setDiagnostics(rep);
    } catch (e) {
      setSandboxError(String(e));
    }
  };

  useEffect(() => {
    void loadDiagnostics();
  }, [lang]);

  const toggleSandbox = async () => {
    setSandboxError(null);
    if (!sandboxRecording) {
      try {
        await invoke("start_sandbox_recording");
        setSandboxRecording(true);
      } catch (e) {
        setSandboxError(String(e));
      }
      return;
    }

    setSandboxRecording(false);
    setSandboxLoading(true);
    try {
      const res = await invoke<TranscriptionResultDto>("stop_sandbox_recording");
      setSandboxText(res.text);
      setSandboxStats(res);
    } catch (e) {
      setSandboxError(String(e));
    } finally {
      setSandboxLoading(false);
    }
  };

  const handleToggleLicenses = async () => {
    if (!licenses) {
      try {
        const text = await invoke<string>("get_third_party_licenses");
        setLicenses(text);
      } catch (e) {
        setLicenses(String(e));
      }
    }
    setShowLicenses((v) => !v);
  };

  const copyReport = () => {
    if (!diagnostics) return;
    onCopyText(diagnostics.report_text);
    setCopiedNotice(t.reportCopied);
    setTimeout(() => setCopiedNotice(null), 3500);
  };

  const statusBadge = (status: string) => {
    if (status === "ok") {
      return "bg-emerald-500/15 text-emerald-300 border-emerald-500/30";
    }
    if (status === "warn") {
      return "bg-amber-500/15 text-amber-300 border-amber-500/30";
    }
    return "bg-rose-500/15 text-rose-300 border-rose-500/30";
  };

  return (
    <section className="space-y-5">
      {/* 1. Quick Start & Interactive Sandbox */}
      <div className="rounded-xl border border-slate-800 bg-slate-900/60 p-4 space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div>
            <h2 className="text-sm font-semibold text-slate-100">{t.quickStartTitle}</h2>
            <p className="text-xs text-slate-400">
              {t.currentHotkey}{" "}
              <code className="rounded bg-slate-950 px-1.5 py-0.5 text-sky-300">
                {settings.shortcut}
              </code>{" "}
              · {t.modeLabel}{" "}
              <span className="text-slate-200">
                {settings.mode === "toggle" ? t.modeToggleDesc : t.modePttDesc}
              </span>
            </p>
          </div>

          <button
            type="button"
            disabled={sandboxLoading}
            onClick={toggleSandbox}
            className={`rounded-lg px-4 py-2 text-xs font-semibold transition-colors ${
              sandboxRecording
                ? "bg-rose-500 hover:bg-rose-400 text-white"
                : "bg-sky-500 hover:bg-sky-400 text-slate-950"
            }`}
          >
            {sandboxLoading
              ? t.sandboxProcessing
              : sandboxRecording
              ? t.sandboxStop
              : t.sandboxStart}
          </button>
        </div>

        <textarea
          rows={3}
          readOnly
          value={sandboxText}
          placeholder={t.sandboxPlaceholder}
          className="w-full rounded-lg border border-slate-700 bg-slate-950 p-3 text-sm text-slate-100 focus:outline-none"
        />

        {sandboxStats && (
          <p className="text-xs text-slate-400">
            {t.statsAudio} {(sandboxStats.audio_duration_ms / 1000).toFixed(2)} {t.statsSec} ·
            VAD {sandboxStats.vad_ms} {t.statsMs} · {t.statsFeatures}{" "}
            {sandboxStats.features_ms} {t.statsMs} · {t.statsInfer} {sandboxStats.infer_ms}{" "}
            {t.statsMs} · {t.statsTotal} {sandboxStats.processing_ms} {t.statsMs} (
            {sandboxStats.rtf > 0 ? `${(1 / sandboxStats.rtf).toFixed(1)}x` : "—"})
          </p>
        )}
        {sandboxError && <p className="text-xs text-rose-400">{sandboxError}</p>}

        <p className="rounded-lg border border-slate-800 bg-slate-950/70 px-3 py-2 text-xs text-slate-300">
          <span className="font-medium text-sky-300">{t.longTextTipTitle}</span>{" "}
          {t.longTextTipBody}
        </p>
      </div>

      {/* 2. Offline Feature Guide */}
      <div className="rounded-xl border border-slate-800 bg-slate-900/60 p-4 space-y-3">
        <h2 className="text-sm font-semibold text-slate-100">{t.guideTitle}</h2>
        <div className="grid grid-cols-1 md:grid-cols-2 gap-2.5">
          {t.guideItems.map((item) => (
            <div
              key={item.title}
              className="rounded-lg border border-slate-800 bg-slate-950/70 p-3 space-y-1"
            >
              <p className="text-xs font-semibold text-sky-300">{item.title}</p>
              <p className="text-xs text-slate-300 leading-relaxed">{item.body}</p>
            </div>
          ))}
        </div>
      </div>

      {/* 3. Context-aware OS Guide */}
      <div className="rounded-xl border border-slate-800 bg-slate-900/60 p-4 space-y-2">
        <h2 className="text-sm font-semibold text-slate-100">
          {t.osGuideTitle} (
          {diagnostics ? `${diagnostics.os} · ${diagnostics.display_server}` : "…"})
        </h2>
        {diagnostics?.os === "linux" && (
          <ul className="list-disc list-inside text-xs text-slate-300 space-y-1">
            <li>{t.linuxX11}</li>
            <li>{t.linuxWaylandHotkey}</li>
            <li>{t.linuxWaylandPaste}</li>
            <li>{t.linuxPrivacy}</li>
          </ul>
        )}
        {diagnostics?.os === "macos" && (
          <p className="text-xs text-slate-300">{t.macosGuide}</p>
        )}
        {diagnostics?.os === "windows" && (
          <p className="text-xs text-slate-300">{t.windowsGuide}</p>
        )}
      </div>

      {/* 3. Self Diagnostics */}
      <div className="rounded-xl border border-slate-800 bg-slate-900/60 p-4 space-y-3">
        <div className="flex items-center justify-between">
          <h2 className="text-sm font-semibold text-slate-100">{t.diagnosticsTitle}</h2>
          <button
            type="button"
            onClick={loadDiagnostics}
            className="text-xs text-sky-400 hover:text-sky-300"
          >
            {t.recheckBtn}
          </button>
        </div>

        <div className="space-y-2">
          {diagnostics?.checks.map((chk) => (
            <div
              key={chk.id}
              className="flex items-center justify-between gap-3 rounded-lg border border-slate-800 bg-slate-950/70 px-3 py-2"
            >
              <div>
                <p className="text-xs font-medium text-slate-200">{chk.label}</p>
                <p className="text-xs text-slate-400">{chk.detail}</p>
              </div>
              <span
                className={`rounded-full border px-2.5 py-0.5 text-[11px] font-medium uppercase ${statusBadge(
                  chk.status
                )}`}
              >
                {chk.status}
              </span>
            </div>
          ))}
        </div>
      </div>

      {/* 4. Privacy audit, safe report, and licenses */}
      <div className="rounded-xl border border-slate-800 bg-slate-900/60 p-4 space-y-3">
        <h2 className="text-sm font-semibold text-slate-100">{t.privacyTitle}</h2>
        <p className="text-xs text-slate-300">{t.privacyAuditBody}</p>

        <div className="flex flex-wrap gap-2">
          <button
            type="button"
            onClick={copyReport}
            disabled={!diagnostics}
            className="rounded-lg border border-slate-700 bg-slate-950 hover:border-sky-400 px-3 py-1.5 text-xs text-slate-200"
          >
            {t.copyReportBtn}
          </button>
          <button
            type="button"
            onClick={handleToggleLicenses}
            className="rounded-lg border border-slate-700 bg-slate-950 hover:border-sky-400 px-3 py-1.5 text-xs text-slate-200"
          >
            {showLicenses ? t.hideLicenses : t.showLicenses}
          </button>
        </div>

        {copiedNotice && <p className="text-xs text-emerald-400">{copiedNotice}</p>}

        {showLicenses && (
          <pre className="max-h-60 overflow-auto rounded-lg border border-slate-800 bg-slate-950 p-3 text-[11px] text-slate-300 whitespace-pre-wrap">
            {licenses}
          </pre>
        )}
      </div>
    </section>
  );
}
