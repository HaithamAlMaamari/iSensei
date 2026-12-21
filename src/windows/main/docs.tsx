import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useLanguage } from "../../i18n";

// Company docs (v0.2): the team's how-to pages iSensei answers from after recorded
// lessons. They stay on this computer; only the passages that fit a question are sent
// to the chosen models.

/** Mirrors the sidecar's `docs.list` reply. */
export interface DocsList {
  pages: { file: string; title: string; apps: string[]; passages: number }[];
  errors: string[];
  folder: string;
  folders: string[];
}

export function DocsSection() {
  const { t } = useLanguage();
  const [list, setList] = useState<DocsList | null>(null);

  useEffect(() => {
    invoke<DocsList>("docs_list")
      .then(setList)
      .catch(() => setList(null));
  }, []);

  const pages = list?.pages ?? [];
  return (
    <section id="section-docs" aria-labelledby="docs-title">
      <h2 id="docs-title">
        {t("docs.title")} <span className="tag">{t("docs.preview")}</span>
      </h2>
      <p className="muted">{t("docs.intro")}</p>
      <p className="muted">{t("docs.previewNote")}</p>
      {list && pages.length === 0 && <p className="muted">{t("docs.none")}</p>}
      {pages.length > 0 && (
        <ul>
          {pages.map((p) => (
            <li key={p.file}>
              {p.title}{" "}
              <span className="muted">
                · {p.file}
                {p.apps.length > 0 && ` · ${p.apps.join(", ")}`} ·{" "}
                {t("docs.passages", { count: p.passages })}
              </span>
            </li>
          ))}
        </ul>
      )}
      {list && list.errors.length > 0 && (
        <p className="note" data-tone="error" title={list.errors.join("\n")}>
          {t("docs.broken", { count: list.errors.length })}
        </p>
      )}
      {list && (
        <p className="muted">{t("docs.folder", { folder: list.folder })}</p>
      )}
    </section>
  );
}
