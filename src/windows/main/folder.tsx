import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useLanguage } from "../../i18n";

/** Where a section's files are, with a button that opens the folder. */
export function FolderLine({
  which,
  text,
}: {
  which: "docs" | "lessons";
  text: string;
}) {
  const { t } = useLanguage();
  const [failed, setFailed] = useState(false);
  const open = () =>
    invoke("open_folder", { which }).then(
      () => setFailed(false),
      () => setFailed(true),
    );
  return (
    <>
      <div className="row">
        <span className="grow muted">{text}</span>
        <button type="button" className="quiet" onClick={() => void open()}>
          {t("main.openFolder")}
        </button>
      </div>
      {failed && (
        <p className="note" data-tone="error" role="status">
          {t("settings.errFailed")}
        </p>
      )}
    </>
  );
}
