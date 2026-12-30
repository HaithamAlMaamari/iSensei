// First-run setup: which keys a new user must add, and checks on a pasted key
// before it is saved. Plain functions, tested in setup.test.ts.

import type { KeysStatus, ModelsInfo } from "./settings";

/** Roles that must work before iSensei points: two models from different companies. */
export const REQUIRED_ROLES = ["picker", "checker"] as const;

/** Set once the user finishes setup, so it doesn't open again on its own. */
export const SETUP_DONE_KEY = "isensei.setupDone";

export interface KeyStep {
  /** Key name in the keychain, e.g. `anthropic`. */
  key: string;
  /** Required roles that use this key, e.g. `["picker"]`. */
  roles: string[];
}

/**
 * The keys setup asks for, in order: one step per key that a required role
 * needs. Local providers need no key, so they add no step.
 */
export function keySteps(models: ModelsInfo): KeyStep[] {
  const steps: KeyStep[] = [];
  for (const role of REQUIRED_ROLES) {
    const r = models.roles[role];
    if (!r) continue;
    const p = models.providers[r.provider];
    if (!p || p.local || p.key == null) continue;
    const step = steps.find((s) => s.key === p.key);
    if (step) step.roles.push(role);
    else steps.push({ key: p.key, roles: [role] });
  }
  return steps;
}

/** What setup tests before it says "ready": every required model, once each. */
export interface ModelCheck {
  /** The provider's key name, or its id when it needs no key. */
  id: string;
  /** Null for a model on this computer. */
  key: string | null;
  roles: string[];
}

export function modelChecks(models: ModelsInfo): ModelCheck[] {
  const checks: ModelCheck[] = keySteps(models).map((s) => ({
    id: s.key,
    key: s.key,
    roles: s.roles,
  }));
  const keyed = new Set(checks.flatMap((c) => c.roles));
  for (const role of REQUIRED_ROLES) {
    const id = models.roles[role]?.provider;
    if (!id || keyed.has(role)) continue;
    const check = checks.find((c) => c.key === null && c.id === id);
    if (check) check.roles.push(role);
    else checks.push({ id, key: null, roles: [role] });
  }
  return checks;
}

/** Keys setup still needs, so the app can open setup when one is missing. */
export function missingSetupKeys(
  models: ModelsInfo,
  keys: KeysStatus,
): string[] {
  if (models.local_only) return [];
  return keySteps(models)
    .map((s) => s.key)
    .filter((k) => keys[k] !== true);
}

/** No key to add: both models are local, or only local models are allowed. */
export function nothingToSetUp(models: ModelsInfo): boolean {
  return models.local_only || keySteps(models).length === 0;
}

/** Open setup at start when a required key is missing or setup was never finished. */
export function shouldOpenSetup(
  models: ModelsInfo,
  keys: KeysStatus,
  finishedBefore: boolean,
): boolean {
  if (missingSetupKeys(models, keys).length > 0) return true;
  return !finishedBefore && !nothingToSetUp(models);
}

/**
 * Providers whose key page the app can open (`open_key_page`). The addresses
 * live in the Rust core, so the window can't open arbitrary links.
 */
export const KEY_PAGES = ["anthropic", "gemini", "openai"];

/** How each provider's keys start, to catch a key pasted in the wrong box. */
const KEY_PREFIXES: [string, string][] = [
  ["anthropic", "sk-ant-"],
  ["gemini", "AIza"],
  ["openai", "sk-"],
];

function ownerOf(value: string): string | null {
  // Most specific first: "sk-ant-" is Anthropic, plain "sk-" is OpenAI.
  for (const [name, prefix] of KEY_PREFIXES) {
    if (value.startsWith(prefix)) return name;
  }
  return null;
}

/** Zero-width characters and direction marks that web pages add to copied text. */
const INVISIBLE = /[\u200B-\u200F\u202A-\u202E\u2060-\u2069\uFEFF]/g;

/**
 * Trim spaces, line breaks, invisible characters and the quotes people copy
 * along with a key.
 */
export function cleanKey(value: string): string {
  return value
    .replace(INVISIBLE, "")
    .trim()
    .replace(/^["'`]+|["'`]+$/g, "")
    .trim();
}

export type KeyProblem =
  | { code: "empty" }
  | { code: "spaces" }
  | { code: "characters" }
  | { code: "short" }
  | { code: "otherProvider"; owner: string };

/**
 * A reason the pasted key can't be right, found without calling the provider,
 * or `null` when it looks fine. Only flags what is certain to fail.
 */
export function keyProblem(name: string, raw: string): KeyProblem | null {
  const value = cleanKey(raw);
  if (!value) return { code: "empty" };
  if (/\s/.test(value)) return { code: "spaces" };
  if (/[^\x21-\x7e]/.test(value)) return { code: "characters" };
  if (value.length < 20) return { code: "short" };
  const owner = ownerOf(value);
  if (owner && owner !== name && KEY_PAGES.includes(name)) {
    return { code: "otherProvider", owner };
  }
  return null;
}

/** String key for a key problem. */
export function keyProblemKey(p: KeyProblem): string {
  switch (p.code) {
    case "empty":
      return "wizard.keyEmpty";
    case "spaces":
      return "wizard.keySpaces";
    case "characters":
      return "wizard.keyCharacters";
    case "short":
      return "wizard.keyShort";
    case "otherProvider":
      return "wizard.keyOtherProvider";
  }
}

/** Every string key this file can produce, for the test that checks they exist. */
export const ALL_SETUP_KEYS: string[] = [
  "wizard.keyEmpty",
  "wizard.keySpaces",
  "wizard.keyCharacters",
  "wizard.keyShort",
  "wizard.keyOtherProvider",
];
