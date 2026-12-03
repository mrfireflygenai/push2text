import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type {
  AppSettings,
  AudioDeviceDto,
  HistoryEntry,
  ReplacementRuleDto,
} from "./types";
import { normalizeUiLang, TRANSLATIONS, type UiLang } from "./i18n";
import { SettingsTab } from "./components/SettingsTab";
import { HistoryTab } from "./components/HistoryTab";
import { ReplacementsTab } from "./components/ReplacementsTab";
import { HelpTab } from "./components/HelpTab";
import { AboutTab } from "./components/AboutTab";

type TabId = "settings" | "history" | "replacements" | "help" | "about";

const TAB_IDS: TabId[] = ["settings", "history", "replacements", "help", "about"];

export default function App() {
  const [activeTab, setActiveTab] = useState<TabId>("settings");
  const [resolvedLang, setResolvedLang] = useState<UiLang>("en");
  const [settings, setSettings] = useState<AppSettings | null>(null);
  const [devices, setDevices] = useState<AudioDeviceDto[]>([]);
  const [history, setHistory] = useState<HistoryEntry[]>([]);
  const [saving, setSaving] = useState(false);
  const [savedNotice, setSavedNotice] = useState(false);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const [liveError, setLiveError] = useState<string | null>(null);

  const lang: UiLang =
    settings?.language === "ru"
      ? "ru"
      : settings?.language === "en"
      ? "en"
      : resolvedLang;
  const t = TRANSLATIONS[lang].app;

  const loadAll = async () => {
    try {
      const [st, devs, hist, sysLang] = await Promise.all([
        invoke<AppSettings>("get_settings"),
        invoke<AudioDeviceDto[]>("list_audio_devices"),
        invoke<HistoryEntry[]>("get_history"),
        invoke<string>("get_resolved_language"),
      ]);
      setSettings(st);
      setDevices(devs);
      setHistory(hist);
      setResolvedLang(normalizeUiLang(sysLang));
    } catch (e) {
      setErrorMsg(String(e));
    }
  };

  useEffect(() => {
    void loadAll();
    const unlistenDictation = listen("dictation-completed", () => {
      setLiveError(null);
      void invoke<HistoryEntry[]>("get_history").then(setHistory);
    });
    const unlistenError = listen<string>("dictation-error", (ev) => {
      setLiveError(ev.payload);
    });
    const unlistenTab = listen<string>("open-tab", (ev) => {
      if (
        ev.payload === "settings" ||
        ev.payload === "history" ||
        ev.payload === "replacements" ||
        ev.payload === "help" ||
        ev.payload === "about"
      ) {
        setActiveTab(ev.payload);
      }
    });
    const unlistenLang = listen<string>("language-changed", (ev) => {
      setResolvedLang(normalizeUiLang(ev.payload));
    });
    return () => {
      void unlistenDictation.then((f) => f());
      void unlistenError.then((f) => f());
      void unlistenTab.then((f) => f());
      void unlistenLang.then((f) => f());
    };
  }, []);

  const persistSettings = async (next: AppSettings) => {
    setSaving(true);
    setErrorMsg(null);
    setSavedNotice(false);
    try {
      const saved = await invoke<AppSettings>("save_settings_cmd", { newSettings: next });
      setSettings(saved);
      setSavedNotice(true);
    } catch (e) {
      setErrorMsg(String(e));
    } finally {
      setSaving(false);
    }
  };

  const handleCopy = (text: string) => {
    void invoke("copy_text", { text });
  };

  const handleClearHistory = async () => {
    await invoke("clear_history");
    setHistory([]);
  };

  const handleToggleSaveHistory = (enabled: boolean) => {
    if (!settings) return;
    const next = { ...settings, save_history: enabled };
    setSettings(next);
    void persistSettings(next);
  };

  const handleSaveRules = (nextRules: ReplacementRuleDto[]) => {
    if (!settings) return;
    const next = { ...settings, replacements: nextRules };
    setSettings(next);
    void persistSettings(next);
  };

  const refreshDevices = async () => {
    try {
      const devs = await invoke<AudioDeviceDto[]>("list_audio_devices");
      setDevices(devs);
    } catch (e) {
      setErrorMsg(String(e));
    }
  };

  return (
    <div className="min-h-screen bg-slate-950 text-slate-100 flex flex-col">
      <header className="border-b border-slate-800 px-6 py-4 flex items-center justify-between gap-4">
        <div>
          <h1 className="text-lg font-semibold tracking-tight">Push2Text</h1>
          <p className="text-xs text-slate-400">{t.subtitle}</p>
        </div>
        <span className="rounded-full bg-emerald-500/15 border border-emerald-500/30 px-3 py-1 text-xs font-medium text-emerald-300">
          {t.networkIsolated}
        </span>
      </header>

      <nav className="border-b border-slate-800 px-6 flex gap-2 overflow-x-auto">
        {TAB_IDS.map((tabId) => {
          const isActive = activeTab === tabId;
          return (
            <button
              key={tabId}
              type="button"
              onClick={() => setActiveTab(tabId)}
              className={`px-3 py-2.5 text-sm font-medium border-b-2 transition-colors whitespace-nowrap ${
                isActive
                  ? "border-sky-400 text-sky-300"
                  : "border-transparent text-slate-400 hover:text-slate-200"
              }`}
            >
              {t.tabs[tabId]}
            </button>
          );
        })}
      </nav>

      <main className="flex-1 p-6 max-w-4xl w-full mx-auto space-y-4">
        {liveError && (
          <div className="rounded-xl border border-rose-500/40 bg-rose-500/10 px-4 py-3 flex items-center justify-between gap-3 text-xs text-rose-200">
            <span>{liveError}</span>
            <button
              type="button"
              onClick={() => setLiveError(null)}
              className="text-rose-300 hover:text-white shrink-0"
            >
              {t.close}
            </button>
          </div>
        )}
        {!settings ? (
          <div className="text-sm text-slate-400">{t.loadingSettings}</div>
        ) : (
          <>
            {activeTab === "settings" && (
              <SettingsTab
                lang={lang}
                settings={settings}
                devices={devices}
                saving={saving}
                statusMsg={savedNotice ? t.settingsSaved : null}
                errorMsg={errorMsg}
                onChange={(next) => {
                  setSavedNotice(false);
                  setSettings(next);
                }}
                onSave={() => void persistSettings(settings)}
                onRefreshDevices={() => void refreshDevices()}
              />
            )}
            {activeTab === "history" && (
              <HistoryTab
                lang={lang}
                entries={history}
                saveHistory={settings.save_history}
                onToggleSaveHistory={handleToggleSaveHistory}
                onCopy={handleCopy}
                onClear={() => void handleClearHistory()}
              />
            )}
            {activeTab === "replacements" && (
              <ReplacementsTab
                lang={lang}
                rules={settings.replacements}
                onSaveRules={handleSaveRules}
              />
            )}
            {activeTab === "help" && (
              <HelpTab lang={lang} settings={settings} onCopyText={handleCopy} />
            )}
            {activeTab === "about" && <AboutTab lang={lang} />}
          </>
        )}
      </main>
    </div>
  );
}
