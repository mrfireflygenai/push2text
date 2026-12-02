import { useState } from "react";
import type { ReplacementRuleDto } from "../types";

interface ReplacementsTabProps {
  rules: ReplacementRuleDto[];
  onSaveRules: (nextRules: ReplacementRuleDto[]) => void;
}

export function ReplacementsTab({ rules, onSaveRules }: ReplacementsTabProps) {
  const [pattern, setPattern] = useState("");
  const [replacement, setReplacement] = useState("");
  const [caseSensitive, setCaseSensitive] = useState(false);

  const handleAdd = () => {
    if (!pattern.trim()) return;
    const next = [
      ...rules,
      {
        pattern: pattern.trim(),
        replacement,
        case_sensitive: caseSensitive,
      },
    ];
    onSaveRules(next);
    setPattern("");
    setReplacement("");
    setCaseSensitive(false);
  };

  const handleRemove = (index: number) => {
    onSaveRules(rules.filter((_, i) => i !== index));
  };

  return (
    <section className="space-y-4">
      <div className="rounded-xl border border-slate-800 bg-slate-900/60 p-4 space-y-3">
        <h2 className="text-sm font-semibold text-slate-100">Добавить правило автозамены</h2>
        <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
          <input
            type="text"
            value={pattern}
            onChange={(e) => setPattern(e.target.value)}
            placeholder="Распознано (например: гигаам)"
            className="rounded-lg border border-slate-700 bg-slate-950 px-3 py-2 text-sm text-slate-100 focus:border-sky-400 focus:outline-none"
          />
          <input
            type="text"
            value={replacement}
            onChange={(e) => setReplacement(e.target.value)}
            placeholder="Заменить на (например: GigaAM)"
            className="rounded-lg border border-slate-700 bg-slate-950 px-3 py-2 text-sm text-slate-100 focus:border-sky-400 focus:outline-none"
          />
        </div>
        <div className="flex items-center justify-between gap-4">
          <label className="flex items-center gap-2 text-xs text-slate-300 cursor-pointer">
            <input
              type="checkbox"
              checked={caseSensitive}
              onChange={(e) => setCaseSensitive(e.target.checked)}
              className="rounded border-slate-600 bg-slate-950"
            />
            <span>Учитывать регистр</span>
          </label>
          <button
            type="button"
            onClick={handleAdd}
            disabled={!pattern.trim()}
            className="rounded-lg bg-sky-500 hover:bg-sky-400 disabled:opacity-40 px-4 py-1.5 text-sm font-medium text-slate-950"
          >
            Добавить
          </button>
        </div>
      </div>

      {rules.length === 0 ? (
        <div className="rounded-xl border border-dashed border-slate-800 p-8 text-center text-sm text-slate-500">
          Правила автозамены не заданы.
        </div>
      ) : (
        <div className="space-y-2">
          {rules.map((rule, idx) => (
            <div
              key={`${rule.pattern}-${idx}`}
              className="rounded-xl border border-slate-800 bg-slate-900/60 px-4 py-3 flex items-center justify-between gap-4"
            >
              <div className="text-sm flex items-center gap-2 min-w-0">
                <code className="rounded bg-slate-950 px-2 py-0.5 text-sky-300">
                  {rule.pattern}
                </code>
                <span className="text-slate-500">→</span>
                <code className="rounded bg-slate-950 px-2 py-0.5 text-emerald-300">
                  {rule.replacement}
                </code>
                <span className="text-xs text-slate-500">
                  {rule.case_sensitive ? "(точн. регистр)" : "(без регистра)"}
                </span>
              </div>
              <button
                type="button"
                onClick={() => handleRemove(idx)}
                className="text-xs text-rose-400 hover:text-rose-300"
              >
                Удалить
              </button>
            </div>
          ))}
        </div>
      )}
    </section>
  );
}
