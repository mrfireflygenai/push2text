import { useState } from "react";

type TabId = "settings" | "history" | "replacements" | "help";

const TABS: { id: TabId; label: string }[] = [
  { id: "settings", label: "Настройки" },
  { id: "history", label: "История" },
  { id: "replacements", label: "Автозамены" },
  { id: "help", label: "Помощь и диагностика" },
];

export default function App() {
  const [activeTab, setActiveTab] = useState<TabId>("settings");

  return (
    <div className="min-h-screen bg-slate-950 text-slate-100 flex flex-col">
      <header className="border-b border-slate-800 px-6 py-4 flex items-center justify-between">
        <div>
          <h1 className="text-lg font-semibold tracking-tight">Push2Text</h1>
          <p className="text-xs text-slate-400">
            100% офлайн-диктовка · GigaAM-v4 (CPU) · Ноль сетевых запросов
          </p>
        </div>
        <span className="rounded-full bg-emerald-500/15 border border-emerald-500/30 px-3 py-1 text-xs font-medium text-emerald-300">
          Сетевая изоляция активна
        </span>
      </header>

      <nav className="border-b border-slate-800 px-6 flex gap-2">
        {TABS.map((tab) => {
          const isActive = activeTab === tab.id;
          return (
            <button
              key={tab.id}
              type="button"
              onClick={() => setActiveTab(tab.id)}
              className={`px-3 py-2.5 text-sm font-medium border-b-2 transition-colors ${
                isActive
                  ? "border-sky-400 text-sky-300"
                  : "border-transparent text-slate-400 hover:text-slate-200"
              }`}
            >
              {tab.label}
            </button>
          );
        })}
      </nav>

      <main className="flex-1 p-6 max-w-3xl w-full mx-auto">
        {activeTab === "settings" && (
          <section className="space-y-4">
            <h2 className="text-base font-medium">Основные параметры (каркас Фазы 0)</h2>
            <p className="text-sm text-slate-400">
              Здесь будут выбор микрофона, настройка Push-to-Talk / Toggle, потоки CPU и импорт локальной модели.
            </p>
          </section>
        )}

        {activeTab === "history" && (
          <section className="space-y-4">
            <h2 className="text-base font-medium">Локальная история диктовок</h2>
            <p className="text-sm text-slate-400">
              Хранится исключительно локально с правами 0600 (доступно только владельцу) с режимом «не сохранять».
            </p>
          </section>
        )}

        {activeTab === "replacements" && (
          <section className="space-y-4">
            <h2 className="text-base font-medium">Словарь автозамен</h2>
            <p className="text-sm text-slate-400">
              Правила замены терминов, аббревиатур и частых описок после распознавания.
            </p>
          </section>
        )}

        {activeTab === "help" && (
          <section className="space-y-4">
            <h2 className="text-base font-medium">Офлайн-помощь и самодиагностика</h2>
            <p className="text-sm text-slate-400">
              Встроенная проверка микрофона, SHA-256 моделей, инструкция под вашу ОС и безопасный диагностический отчёт.
            </p>
          </section>
        )}
      </main>
    </div>
  );
}
