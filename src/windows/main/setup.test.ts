import { describe, expect, it } from "vitest";
import { i18n, initI18n } from "../../i18n";
import type { ModelsInfo } from "./settings";
import {
  ALL_SETUP_KEYS,
  cleanKey,
  keyProblem,
  keySteps,
  missingSetupKeys,
  modelChecks,
  nothingToSetUp,
  shouldOpenSetup,
} from "./setup";

function models(over: Partial<ModelsInfo> = {}): ModelsInfo {
  return {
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
      picker: { provider: "anthropic", model: "m", effort: null },
      checker: { provider: "gemini", model: "m", effort: null },
      grounder: { provider: "hcompany", model: "m", effort: null },
    },
    ...over,
  };
}

describe("setup steps", () => {
  it("asks for the picker's key, then the checker's, and not the fallback's", () => {
    expect(keySteps(models())).toEqual([
      { key: "anthropic", roles: ["picker"] },
      { key: "gemini", roles: ["checker"] },
    ]);
  });

  it("asks once when both roles share a key, and never for local models", () => {
    const m = models();
    m.roles.checker = { provider: "anthropic", model: "x", effort: null };
    expect(keySteps(m)).toEqual([
      { key: "anthropic", roles: ["picker", "checker"] },
    ]);
    m.roles.picker = { provider: "ollama", model: "q", effort: null };
    m.roles.checker = { provider: "ollama", model: "q", effort: null };
    expect(keySteps(m)).toEqual([]);
  });

  it("opens at start until finished, and again when a key goes missing", () => {
    const all = { anthropic: true, gemini: true, hcompany: false };
    expect(missingSetupKeys(models(), all)).toEqual([]);
    expect(shouldOpenSetup(models(), all, false)).toBe(true);
    expect(shouldOpenSetup(models(), all, true)).toBe(false);
    const noGemini = { ...all, gemini: false };
    expect(missingSetupKeys(models(), noGemini)).toEqual(["gemini"]);
    expect(shouldOpenSetup(models(), noGemini, true)).toBe(true);
  });

  it("stays closed in local-only mode", () => {
    const m = models({ local_only: true });
    expect(shouldOpenSetup(m, {}, false)).toBe(false);
  });

  it("stays closed when both models are local, without local-only mode", () => {
    const m = models();
    expect(nothingToSetUp(m)).toBe(false);
    m.roles.picker = { provider: "ollama", model: "q", effort: null };
    expect(shouldOpenSetup(m, { gemini: true }, false)).toBe(true);
    m.roles.checker = { provider: "ollama", model: "q", effort: null };
    expect(nothingToSetUp(m)).toBe(true);
    expect(shouldOpenSetup(m, {}, false)).toBe(false);
  });

  it("tests every required model at the end, local ones too, once each", () => {
    const m = models();
    expect(modelChecks(m)).toEqual([
      { id: "anthropic", key: "anthropic", roles: ["picker"] },
      { id: "gemini", key: "gemini", roles: ["checker"] },
    ]);
    m.roles.picker = { provider: "ollama", model: "q", effort: null };
    expect(modelChecks(m)).toEqual([
      { id: "gemini", key: "gemini", roles: ["checker"] },
      { id: "ollama", key: null, roles: ["picker"] },
    ]);
    m.roles.checker = { provider: "ollama", model: "r", effort: null };
    expect(modelChecks(m)).toEqual([
      { id: "ollama", key: null, roles: ["picker", "checker"] },
    ]);
  });
});

describe("pasted keys", () => {
  const anthropicKey = "sk-ant-api03-abcdefghijklmnopqrstuvwxyz";
  const geminiKey = "AIzaSyAbcdefghijklmnopqrstuvwxyz012345";

  it("strips spaces, line breaks and quotes copied along with the key", () => {
    expect(cleanKey(`  "${anthropicKey}"\n`)).toBe(anthropicKey);
    expect(keyProblem("anthropic", ` '${anthropicKey}' `)).toBeNull();
  });

  it("drops invisible characters and refuses others that aren't in keys", () => {
    const marked = `\u200F\u202B${anthropicKey.slice(0, 9)}\u200B${anthropicKey.slice(9)}\u2069\uFEFF`;
    expect(cleanKey(marked)).toBe(anthropicKey);
    expect(cleanKey(`\u200E "${anthropicKey}" \u200E`)).toBe(anthropicKey);
    expect(keyProblem("anthropic", marked)).toBeNull();
    for (const bad of ["é", "…", "\u00AD", "ي", "\u0007"]) {
      expect(keyProblem("anthropic", anthropicKey + bad), bad).toEqual({
        code: "characters",
      });
    }
  });

  it("catches keys that can't work before calling the provider", () => {
    expect(keyProblem("anthropic", "   ")).toEqual({ code: "empty" });
    expect(keyProblem("anthropic", "sk-ant- api03 abc")).toEqual({
      code: "spaces",
    });
    expect(keyProblem("gemini", "AIza123")).toEqual({ code: "short" });
  });

  it("spots a key pasted in the wrong company's box", () => {
    expect(keyProblem("anthropic", geminiKey)).toEqual({
      code: "otherProvider",
      owner: "gemini",
    });
    expect(keyProblem("gemini", anthropicKey)).toEqual({
      code: "otherProvider",
      owner: "anthropic",
    });
    expect(keyProblem("openai", anthropicKey)).toEqual({
      code: "otherProvider",
      owner: "anthropic",
    });
    expect(
      keyProblem("anthropic", "sk-proj-abcdefghijklmnopqrstuvwxyz"),
    ).toEqual({ code: "otherProvider", owner: "openai" });
  });

  it("doesn't block key shapes it doesn't know", () => {
    expect(keyProblem("gemini", "AQ.newformatkeyabcdefghijklmnop")).toBeNull();
    expect(keyProblem("hcompany", anthropicKey)).toBeNull();
  });

  it("every setup string exists in both languages", () => {
    initI18n("en");
    const keys = [
      ...ALL_SETUP_KEYS,
      ...Object.keys(
        (
          i18n.getResourceBundle("en", "translation") as {
            wizard: object;
          }
        ).wizard,
      ).map((k) => `wizard.${k}`),
    ];
    for (const lng of ["en", "ar"]) {
      for (const key of keys) {
        expect(i18n.exists(key, { lng }), `${lng}:${key}`).toBe(true);
      }
    }
  });
});
