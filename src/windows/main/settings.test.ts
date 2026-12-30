import { describe, expect, it } from "vitest";
import { i18n, initI18n } from "../../i18n";
import {
  ALL_KEYS,
  afterSave,
  errorKey,
  isolatePath,
  localOnlyBlocks,
  orderedKeys,
  orderedRoles,
  mainKeysReady,
  mainModelsLocal,
  providerInText,
  reloaded,
  roleChanges,
  rolesMissingKey,
  rolesUsingKey,
  supportsEffort,
  withKey,
  withProvider,
  type ModelsInfo,
} from "./settings";

const models: ModelsInfo = {
  source: "built-in defaults",
  local_only: false,
  providers: {
    anthropic: {
      kind: "anthropic",
      base_url: null,
      key: "anthropic",
      local: false,
    },
    gemini: { kind: "gemini", base_url: null, key: "gemini", local: false },
    hcompany: {
      kind: "openai",
      base_url: "https://api.hcompany.ai/v1/",
      key: "hcompany",
      local: false,
    },
    ollama: {
      kind: "openai",
      base_url: "http://localhost:11434/v1",
      key: null,
      local: true,
    },
  },
  roles: {
    grounder: { provider: "hcompany", model: "holo4-35b-a3b", effort: null },
    picker: { provider: "anthropic", model: "claude-opus-5-5", effort: "high" },
    checker: { provider: "gemini", model: "gemini-3.6-flash", effort: null },
    extra: { provider: "ollama", model: "qwen", effort: null },
  },
};

describe("settings", () => {
  it("orders roles and keys the same way every time", () => {
    expect(orderedRoles(models)).toEqual([
      "picker",
      "checker",
      "grounder",
      "extra",
    ]);
    expect(orderedKeys({ zed: true, openai: false, anthropic: true })).toEqual([
      "anthropic",
      "openai",
      "zed",
    ]);
  });

  it("knows which roles a key serves and which lack one", () => {
    expect(rolesUsingKey(models, "anthropic")).toEqual(["picker"]);
    const keys = { anthropic: true, gemini: false, hcompany: false };
    expect(rolesMissingKey(models, keys)).toEqual(["checker", "grounder"]);
    // The Checker's key is missing, so the main models aren't ready.
    expect(mainKeysReady(models, keys)).toBe(false);
    expect(mainKeysReady(models, { ...keys, gemini: true })).toBe(true);
    expect(mainKeysReady(models, { anthropic: false, gemini: true })).toBe(
      false,
    );
  });

  it("needs no keys when the Picker and the Checker are both local", () => {
    const local = { provider: "ollama", model: "qwen", effort: null };
    const roles = { ...models.roles, picker: local };
    expect(mainModelsLocal(models)).toBe(false);
    expect(mainModelsLocal({ ...models, roles })).toBe(false);
    expect(
      mainModelsLocal({ ...models, roles: { ...roles, checker: local } }),
    ).toBe(true);
    expect(mainModelsLocal({ ...models, roles: {} })).toBe(false);
  });

  it("sees that local-only mode leaves a cloud model unusable", () => {
    const local = { provider: "ollama", model: "qwen", effort: null };
    const only = { ...models, local_only: true };
    expect(localOnlyBlocks(models)).toBe(false);
    expect(localOnlyBlocks(only)).toBe(true);
    const one = { ...only, roles: { ...models.roles, picker: local } };
    expect(localOnlyBlocks(one)).toBe(true);
    const both = { ...only, roles: { ...one.roles, checker: local } };
    expect(localOnlyBlocks(both)).toBe(false);
  });

  it("keeps both keys when two are saved at the same time", () => {
    const start = { anthropic: false, gemini: false };
    // Each save works on the state as it is then, not as it was at the start.
    const both = withKey(withKey(start, "gemini", true), "anthropic", true);
    expect(both).toEqual({ anthropic: true, gemini: true });
    expect(withKey(null, "gemini", true)).toBeNull();
  });

  it("starts a section again after a reload with other values, not after a save", () => {
    const first = reloaded(null, models);
    const changed = { ...models, local_only: true };
    const kept = afterSave(first, changed);
    expect(kept).toEqual({ value: changed, load: first.load });
    expect(reloaded(kept, { ...changed })).toBe(kept); // nothing new
    expect(reloaded(kept, models).load).not.toBe(kept.load);
  });

  it("doesn't keep one company's model name for another", () => {
    const saved = models.roles.picker;
    expect(withProvider("gemini", saved)).toEqual({
      provider: "gemini",
      model: "",
      effort: null,
    });
    expect(withProvider("anthropic", saved)).toEqual(saved);
    expect(withProvider("ollama", undefined).model).toBe("");
  });

  it("sends only the roles that changed", () => {
    const edited = {
      picker: {
        provider: "anthropic",
        model: "claude-opus-5-5",
        effort: "high" as const,
      },
      checker: { provider: "gemini", model: " gemini-3.7-pro ", effort: null },
      grounder: { provider: "hcompany", model: "holo4-35b-a3b", effort: null },
    };
    expect(roleChanges(models, edited)).toEqual({
      checker: { provider: "gemini", model: "gemini-3.7-pro", effort: "" },
    });
  });

  it("shows effort only where the provider supports it", () => {
    expect(supportsEffort(models.providers.anthropic)).toBe(true);
    expect(supportsEffort(models.providers.gemini)).toBe(false);
  });

  it("isolates company names so brackets keep their order in Arabic", () => {
    expect(providerInText("gemini")).toBe("\u2068Google (Gemini)\u2069");
    expect(isolatePath("C:\\فريق\\docs")).toBe("\u2066C:\\فريق\\docs\u2069");
  });

  it("has wording for every error, out of credit included", () => {
    expect(errorKey("no_credit")).toBe("settings.errNoCredit");
    expect(errorKey("something_new")).toBe("settings.errFailed");
    expect(errorKey(undefined)).toBe("settings.errFailed");
    expect(errorKey("sidecar")).toBe("settings.errSidecar");
  });

  it("names the company in every error that is about one", () => {
    initI18n("en");
    for (const code of [
      "auth",
      "no_credit",
      "unavailable",
      "timeout",
      "overloaded",
      "local_down",
    ]) {
      expect(errorKey(code)).not.toBe("settings.errFailed");
      for (const lng of ["en", "ar"]) {
        const text = i18n.t(errorKey(code), { lng, provider: "Acme" });
        expect(text, `${lng}:${code}`).toContain("Acme");
        expect(text).not.toContain("{{");
      }
    }
  });

  it("every string key exists in both languages", () => {
    initI18n("en");
    for (const lng of ["en", "ar"]) {
      for (const key of ALL_KEYS) {
        expect(i18n.exists(key, { lng }), `${lng}:${key}`).toBe(true);
      }
    }
  });
});
