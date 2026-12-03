import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { TRANSLATIONS, type UiLang } from "../i18n";
import type { ProjectLinksDto } from "../types";

interface AboutTabProps {
  lang: UiLang;
}

export function AboutTab({ lang }: AboutTabProps) {
  const t = TRANSLATIONS[lang].about;
  const [links, setLinks] = useState<ProjectLinksDto | null>(null);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  useEffect(() => {
    void invoke<ProjectLinksDto>("get_project_links")
      .then(setLinks)
      .catch((e) => setErrorMsg(String(e)));
  }, []);

  const openLink = async (linkId: string) => {
    setErrorMsg(null);
    try {
      await invoke("open_project_link", { linkId });
    } catch (e) {
      setErrorMsg(String(e));
    }
  };

  const hasBoosty = Boolean(links?.boosty_url?.trim());
  const hasTelegram = Boolean(links?.telegram_url?.trim());

  return (
    <section className="space-y-4">
      <div className="rounded-xl border border-slate-800 bg-slate-900/60 p-4 space-y-2.5">
        <h2 className="text-sm font-semibold text-slate-100">{t.projectTitle}</h2>
        <p className="text-xs text-slate-300 leading-relaxed">{t.projectSummary}</p>
        {links && (
          <div className="flex flex-wrap gap-4 pt-1 text-xs text-slate-400">
            <span>
              {t.versionLabel}{" "}
              <strong className="text-slate-200 font-medium">v{links.version}</strong>
            </span>
            <span>
              {t.licenseLabel}{" "}
              <strong className="text-slate-200 font-medium">{links.license}</strong>
            </span>
            <span>
              {t.authorLabel}{" "}
              <strong className="text-slate-200 font-medium">{links.author_name}</strong>
            </span>
          </div>
        )}
      </div>

      <div className="rounded-xl border border-slate-800 bg-slate-900/60 p-4 space-y-3">
        <h2 className="text-sm font-semibold text-slate-100">{t.feedbackTitle}</h2>
        <p className="text-xs text-slate-300">{t.feedbackBody}</p>
        <div className="flex flex-wrap gap-2">
          <button
            type="button"
            onClick={() => void openLink("github")}
            className="rounded-lg border border-slate-700 bg-slate-950 hover:border-sky-400 px-3 py-1.5 text-xs font-medium text-slate-200 transition-colors"
          >
            {t.githubBtn}
          </button>
          <button
            type="button"
            onClick={() => void openLink("discussions")}
            className="rounded-lg bg-sky-500 hover:bg-sky-400 px-3 py-1.5 text-xs font-semibold text-slate-950 transition-colors"
          >
            {t.discussionsBtn}
          </button>
          <button
            type="button"
            onClick={() => void openLink("issues")}
            className="rounded-lg border border-slate-700 bg-slate-950 hover:border-sky-400 px-3 py-1.5 text-xs font-medium text-slate-200 transition-colors"
          >
            {t.issuesBtn}
          </button>
          {hasTelegram && (
            <button
              type="button"
              onClick={() => void openLink("telegram")}
              className="rounded-lg border border-sky-500/40 bg-sky-500/10 hover:bg-sky-500/20 px-3 py-1.5 text-xs font-medium text-sky-300 transition-colors"
            >
              {t.telegramBtn}
            </button>
          )}
        </div>
      </div>

      <div className="rounded-xl border border-slate-800 bg-slate-900/60 p-4 space-y-3">
        <h2 className="text-sm font-semibold text-slate-100">{t.supportTitle}</h2>
        <p className="text-xs text-slate-300">{t.supportBody}</p>
        {hasBoosty ? (
          <button
            type="button"
            onClick={() => void openLink("boosty")}
            className="rounded-lg bg-amber-500 hover:bg-amber-400 px-4 py-2 text-xs font-semibold text-slate-950 transition-colors"
          >
            {t.boostyBtn}
          </button>
        ) : (
          <p className="rounded-lg border border-slate-800 bg-slate-950/70 px-3 py-2 text-xs text-slate-400">
            {t.supportPending}
          </p>
        )}
      </div>

      <p className="text-xs text-slate-500">{t.privacyNote}</p>
      {errorMsg && <p className="text-xs text-rose-400">{errorMsg}</p>}
    </section>
  );
}
