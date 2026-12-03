import { TRANSLATIONS, type UiLang } from "../i18n";
import type { AppSettings, AudioDeviceDto } from "../types";

interface SettingsTabProps {
  lang: UiLang;
  settings: AppSettings;
  devices: AudioDeviceDto[];
  saving: boolean;
  statusMsg: string | null;
  errorMsg: string | null;
  onChange: (next: AppSettings) => void;
  onSave: () => void;
  onRefreshDevices: () => void;
}

const SHORTCUT_PRESETS = ["RightAlt", "F9", "F8", "Pause", "Ctrl+Space", "Ctrl+Shift+Space"];

function SelectChevron() {
  return (
    <svg
      aria-hidden="true"
      viewBox="0 0 20 20"
      fill="currentColor"
      className="pointer-events-none absolute right-2.5 top-1/2 h-4 w-4 -translate-y-1/2 text-slate-400"
    >
      <path
        fillRule="evenodd"
        d="M5.23 7.21a.75.75 0 011.06.02L10 11.168l3.71-3.938a.75.75 0 111.08 1.04l-4.25 4.5a.75.75 0 01-1.08 0l-4.25-4.5a.75.75 0 01.02-1.06z"
        clipRule="evenodd"
      />
    </svg>
  );
}

export function SettingsTab({
  lang,
  settings,
  devices,
  saving,
  statusMsg,
  errorMsg,
  onChange,
  onSave,
  onRefreshDevices,
}: SettingsTabProps) {
  const t = TRANSLATIONS[lang].settings;
  const defaultDevice = devices.find((d) => d.is_default);

  return (
    <section className="space-y-6">
      <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
        <div className="rounded-xl border border-slate-800 bg-slate-900/60 p-4 space-y-3">
          <h2 className="text-sm font-semibold text-slate-100">{t.controlsTitle}</h2>

          <label className="block space-y-1">
            <span className="text-xs text-slate-400">{t.shortcutLabel}</span>
            <input
              type="text"
              value={settings.shortcut}
              onChange={(e) => onChange({ ...settings, shortcut: e.target.value })}
              placeholder={t.shortcutPlaceholder}
              className="w-full rounded-lg border border-slate-700 bg-slate-950 px-3 py-2 text-sm text-slate-100 focus:border-sky-400 focus:outline-none"
            />
          </label>

          <div className="flex flex-wrap gap-1.5">
            {SHORTCUT_PRESETS.map((preset) => (
              <button
                key={preset}
                type="button"
                onClick={() => onChange({ ...settings, shortcut: preset })}
                className={`rounded-md px-2 py-1 text-xs border transition-colors ${
                  settings.shortcut === preset
                    ? "border-sky-400 bg-sky-500/20 text-sky-200"
                    : "border-slate-700 bg-slate-950 text-slate-300 hover:border-slate-500"
                }`}
              >
                {preset}
              </button>
            ))}
          </div>

          <label className="block space-y-1 pt-1">
            <span className="text-xs text-slate-400">{t.triggerModeLabel}</span>
            <div className="relative">
              <select
                value={settings.mode}
                onChange={(e) => onChange({ ...settings, mode: e.target.value })}
                className="w-full appearance-none rounded-lg border border-slate-700 bg-slate-950 px-3 py-2 pr-9 text-sm text-slate-100 focus:border-sky-400 focus:outline-none"
              >
                <option value="push_to_talk" className="bg-slate-950 text-slate-100">
                  {t.modePtt}
                </option>
                <option value="toggle" className="bg-slate-950 text-slate-100">
                  {t.modeToggle}
                </option>
              </select>
              <SelectChevron />
            </div>
          </label>
        </div>

        <div className="rounded-xl border border-slate-800 bg-slate-900/60 p-4 space-y-3">
          <div className="flex items-center justify-between">
            <h2 className="text-sm font-semibold text-slate-100">{t.audioCpuTitle}</h2>
            <button
              type="button"
              onClick={onRefreshDevices}
              className="text-xs text-sky-400 hover:text-sky-300"
            >
              {t.refreshDevices}
            </button>
          </div>

          <label className="block space-y-1">
            <span className="text-xs text-slate-400">{t.microphoneLabel}</span>
            <div className="relative">
              <select
                value={settings.device_id}
                onChange={(e) => onChange({ ...settings, device_id: e.target.value })}
                className="w-full appearance-none rounded-lg border border-slate-700 bg-slate-950 px-3 py-2 pr-9 text-sm text-slate-100 focus:border-sky-400 focus:outline-none"
              >
                <option value="default" className="bg-slate-950 text-slate-100">
                  {defaultDevice
                    ? `${t.systemDefault} — ${defaultDevice.name}`
                    : t.systemDefault}
                </option>
                {devices.map((dev) => (
                  <option
                    key={dev.id}
                    value={dev.id}
                    className="bg-slate-950 text-slate-100"
                  >
                    {dev.name} {dev.is_default ? t.defaultSuffix : ""}
                  </option>
                ))}
              </select>
              <SelectChevron />
            </div>
          </label>

          <label className="block space-y-1">
            <span className="text-xs text-slate-400">{t.cpuThreadsLabel}</span>
            <input
              type="number"
              min={0}
              max={64}
              value={settings.intra_op_threads}
              onChange={(e) =>
                onChange({
                  ...settings,
                  intra_op_threads: Math.max(0, Number(e.target.value) || 0),
                })
              }
              className="w-full rounded-lg border border-slate-700 bg-slate-950 px-3 py-2 text-sm text-slate-100 focus:border-sky-400 focus:outline-none"
            />
          </label>
        </div>
      </div>

      <div className="rounded-xl border border-slate-800 bg-slate-900/60 p-4 space-y-3">
        <h2 className="text-sm font-semibold text-slate-100">{t.behaviorTitle}</h2>

        <label className="block space-y-1 max-w-xs">
          <span className="text-xs text-slate-400">{t.languageLabel}</span>
          <div className="relative">
            <select
              value={settings.language}
              onChange={(e) => onChange({ ...settings, language: e.target.value })}
              className="w-full appearance-none rounded-lg border border-slate-700 bg-slate-950 px-3 py-2 pr-9 text-sm text-slate-100 focus:border-sky-400 focus:outline-none"
            >
              <option value="auto" className="bg-slate-950 text-slate-100">
                {t.langAuto}
              </option>
              <option value="ru" className="bg-slate-950 text-slate-100">
                {t.langRu}
              </option>
              <option value="en" className="bg-slate-950 text-slate-100">
                {t.langEn}
              </option>
            </select>
            <SelectChevron />
          </div>
        </label>

        <div className="grid grid-cols-1 sm:grid-cols-2 gap-3 text-sm pt-1">
          <label className="flex items-start gap-2.5 cursor-pointer sm:col-span-2">
            <input
              type="checkbox"
              checked={settings.restore_clipboard}
              onChange={(e) => onChange({ ...settings, restore_clipboard: e.target.checked })}
              className="mt-1 rounded border-slate-600 bg-slate-950"
            />
            <span>
              {t.restoreClipboard}{" "}
              <span className="text-xs text-slate-400">{t.restoreClipboardHint}</span>
            </span>
          </label>

          <label className="flex items-center gap-2.5 cursor-pointer">
            <input
              type="checkbox"
              checked={settings.copy_only}
              onChange={(e) => onChange({ ...settings, copy_only: e.target.checked })}
              className="rounded border-slate-600 bg-slate-950"
            />
            <span>{t.copyOnly}</span>
          </label>

          <label className="flex items-center gap-2.5 cursor-pointer">
            <input
              type="checkbox"
              checked={settings.play_sounds}
              onChange={(e) => onChange({ ...settings, play_sounds: e.target.checked })}
              className="rounded border-slate-600 bg-slate-950"
            />
            <span>{t.playSounds}</span>
          </label>

          <label className="flex items-center gap-2.5 cursor-pointer">
            <input
              type="checkbox"
              checked={settings.autostart}
              onChange={(e) => onChange({ ...settings, autostart: e.target.checked })}
              className="rounded border-slate-600 bg-slate-950"
            />
            <span>{t.autostart}</span>
          </label>

          <label className="flex items-start gap-2.5 cursor-pointer sm:col-span-2">
            <input
              type="checkbox"
              checked={settings.hide_from_taskbar}
              onChange={(e) => onChange({ ...settings, hide_from_taskbar: e.target.checked })}
              className="mt-1 rounded border-slate-600 bg-slate-950"
            />
            <span>
              {t.hideFromTaskbar}{" "}
              <span className="text-xs text-slate-400">{t.hideFromTaskbarHint}</span>
            </span>
          </label>

          <label className="flex items-center gap-2.5 cursor-pointer sm:col-span-2">
            <input
              type="checkbox"
              checked={settings.append_trailing_space}
              onChange={(e) =>
                onChange({ ...settings, append_trailing_space: e.target.checked })
              }
              className="rounded border-slate-600 bg-slate-950"
            />
            <span>
              {t.appendTrailingSpace}{" "}
              <span className="text-xs text-slate-400">{t.appendTrailingSpaceHint}</span>
            </span>
          </label>

          <label className="flex items-center gap-2.5 cursor-pointer sm:col-span-2">
            <input
              type="checkbox"
              checked={settings.allow_multiline}
              onChange={(e) => onChange({ ...settings, allow_multiline: e.target.checked })}
              className="rounded border-slate-600 bg-slate-950"
            />
            <span className="text-slate-300">
              {t.allowMultiline}{" "}
              <span className="text-xs text-amber-400">{t.allowMultilineHint}</span>
            </span>
          </label>
        </div>
      </div>

      <div className="rounded-xl border border-slate-800 bg-slate-900/60 p-4 space-y-3">
        <h2 className="text-sm font-semibold text-slate-100">{t.modelsTitle}</h2>
        <div className="space-y-2.5">
          <label className="block space-y-1">
            <span className="text-xs text-slate-400">{t.modelDirLabel}</span>
            <input
              type="text"
              value={settings.model_dir}
              onChange={(e) => onChange({ ...settings, model_dir: e.target.value })}
              placeholder="/path/to/gigaam-v4-onnx"
              className="w-full rounded-lg border border-slate-700 bg-slate-950 px-3 py-2 text-xs font-mono text-slate-100 focus:border-sky-400 focus:outline-none"
            />
          </label>

          <label className="block space-y-1">
            <span className="text-xs text-slate-400">{t.vadPathLabel}</span>
            <input
              type="text"
              value={settings.vad_model_path}
              onChange={(e) => onChange({ ...settings, vad_model_path: e.target.value })}
              placeholder="/path/to/silero_vad.onnx"
              className="w-full rounded-lg border border-slate-700 bg-slate-950 px-3 py-2 text-xs font-mono text-slate-100 focus:border-sky-400 focus:outline-none"
            />
          </label>

          <label className="block space-y-1">
            <span className="text-xs text-slate-400">{t.ortPathLabel}</span>
            <input
              type="text"
              value={settings.ort_dylib_path}
              onChange={(e) => onChange({ ...settings, ort_dylib_path: e.target.value })}
              placeholder={t.ortPlaceholder}
              className="w-full rounded-lg border border-slate-700 bg-slate-950 px-3 py-2 text-xs font-mono text-slate-100 focus:border-sky-400 focus:outline-none"
            />
          </label>
        </div>
      </div>

      <div className="flex items-center justify-between gap-4">
        <div className="text-xs">
          {errorMsg && <span className="text-rose-400">{errorMsg}</span>}
          {!errorMsg && statusMsg && <span className="text-emerald-400">{statusMsg}</span>}
        </div>
        <button
          type="button"
          disabled={saving}
          onClick={onSave}
          className="rounded-lg bg-sky-500 hover:bg-sky-400 disabled:opacity-50 px-4 py-2 text-sm font-medium text-slate-950 transition-colors"
        >
          {saving ? t.saving : t.saveBtn}
        </button>
      </div>
    </section>
  );
}
