// Settings screen logic: plain functions over what the sidecar reports, tested in
// settings.test.ts. Mirrors the sidecar's `models.config` and `keys.status`.

import type { Language } from "../../lib/app";

export interface ProviderInfo {
  kind: "openai" | "anthropic" | "gemini";
  base_url: string | null;
  key: string | null;
  local: boolean;
}

export interface RoleInfo {
  provider: string;
  model: string;
  effort: Effort | null;
}

export interface ModelsInfo {
  source: string;
  local_only: boolean;
  providers: Record<string, ProviderInfo>;
  roles: Record<string, RoleInfo>;
}

export type KeysStatus = Record<string, boolean>;

/**
 * `keys` after one key was saved or removed. For a state update, so two keys
 * tested at the same time don't undo each other.
 */
export function withKey(
  keys: KeysStatus | null,
  name: string,
  stored: boolean,
): KeysStatus | null {
  return keys && { ...keys, [name]: stored };
}

/** Settings a section edits. `load` keys the section. */
export interface Loaded<T> {
  value: T;
  load: number;
}

/** After reading the settings: other values start the section again from them. */
export function reloaded<T>(old: Loaded<T> | null, value: T): Loaded<T> {
  if (!old) return { value, load: 0 };
  if (JSON.stringify(old.value) === JSON.stringify(value)) return old;
  return { value, load: old.load + 1 };
}

/** After the section saved: it stays as it is, with its note and unsaved edits. */
export function afterSave<T>(old: Loaded<T> | null, value: T): Loaded<T> {
  return { value, load: old?.load ?? 0 };
}

export const EFFORTS = ["low", "medium", "high", "xhigh", "max"] as const;
export type Effort = (typeof EFFORTS)[number];

/** Roles in the order the screen shows them. */
export const ROLE_ORDER = ["picker", "checker", "grounder"] as const;

/** Keys in the order the screen shows them; any others follow by name. */
export const KEY_ORDER = ["anthropic", "gemini", "openai", "hcompany"];

/** Company and product names are the same in every language. */
const PROVIDER_NAMES: Record<string, string> = {
  anthropic: "Anthropic (Claude)",
  gemini: "Google (Gemini)",
  openai: "OpenAI",
  hcompany: "H Company (Holo)",
  ollama: "Ollama",
  lmstudio: "LM Studio",
};

export function providerName(id: string): string {
  return PROVIDER_NAMES[id] ?? id;
}

/**
 * Text to put inside a sentence. Wrapped in Unicode isolates so a Latin name
 * with brackets, such as "Google (Gemini)", keeps its order inside an Arabic
 * sentence. The marks are invisible.
 */
export function isolate(text: string): string {
  return `\u2068${text}\u2069`;
}

/** A folder or file path, kept left to right even when a folder has an Arabic name. */
export function isolatePath(path: string): string {
  return `\u2066${path}\u2069`;
}

/** What goes between the items of a list. */
export function listSeparator(lang: Language): string {
  return lang === "ar" ? "، " : ", ";
}

/** A company name to put inside a sentence. */
export function providerInText(id: string): string {
  return isolate(providerName(id));
}

/** String key for a role's name. */
export function roleKey(role: string): string | null {
  switch (role) {
    case "picker":
      return "settings.rolePicker";
    case "checker":
      return "settings.roleChecker";
    case "grounder":
      return "settings.roleGrounder";
    default:
      return null;
  }
}

export function effortKey(effort: Effort): string {
  return `settings.effort${effort[0].toUpperCase()}${effort.slice(1)}`;
}

/** Roles shown on screen: the known ones first, then any others in the file. */
export function orderedRoles(models: ModelsInfo): string[] {
  const known = ROLE_ORDER.filter((r) => r in models.roles);
  const rest = Object.keys(models.roles)
    .filter((r) => !(ROLE_ORDER as readonly string[]).includes(r))
    .sort();
  return [...known, ...rest];
}

/** Key names to show: every key a configured provider uses, in a stable order. */
export function orderedKeys(keys: KeysStatus): string[] {
  const names = Object.keys(keys);
  const known = KEY_ORDER.filter((k) => names.includes(k));
  const rest = names.filter((k) => !KEY_ORDER.includes(k)).sort();
  return [...known, ...rest];
}

/** Which roles use a key now (through their provider). */
export function rolesUsingKey(models: ModelsInfo, key: string): string[] {
  return orderedRoles(models).filter(
    (r) => models.providers[models.roles[r].provider]?.key === key,
  );
}

/** Roles whose provider needs a key that is not stored. */
export function rolesMissingKey(
  models: ModelsInfo,
  keys: KeysStatus,
): string[] {
  return orderedRoles(models).filter((r) => {
    const key = models.providers[models.roles[r].provider]?.key;
    return key != null && keys[key] !== true;
  });
}

/**
 * True when both models iSensei needs before it points (the Picker and the
 * Checker) have their keys. Local models need none.
 */
export function mainKeysReady(models: ModelsInfo, keys: KeysStatus): boolean {
  const missing = rolesMissingKey(models, keys);
  return (
    "picker" in models.roles &&
    "checker" in models.roles &&
    !missing.includes("picker") &&
    !missing.includes("checker")
  );
}

/** True when the Picker and the Checker both run on this computer. */
export function mainModelsLocal(models: ModelsInfo): boolean {
  return (["picker", "checker"] as const).every(
    (r) => models.providers[models.roles[r]?.provider]?.local === true,
  );
}

/** Only local models may be used, but the Picker or the Checker is still a cloud one:
 * no question can be answered until that changes. */
export function localOnlyBlocks(models: ModelsInfo): boolean {
  return models.local_only && !mainModelsLocal(models);
}

/**
 * A role moved to another provider. A model name belongs to its provider, so it
 * starts empty, or as saved when going back to the saved provider.
 */
export function withProvider(
  provider: string,
  saved: RoleInfo | undefined,
): RoleInfo {
  return saved?.provider === provider
    ? saved
    : { provider, model: "", effort: null };
}

/** The roles that changed, in the shape `models.save` takes. */
export function roleChanges(
  saved: ModelsInfo,
  edited: Record<string, RoleInfo>,
): Record<string, { provider: string; model: string; effort: Effort | "" }> {
  const out: Record<
    string,
    { provider: string; model: string; effort: Effort | "" }
  > = {};
  for (const [role, e] of Object.entries(edited)) {
    const s = saved.roles[role];
    const model = e.model.trim();
    if (
      !s ||
      s.provider !== e.provider ||
      s.model !== model ||
      (s.effort ?? null) !== (e.effort ?? null)
    ) {
      out[role] = { provider: e.provider, model, effort: e.effort ?? "" };
    }
  }
  return out;
}

/** Thinking effort applies to Anthropic and OpenAI models, not Gemini. */
export function supportsEffort(p: ProviderInfo | undefined): boolean {
  return p !== undefined && p.kind !== "gemini";
}

const CHECK_ERRORS: Record<string, string> = {
  no_key: "settings.errNoKey",
  auth: "settings.errAuth",
  no_credit: "settings.errNoCredit",
  rate_limit: "settings.errRateLimit",
  timeout: "settings.errTimeout",
  unavailable: "settings.errUnavailable",
  overloaded: "settings.errOverloaded",
  local_down: "settings.errLocalDown",
  config: "settings.errConfig",
  local_only: "settings.errLocalOnly",
  bad_request: "settings.errBadRequest",
  refused: "settings.errRefused",
  bad_response: "settings.errBadResponse",
  sidecar: "settings.errSidecar",
};

/**
 * Wording for a failed test or save, from the sidecar's error code. Most say
 * which company and what to do; pass `{ provider }` when translating.
 */
export function errorKey(code: string | undefined): string {
  return (code && CHECK_ERRORS[code]) || "settings.errFailed";
}

/** Every string key this file can produce, for the test that checks they exist. */
export const ALL_KEYS: string[] = [
  ...ROLE_ORDER.map((r) => roleKey(r) as string),
  ...EFFORTS.map(effortKey),
  ...Object.values(CHECK_ERRORS),
  "settings.errFailed",
];

/** The admin PowerShell command that installs the Arabic OCR pack. */
export const ARABIC_OCR_COMMAND =
  'Add-WindowsCapability -Online -Name "Language.OCR~~~ar-SA~0.0.1.0"';
