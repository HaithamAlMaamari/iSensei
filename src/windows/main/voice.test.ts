import { describe, expect, it } from "vitest";
import { i18n, initI18n } from "../../i18n";
import {
  ALL_KEYS,
  AZURE_SUGGESTIONS,
  activeEngine,
  voiceLabel,
  cleanRegion,
  regionProblem,
  arabicUnheard,
  cleanEdits,
  editsFrom,
  hasSystemVoice,
  isDirty,
  systemVoicesFor,
  voiceErrorKey,
  type VoiceInfo,
} from "./voice";

function info(v: Partial<VoiceInfo> = {}): VoiceInfo {
  return {
    source: "built-in defaults",
    enabled: true,
    engine: "auto",
    azure: {
      region: "",
      voices: {
        en: "en-US-AndrewMultilingualNeural",
        ar: "ar-AE-HamdanNeural",
      },
    },
    elevenlabs: {
      model: "eleven_multilingual_v2",
      voices: { en: "JBFqnCBsd6RMkjVDRZzb", ar: "JBFqnCBsd6RMkjVDRZzb" },
    },
    builtin: { voices: { en: "", ar: "" } },
    keys: { azure: "azure-speech", elevenlabs: "elevenlabs" },
    stored: { azure: false, elevenlabs: false },
    local_only: false,
    system: {
      platform: "windows",
      voices: [
        { name: "Microsoft Zira", language: "en-US" },
        { name: "Microsoft Hoda", language: "ar-EG" },
      ],
    },
    ...v,
  };
}

describe("voice settings", () => {
  it("automatic uses Azure only with a key and a region", () => {
    const v = info({ stored: { azure: true, elevenlabs: false } });
    expect(activeEngine(v, editsFrom(v))).toBe("builtin");
    const withRegion = {
      ...editsFrom(v),
      azure: { ...editsFrom(v).azure, region: "uaenorth" },
    };
    expect(activeEngine(v, withRegion)).toBe("azure");
    const eleven = info({ stored: { azure: false, elevenlabs: true } });
    expect(activeEngine(eleven, editsFrom(eleven))).toBe("elevenlabs");
  });

  it("local-only mode always uses the computer's voice", () => {
    const v = info({
      local_only: true,
      engine: "azure",
      stored: { azure: true, elevenlabs: true },
    });
    expect(activeEngine(v, editsFrom(v))).toBe("builtin");
  });

  it("finds system voices by language, not by prefix", () => {
    const v = info();
    expect(hasSystemVoice(v, "ar")).toBe(true);
    expect(systemVoicesFor(v, "en").map((x) => x.name)).toEqual([
      "Microsoft Zira",
    ]);
    const none = info({
      system: {
        platform: "windows",
        voices: [{ name: "Other", language: "arn-CL" }],
      },
    });
    expect(hasSystemVoice(none, "ar")).toBe(false);
  });

  it("only real edits count as unsaved", () => {
    const v = info({
      azure: { region: "uaenorth", voices: info().azure.voices },
    });
    const e = editsFrom(v);
    expect(isDirty(v, e)).toBe(false);
    expect(
      isDirty(v, { ...e, azure: { ...e.azure, region: " UAENorth " } }),
    ).toBe(false);
    expect(
      cleanEdits({ ...e, azure: { ...e.azure, region: " WestEurope " } }).azure
        .region,
    ).toBe("westeurope");
    expect(isDirty(v, { ...e, enabled: false })).toBe(true);
  });

  it("knows when Arabic answers would go unheard", () => {
    const englishOnly = info({
      system: {
        platform: "windows",
        voices: [{ name: "Microsoft Zira", language: "en-US" }],
      },
    });
    expect(arabicUnheard(englishOnly)).toBe(true);
    expect(arabicUnheard(info())).toBe(false);
    expect(arabicUnheard({ ...englishOnly, enabled: false })).toBe(false);
    const azure = {
      ...englishOnly,
      azure: { ...englishOnly.azure, region: "uaenorth" },
      stored: { azure: true, elevenlabs: false },
    };
    expect(arabicUnheard(azure)).toBe(false);
    // ElevenLabs without an Arabic voice ID still reads Arabic with the computer.
    const eleven: VoiceInfo = {
      ...englishOnly,
      engine: "elevenlabs",
      stored: { azure: false, elevenlabs: true },
      elevenlabs: { ...englishOnly.elevenlabs, voices: { en: "x", ar: "" } },
    };
    expect(arabicUnheard(eleven)).toBe(true);
  });

  it("accepts the region as Azure shows it, and says when it's missing", () => {
    expect(cleanRegion(" UAE North ")).toBe("uaenorth");
    expect(cleanRegion("uae-north")).toBe("uaenorth");
    expect(regionProblem("UAE North")).toBe(null);
    expect(regionProblem("  ")).toBe("voice.regionMissing");
    expect(regionProblem("https://x")).toBe("voice.regionInvalid");
  });

  it("doesn't warn about Arabic once Azure will read it", () => {
    const v = info({
      stored: { azure: true, elevenlabs: false },
      system: { platform: "windows", voices: [] },
    });
    const e = editsFrom(v);
    expect(arabicUnheard(v, e)).toBe(true); // no region yet
    expect(
      arabicUnheard(v, { ...e, azure: { ...e.azure, region: "UAE North" } }),
    ).toBe(false);
  });

  it("labels voices readably and lists the defaults first", () => {
    expect(voiceLabel("en-US-AndrewMultilingualNeural")).toBe(
      "Andrew (en-US, multilingual)",
    );
    expect(voiceLabel("ar-AE-HamdanNeural")).toBe("Hamdan (ar-AE)");
    expect(voiceLabel("en-US-Ava:DragonHDLatestNeural")).toBe(
      "en-US-Ava:DragonHDLatestNeural",
    );
    expect(AZURE_SUGGESTIONS.en[0]).toBe("en-US-AndrewMultilingualNeural");
    expect(AZURE_SUGGESTIONS.ar[0]).toBe("ar-AE-HamdanNeural");
  });

  it("voice errors have their own wording, others reuse the key wording", () => {
    expect(voiceErrorKey("no_voice")).toBe("voice.errNoVoice");
    expect(voiceErrorKey("auth")).toBe("settings.errAuth");
    expect(voiceErrorKey(undefined)).toBe("settings.errFailed");
  });

  it("every key it can show exists in English and Arabic", () => {
    initI18n("en");
    for (const lng of ["en", "ar"]) {
      for (const key of ALL_KEYS) {
        expect(i18n.exists(key, { lng }), `${lng}:${key}`).toBe(true);
      }
    }
  });
});
