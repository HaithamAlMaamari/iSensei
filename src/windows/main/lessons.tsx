import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useLanguage } from "../../i18n";
import {
  lessonTitle,
  recordErrorKey,
  sortLessons,
  type LessonList,
  type RecordStatus,
  type SavedLesson,
} from "./recording";

// Recorded lessons (v0.1.4): the lessons iSensei answers from first, and recording
// a new one. Recording only watches the teacher's clicks; iSensei never clicks.

type Note = {
  key: string;
  tone: "ok" | "error";
  vars?: Record<string, unknown>;
} | null;

export function LessonsSection() {
  const { t, lang } = useLanguage();
  const [list, setList] = useState<LessonList | null>(null);
  const [title, setTitle] = useState("");
  const [status, setStatus] = useState<RecordStatus | null>(null);
  const [busy, setBusy] = useState(false);
  const [note, setNote] = useState<Note>(null);

  const reload = useCallback(() => {
    invoke<LessonList>("lessons_list")
      .then(setList)
      .catch(() => setList(null));
  }, []);

  useEffect(() => {
    reload();
    void invoke<RecordStatus | null>("record_status").then(setStatus);
    const off = listen<RecordStatus>("isensei://record", (e) =>
      setStatus(e.payload),
    );
    return () => {
      void off.then((f) => f());
    };
  }, [reload]);

  const start = async () => {
    setNote(null);
    try {
      await invoke("record_start", { title, language: lang });
      setStatus({ state: "waiting", steps: 0, app: null, skipped: 0 });
    } catch (e) {
      setNote({ key: recordErrorKey(String(e)), tone: "error" });
    }
  };

  const stop = async (save: boolean) => {
    setBusy(true);
    try {
      const out = await invoke<SavedLesson>("record_stop", { save });
      setStatus(null);
      setTitle("");
      if (out.saved) {
        setNote({
          key: "lessons.saved",
          tone: "ok",
          vars: { count: out.steps ?? 0, folder: out.folder ?? "" },
        });
      } else {
        setNote(save ? { key: "lessons.nothing", tone: "error" } : null);
      }
      reload();
    } catch (e) {
      setStatus(null);
      setNote({ key: recordErrorKey(String(e)), tone: "error" });
    } finally {
      setBusy(false);
    }
  };

  const lessons = list ? sortLessons(list.lessons, lang) : [];
  return (
    <section id="section-lessons" aria-labelledby="lessons-title">
      <h2 id="lessons-title">
        {t("lessons.title")} <span className="tag">{t("lessons.preview")}</span>
      </h2>
      <p className="muted">{t("lessons.intro")}</p>
      <p className="muted">{t("lessons.previewNote")}</p>

      {status ? (
        <div className="card" role="status" aria-live="polite">
          <p>
            {status.state === "waiting"
              ? t("lessons.waiting")
              : t("lessons.recording", { count: status.steps })}
          </p>
          {status.skipped > 0 && (
            <p className="muted">
              {t("lessons.skipped", { count: status.skipped })}
            </p>
          )}
          <div className="row">
            <button
              type="button"
              disabled={busy}
              onClick={() => void stop(true)}
            >
              {busy ? t("lessons.saving") : t("lessons.stopSave")}
            </button>
            <button
              type="button"
              className="quiet"
              disabled={busy}
              onClick={() => void stop(false)}
            >
              {t("lessons.cancel")}
            </button>
          </div>
        </div>
      ) : (
        <div className="row">
          <input
            className="grow"
            value={title}
            maxLength={200}
            placeholder={t("lessons.titlePlaceholder")}
            aria-label={t("lessons.titleLabel")}
            onChange={(e) => setTitle(e.target.value)}
          />
          <button
            type="button"
            disabled={!title.trim()}
            onClick={() => void start()}
          >
            {t("lessons.record")}
          </button>
        </div>
      )}

      {note && (
        <p className="note" data-tone={note.tone} role="status">
          {t(note.key, note.vars ?? {})}
        </p>
      )}

      {list && lessons.length === 0 && (
        <p className="muted">{t("lessons.none")}</p>
      )}
      {lessons.length > 0 && (
        <ul>
          {lessons.map((l) => (
            <li key={l.id}>
              {lessonTitle(l, lang)}{" "}
              <span className="muted">
                · {l.app} · {t("lessons.steps", { count: l.steps })}
              </span>
            </li>
          ))}
        </ul>
      )}
      {list && list.errors.length > 0 && (
        <p className="note" data-tone="error">
          {t("lessons.broken", { count: list.errors.length })}
        </p>
      )}
      {list && (
        <p className="muted">{t("lessons.folder", { folder: list.folder })}</p>
      )}
    </section>
  );
}
