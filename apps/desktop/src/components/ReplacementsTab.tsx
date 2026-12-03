import { useState } from "react";
import { TRANSLATIONS, type UiLang } from "../i18n";
import type { ReplacementRuleDto } from "../types";

interface ReplacementsTabProps {
  lang: UiLang;
  rules: ReplacementRuleDto[];
  onSaveRules: (nextRules: ReplacementRuleDto[]) => void;
}

export function ReplacementsTab({ lang, rules, onSaveRules }: ReplacementsTabProps) {
  const t = TRANSLATIONS[lang].replacements;
  const [pattern, setPattern] = useState("");
  const [replacement, setReplacement] = useState("");
  const [caseSensitive, setCaseSensitive] = useState(false);
  const [stripTrailingPeriod, setStripTrailingPeriod] = useState(false);

  const handleAdd = () => {
    if (!pattern.trim()) return;
    const next: ReplacementRuleDto[] = [
      ...rules,
      {
        pattern: pattern.trim(),
        replacement,
        case_sensitive: caseSensitive,
        strip_trailing_period: stripTrailingPeriod,
      },
    ];
    onSaveRules(next);
    setPattern("");
    setReplacement("");
    setCaseSensitive(false);
    setStripTrailingPeriod(false);
  };

  const handleRemove = (index: number) => {
    onSaveRules(rules.filter((_, i) => i !== index));
  };

  return (
    <section className="space-y-4">
      <div className="rounded-xl border border-slate-800 bg-slate-900/60 p-4 space-y-3">
        <h2 className="text-sm font-semibold text-slate-100">{t.addTitle}</h2>
        <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
          <input
            type="text"
            value={pattern}
            onChange={(e) => setPattern(e.target.value)}
            placeholder={t.patternPlaceholder}
            className="rounded-lg border border-slate-700 bg-slate-950 px-3 py-2 text-sm text-slate-100 focus:border-sky-400 focus:outline-none"
          />
          <input
            type="text"
            value={replacement}
            onChange={(e) => setReplacement(e.target.value)}
            placeholder={t.replacementPlaceholder}
            className="rounded-lg border border-slate-700 bg-slate-950 px-3 py-2 text-sm text-slate-100 focus:border-sky-400 focus:outline-none"
          />
        </div>
        <div className="flex flex-wrap items-center justify-between gap-4">
          <div className="flex flex-wrap items-center gap-4">
            <label className="flex items-center gap-2 text-xs text-slate-300 cursor-pointer">
              <input
                type="checkbox"
                checked={caseSensitive}
                onChange={(e) => setCaseSensitive(e.target.checked)}
                className="rounded border-slate-600 bg-slate-950"
              />
              <span>{t.caseSensitive}</span>
            </label>
            <label className="flex items-center gap-2 text-xs text-slate-300 cursor-pointer">
              <input
                type="checkbox"
                checked={stripTrailingPeriod}
                onChange={(e) => setStripTrailingPeriod(e.target.checked)}
                className="rounded border-slate-600 bg-slate-950"
              />
              <span>{t.stripPeriod}</span>
            </label>
          </div>
          <button
            type="button"
            onClick={handleAdd}
            disabled={!pattern.trim()}
            className="rounded-lg bg-sky-500 hover:bg-sky-400 disabled:opacity-40 px-4 py-1.5 text-sm font-medium text-slate-950"
          >
            {t.addBtn}
          </button>
        </div>
        <p className="text-xs text-slate-400">{t.wholePhraseTip}</p>
      </div>

      {rules.length === 0 ? (
        <div className="rounded-xl border border-dashed border-slate-800 p-8 text-center text-sm text-slate-500">
          {t.empty}
        </div>
      ) : (
        <div className="space-y-2">
          {rules.map((rule, idx) => (
            <div
              key={`${rule.pattern}-${idx}`}
              className="rounded-xl border border-slate-800 bg-slate-900/60 px-4 py-3 flex items-center justify-between gap-4"
            >
              <div className="text-sm flex flex-wrap items-center gap-2 min-w-0">
                <code className="rounded bg-slate-950 px-2 py-0.5 text-sky-300">
                  {rule.pattern}
                </code>
                <span className="text-slate-500">→</span>
                <code className="rounded bg-slate-950 px-2 py-0.5 text-emerald-300">
                  {rule.replacement}
                </code>
                <span className="text-xs text-slate-500">
                  {rule.case_sensitive ? t.exactCaseBadge : t.ignoreCaseBadge}
                </span>
                {rule.strip_trailing_period && (
                  <span className="rounded-full border border-sky-500/30 bg-sky-500/10 px-2 py-0.5 text-[11px] text-sky-300">
                    {t.stripPeriodBadge}
                  </span>
                )}
              </div>
              <button
                type="button"
                onClick={() => handleRemove(idx)}
                className="text-xs text-rose-400 hover:text-rose-300 shrink-0"
              >
                {t.deleteBtn}
              </button>
            </div>
          ))}
        </div>
      )}
    </section>
  );
}
