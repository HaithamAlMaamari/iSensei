// Recorded lessons in the main window (v0.1.4): pure helpers, tested in
// recording.test.ts. The section itself is in lessons.tsx.

export interface LessonInfo {
  id: string;
  title: Partial<Record<"en" | "ar", string>>;
  app: string;
  process: string;
  steps: number;
  folder: string | null;
}

export interface LessonList {
  lessons: LessonInfo[];
  errors: string[];
  folder: string;
}

/** Mirrors Rust `record::session::Status`. */
export interface RecordStatus {
  state: "waiting" | "recording";
  steps: number;
  app: string | null;
  skipped: number;
  error?: string | null;
}

export interface SavedLesson {
  saved: boolean;
  id?: string;
  folder?: string;
  steps?: number;
  drafted?: boolean;
}

/** The title in the UI language, else the other one, else the id. */
export function lessonTitle(l: LessonInfo, lang: "en" | "ar"): string {
  const other = lang === "ar" ? "en" : "ar";
  return l.title[lang] || l.title[other] || l.id;
}

/** The title box after stopping: kept unless the lesson was saved, to try again. */
export function titleAfterStop(title: string, out: SavedLesson): string {
  return out.saved ? "" : title;
}

/** Lessons sorted by app, then title, for the list. */
export function sortLessons(
  lessons: LessonInfo[],
  lang: "en" | "ar",
): LessonInfo[] {
  return [...lessons].sort(
    (a, b) =>
      a.app.localeCompare(b.app) ||
      lessonTitle(a, lang).localeCompare(lessonTitle(b, lang), lang),
  );
}

/** String key for a recording error code from the core. */
export function recordErrorKey(code: string): string {
  switch (code) {
    case "not_supported":
      return "lessons.notSupported";
    case "already_recording":
      return "lessons.already";
    case "no_title":
      return "lessons.needTitle";
    default:
      return "lessons.failed";
  }
}
