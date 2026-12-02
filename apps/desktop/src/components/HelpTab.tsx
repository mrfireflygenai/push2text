import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { AppSettings, DiagnosticsReport, TranscriptionResultDto } from "../types";

interface HelpTabProps {
  settings: AppSettings;
  onCopyText: (text: string) => void;
}

export function HelpTab({ settings, onCopyText }: HelpTabProps) {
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
  }, []);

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
    setCopiedNotice("Безопасный отчёт скопирован (без текста диктовок и личных путей)");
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
            <h2 className="text-sm font-semibold text-slate-100">
              Быстрый старт и тестовая песочница
            </h2>
            <p className="text-xs text-slate-400">
              Текущий хоткей:{" "}
              <code className="rounded bg-slate-950 px-1.5 py-0.5 text-sky-300">
                {settings.shortcut}
              </code>{" "}
              · режим:{" "}
              <span className="text-slate-200">
                {settings.mode === "toggle"
                  ? "Toggle (нажал старт / нажал стоп)"
                  : "Push-to-Talk (удержание)"}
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
              ? "Распознавание…"
              : sandboxRecording
              ? "Остановить и распознать"
              : "Надиктуйте пробную фразу"}
          </button>
        </div>

        <textarea
          rows={3}
          readOnly
          value={sandboxText}
          placeholder="Здесь появится текст тестовой диктовки без вставки в сторонние окна…"
          className="w-full rounded-lg border border-slate-700 bg-slate-950 p-3 text-sm text-slate-100 focus:outline-none"
        />

        {sandboxStats && (
          <p className="text-xs text-slate-400">
            Аудио: {(sandboxStats.audio_duration_ms / 1000).toFixed(2)} с · VAD{" "}
            {sandboxStats.vad_ms} мс · Фичи {sandboxStats.features_ms} мс · Инференс{" "}
            {sandboxStats.infer_ms} мс · Итого {sandboxStats.processing_ms} мс (
            {sandboxStats.rtf > 0 ? `${(1 / sandboxStats.rtf).toFixed(1)}x` : "—"})
          </p>
        )}
        {sandboxError && <p className="text-xs text-rose-400">{sandboxError}</p>}

        <p className="rounded-lg border border-slate-800 bg-slate-950/70 px-3 py-2 text-xs text-slate-300">
          <span className="font-medium text-sky-300">Совет по длинным текстам:</span> для
          максимальной точности пунктуации и минимальной задержки рекомендуем диктовать фрагментами
          не длиннее 1–2 минут (оптимально по 1–3 предложения за раз).
        </p>
      </div>

      {/* 2. Context-aware OS Guide */}
      <div className="rounded-xl border border-slate-800 bg-slate-900/60 p-4 space-y-2">
        <h2 className="text-sm font-semibold text-slate-100">
          Настройка вашей ОС ({diagnostics ? `${diagnostics.os} · ${diagnostics.display_server}` : "…"})
        </h2>
        {diagnostics?.os === "linux" && (
          <ul className="list-disc list-inside text-xs text-slate-300 space-y-1">
            <li>
              На <strong>X11</strong> глобальные хоткеи и авто-вставка (<code>Ctrl+V</code>, в
              терминалах автоматически <code>Ctrl+Shift+V</code>) работают без дополнительных
              разрешений.
            </li>
            <li>
              На <strong>Wayland</strong> назначьте системный глобальный хоткей в настройках
              композитора (GNOME / KDE / Sway / Hyprland) на команду{" "}
              <code>push2text-desktop --toggle</code> (передача сигнала через локальный Unix-сокет{" "}
              <code>$XDG_RUNTIME_DIR/push2text.sock</code>, без сети).
            </li>
            <li>
              Для автовставки на <strong>Wayland</strong> установите пакеты{" "}
              <code>wl-clipboard</code> (<code>wl-copy</code> / <code>wl-paste</code>) и{" "}
              <code>ydotool</code> (или <code>wtype</code>).
            </li>
            <li>
              Скрытая история и настройки хранятся локально с правами <code>0600</code> (только
              владелец).
            </li>
          </ul>
        )}
        {diagnostics?.os === "macos" && (
          <p className="text-xs text-slate-300">
            Разрешите доступ к Микрофону и Универсальному доступу (Accessibility) в Системных
            настройках macOS для вставки текста.
          </p>
        )}
        {diagnostics?.os === "windows" && (
          <p className="text-xs text-slate-300">
            Проверьте в параметрах конфиденциальности Windows, что приложениям разрешён доступ к
            микрофону.
          </p>
        )}
      </div>

      {/* 3. Self Diagnostics */}
      <div className="rounded-xl border border-slate-800 bg-slate-900/60 p-4 space-y-3">
        <div className="flex items-center justify-between">
          <h2 className="text-sm font-semibold text-slate-100">Самодиагностика (Health Check)</h2>
          <button
            type="button"
            onClick={loadDiagnostics}
            className="text-xs text-sky-400 hover:text-sky-300"
          >
            Перепроверить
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
        <h2 className="text-sm font-semibold text-slate-100">
          Проверка приватности и лицензии
        </h2>
        <p className="text-xs text-slate-300">
          Независимая проверка нулевого трафика на Linux:{" "}
          <code className="rounded bg-slate-950 px-1.5 py-0.5 text-emerald-300">
            strace -f -e trace=network push2text-desktop
          </code>{" "}
          — ни одного исходящего соединения.
        </p>

        <div className="flex flex-wrap gap-2">
          <button
            type="button"
            onClick={copyReport}
            disabled={!diagnostics}
            className="rounded-lg border border-slate-700 bg-slate-950 hover:border-sky-400 px-3 py-1.5 text-xs text-slate-200"
          >
            Скопировать диагностический отчёт
          </button>
          <button
            type="button"
            onClick={handleToggleLicenses}
            className="rounded-lg border border-slate-700 bg-slate-950 hover:border-sky-400 px-3 py-1.5 text-xs text-slate-200"
          >
            {showLicenses ? "Скрыть лицензии" : "Показать THIRD_PARTY_LICENSES.txt"}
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
