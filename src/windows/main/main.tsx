import React from "react";
import ReactDOM from "react-dom/client";
import { APP_NAME, LANGUAGES } from "../../lib/app";
import { initI18n, isLanguage, useLanguage } from "../../i18n";
import { loadFonts } from "../../i18n/fonts";

initI18n();
loadFonts();

// Main window placeholder. Settings (keys, model) arrive in WP9; the language
// choice is here already and applies to every window.
function MainWindow() {
  const { t, lang, dir, setLanguage } = useLanguage();
  return (
    <main
      lang={lang}
      dir={dir}
      style={{ font: "15px/1.5 var(--isensei-font)", padding: "2rem" }}
    >
      <h1>{APP_NAME}</h1>
      <p>{t("main.tagline")}</p>
      <p>{t("main.skeleton")}</p>
      <label>
        {t("language.label")}{" "}
        <select
          value={lang}
          onChange={(e) =>
            isLanguage(e.target.value) && setLanguage(e.target.value)
          }
        >
          {LANGUAGES.map((l) => (
            <option key={l} value={l} lang={l}>
              {t("language.name", { lng: l })}
            </option>
          ))}
        </select>
      </label>
    </main>
  );
}

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <MainWindow />
  </React.StrictMode>,
);
