import type { AppSettings, AudioDeviceDto } from "../types";

interface SettingsTabProps {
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

export function SettingsTab({
  settings,
  devices,
  saving,
  statusMsg,
  errorMsg,
  onChange,
  onSave,
  onRefreshDevices,
}: SettingsTabProps) {
  const defaultDevice = devices.find((d) => d.is_default);

  return (
    <section className="space-y-6">
      <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
        <div className="rounded-xl border border-slate-800 bg-slate-900/60 p-4 space-y-3">
          <h2 className="text-sm font-semibold text-slate-100">Управление диктовкой</h2>

          <label className="block space-y-1">
            <span className="text-xs text-slate-400">Горячая клавиша (комбинация)</span>
            <input
              type="text"
              value={settings.shortcut}
              onChange={(e) => onChange({ ...settings, shortcut: e.target.value })}
              placeholder="RightAlt или Ctrl+Space"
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
            <span className="text-xs text-slate-400">Режим триггера</span>
            <div className="relative">
              <select
                value={settings.mode}
                onChange={(e) => onChange({ ...settings, mode: e.target.value })}
                className="w-full appearance-none rounded-lg border border-slate-700 bg-slate-950 px-3 py-2 pr-9 text-sm text-slate-100 focus:border-sky-400 focus:outline-none"
              >
                <option value="push_to_talk" className="bg-slate-950 text-slate-100">
                  Push-to-Talk (удерживать клавишу)
                </option>
                <option value="toggle" className="bg-slate-950 text-slate-100">
                  Toggle (нажал — старт, нажал — стоп)
                </option>
              </select>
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
            </div>
          </label>
        </div>

        <div className="rounded-xl border border-slate-800 bg-slate-900/60 p-4 space-y-3">
          <div className="flex items-center justify-between">
            <h2 className="text-sm font-semibold text-slate-100">Аудио и процессор</h2>
            <button
              type="button"
              onClick={onRefreshDevices}
              className="text-xs text-sky-400 hover:text-sky-300"
            >
              Обновить список
            </button>
          </div>

          <label className="block space-y-1">
            <span className="text-xs text-slate-400">Микрофон</span>
            <div className="relative">
              <select
                value={settings.device_id}
                onChange={(e) => onChange({ ...settings, device_id: e.target.value })}
                className="w-full appearance-none rounded-lg border border-slate-700 bg-slate-950 px-3 py-2 pr-9 text-sm text-slate-100 focus:border-sky-400 focus:outline-none"
              >
                <option value="default" className="bg-slate-950 text-slate-100">
                  {defaultDevice
                    ? `По умолчанию в системе — ${defaultDevice.name}`
                    : "По умолчанию в системе"}
                </option>
                {devices.map((dev) => (
                  <option
                    key={dev.id}
                    value={dev.id}
                    className="bg-slate-950 text-slate-100"
                  >
                    {dev.name} {dev.is_default ? "(по умолчанию)" : ""}
                  </option>
                ))}
              </select>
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
            </div>
          </label>

          <label className="block space-y-1">
            <span className="text-xs text-slate-400">Потоки CPU (0 = автоматически)</span>
            <input
              type="number"
              min={0}
              max={64}
              value={settings.intra_op_threads}
              onChange={(e) =>
                onChange({ ...settings, intra_op_threads: Math.max(0, Number(e.target.value) || 0) })
              }
              className="w-full rounded-lg border border-slate-700 bg-slate-950 px-3 py-2 text-sm text-slate-100 focus:border-sky-400 focus:outline-none"
            />
          </label>
        </div>
      </div>

      <div className="rounded-xl border border-slate-800 bg-slate-900/60 p-4 space-y-3">
        <h2 className="text-sm font-semibold text-slate-100">Вставка текста и поведение</h2>
        <div className="grid grid-cols-1 sm:grid-cols-2 gap-3 text-sm">
          <label className="flex items-center gap-2.5 cursor-pointer">
            <input
              type="checkbox"
              checked={settings.restore_clipboard}
              onChange={(e) => onChange({ ...settings, restore_clipboard: e.target.checked })}
              className="rounded border-slate-600 bg-slate-950"
            />
            <span>Восстанавливать буфер обмена после вставки</span>
          </label>

          <label className="flex items-center gap-2.5 cursor-pointer">
            <input
              type="checkbox"
              checked={settings.copy_only}
              onChange={(e) => onChange({ ...settings, copy_only: e.target.checked })}
              className="rounded border-slate-600 bg-slate-950"
            />
            <span>Только копировать (без Ctrl+V)</span>
          </label>

          <label className="flex items-center gap-2.5 cursor-pointer">
            <input
              type="checkbox"
              checked={settings.play_sounds}
              onChange={(e) => onChange({ ...settings, play_sounds: e.target.checked })}
              className="rounded border-slate-600 bg-slate-950"
            />
            <span>Звуковые сигналы старт / стоп</span>
          </label>

          <label className="flex items-center gap-2.5 cursor-pointer">
            <input
              type="checkbox"
              checked={settings.autostart}
              onChange={(e) => onChange({ ...settings, autostart: e.target.checked })}
              className="rounded border-slate-600 bg-slate-950"
            />
            <span>Запускать вместе с системой</span>
          </label>

          <label className="flex items-center gap-2.5 cursor-pointer sm:col-span-2">
            <input
              type="checkbox"
              checked={settings.append_trailing_space}
              onChange={(e) => onChange({ ...settings, append_trailing_space: e.target.checked })}
              className="rounded border-slate-600 bg-slate-950"
            />
            <span>
              Добавлять пробел в конце фразы{" "}
              <span className="text-xs text-slate-400">
                (в терминалах и при «Только копировать» не добавляется)
              </span>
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
              Разрешить переносы строк (\n) при вставке{" "}
              <span className="text-xs text-amber-400">
                (включите осторожно: в терминале \n запускает команду)
              </span>
            </span>
          </label>
        </div>
      </div>

      <div className="rounded-xl border border-slate-800 bg-slate-900/60 p-4 space-y-3">
        <h2 className="text-sm font-semibold text-slate-100">Локальные файлы моделей (100% офлайн)</h2>
        <div className="space-y-2.5">
          <label className="block space-y-1">
            <span className="text-xs text-slate-400">
              Папка модели GigaAM-v4 (должна содержать model.onnx, model.weights, vocab.txt)
            </span>
            <input
              type="text"
              value={settings.model_dir}
              onChange={(e) => onChange({ ...settings, model_dir: e.target.value })}
              placeholder="/path/to/gigaam-v4-onnx"
              className="w-full rounded-lg border border-slate-700 bg-slate-950 px-3 py-2 text-xs font-mono text-slate-100 focus:border-sky-400 focus:outline-none"
            />
          </label>

          <label className="block space-y-1">
            <span className="text-xs text-slate-400">Файл Silero VAD (silero_vad.onnx, опционально)</span>
            <input
              type="text"
              value={settings.vad_model_path}
              onChange={(e) => onChange({ ...settings, vad_model_path: e.target.value })}
              placeholder="/path/to/silero_vad.onnx"
              className="w-full rounded-lg border border-slate-700 bg-slate-950 px-3 py-2 text-xs font-mono text-slate-100 focus:border-sky-400 focus:outline-none"
            />
          </label>

          <label className="block space-y-1">
            <span className="text-xs text-slate-400">
              Библиотека ONNX Runtime (libonnxruntime.so, если не рядом с бинарником)
            </span>
            <input
              type="text"
              value={settings.ort_dylib_path}
              onChange={(e) => onChange({ ...settings, ort_dylib_path: e.target.value })}
              placeholder="Оставьте пустым для автопоиска или укажите путь к libonnxruntime.so"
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
          {saving ? "Сохранение…" : "Сохранить и применить"}
        </button>
      </div>
    </section>
  );
}
