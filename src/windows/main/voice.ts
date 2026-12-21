// Voice settings logic (v0.1.3): plain functions over what `voice_settings`
// reports, tested in voice.test.ts. Mirrors the sidecar's `voice.config`.

import { errorKey } from "./settings";

export const ENGINES = ["auto", "builtin", "azure", "elevenlabs"] as const;
export type Engine = (typeof ENGINES)[number];
export type CloudEngine = "azure" | "elevenlabs";
export type VoiceLang = "en" | "ar";

export interface SystemVoice {
  name: string;
  language: string;
}

export interface VoiceInfo {
  source: string;
  enabled: boolean;
  engine: Engine;
  azure: { region: string; voices: Record<VoiceLang, string> };
  elevenlabs: { model: string; voices: Record<VoiceLang, string> };
  builtin: { voices: Record<VoiceLang, string> };
  /** Keychain entry names for the cloud keys. */
  keys: Record<CloudEngine, string>;
  /** Which cloud keys are saved. */
  stored: Record<CloudEngine, boolean>;
  local_only: boolean;
  system: { platform: string; voices: SystemVoice[] };
}

/** The settings the screen edits; sent to `voice_save` as `changes`. */
export interface VoiceEdits {
  enabled: boolean;
  engine: Engine;
  azure: { region: string; voice_en: string; voice_ar: string };
  elevenlabs: { model: string; voice_en: string; voice_ar: string };
  builtin: { voice_en: string; voice_ar: string };
}

export function editsFrom(v: VoiceInfo): VoiceEdits {
  return {
    enabled: v.enabled,
    engine: v.engine,
    azure: {
      region: v.azure.region,
      voice_en: v.azure.voices.en,
      voice_ar: v.azure.voices.ar,
    },
    elevenlabs: {
      model: v.elevenlabs.model,
      voice_en: v.elevenlabs.voices.en,
      voice_ar: v.elevenlabs.voices.ar,
    },
    builtin: { voice_en: v.builtin.voices.en, voice_ar: v.builtin.voices.ar },
  };
}

/**
 * Azure's region name as the service wants it: "UAE North" or "uae-north"
 * becomes "uaenorth".
 */
export function cleanRegion(region: string): string {
  return region.toLowerCase().replace(/[\s-]+/g, "");
}

/**
 * Why Azure can't be used with this region, as a string key, or null when it
 * looks right. Checked before a test or a key is sent.
 */
export function regionProblem(region: string): string | null {
  const r = cleanRegion(region);
  if (!r) return "voice.regionMissing";
  if (!/^[a-z][a-z0-9]{1,30}$/.test(r)) return "voice.regionInvalid";
  return null;
}

/**
 * Azure voices worth trying, offered as suggestions beside the voice boxes.
 * Any other Azure voice name can still be typed.
 */
export const AZURE_SUGGESTIONS: Record<VoiceLang, string[]> = {
  en: [
    "en-US-AvaNeural",
    "en-US-AndrewNeural",
    "en-US-EmmaNeural",
    "en-US-BrianNeural",
    "en-US-AvaMultilingualNeural",
    "en-US-AndrewMultilingualNeural",
    "en-GB-SoniaNeural",
    "en-GB-RyanNeural",
  ],
  ar: [
    "ar-AE-FatimaNeural",
    "ar-AE-HamdanNeural",
    "ar-SA-ZariyahNeural",
    "ar-SA-HamedNeural",
    "ar-OM-AyshaNeural",
    "ar-OM-AbdullahNeural",
    "ar-EG-SalmaNeural",
    "ar-EG-ShakirNeural",
  ],
};

/** Trim the free-text fields; the region is a lowercase name such as "uaenorth". */
export function cleanEdits(e: VoiceEdits): VoiceEdits {
  const trim = <T extends Record<string, string>>(o: T): T =>
    Object.fromEntries(Object.entries(o).map(([k, v]) => [k, v.trim()])) as T;
  return {
    ...e,
    azure: { ...trim(e.azure), region: cleanRegion(e.azure.region) },
    elevenlabs: trim(e.elevenlabs),
    builtin: trim(e.builtin),
  };
}

export function isDirty(v: VoiceInfo, e: VoiceEdits): boolean {
  return JSON.stringify(cleanEdits(e)) !== JSON.stringify(editsFrom(v));
}

/**
 * The voice that will actually speak with these settings, as the sidecar
 * chooses it: local-only mode keeps everything on the computer; Auto means
 * Azure when its key and region are set, else ElevenLabs when its key is set,
 * else the computer's own voice.
 */
export function activeEngine(
  v: VoiceInfo,
  e: VoiceEdits,
): "builtin" | CloudEngine {
  if (v.local_only) return "builtin";
  if (e.engine !== "auto") return e.engine;
  if (v.stored.azure && cleanRegion(e.azure.region)) return "azure";
  if (v.stored.elevenlabs) return "elevenlabs";
  return "builtin";
}

/** Does the computer have its own voice for this language (`ar` matches `ar-SA`)? */
export function hasSystemVoice(v: VoiceInfo, lang: VoiceLang): boolean {
  return systemVoicesFor(v, lang).length > 0;
}

export function systemVoicesFor(v: VoiceInfo, lang: VoiceLang): SystemVoice[] {
  return v.system.voices.filter((s) => {
    const tag = s.language.toLowerCase();
    return tag === lang || tag.startsWith(`${lang}-`);
  });
}

/**
 * Arabic answers would go unheard with the saved settings: voice on, the
 * computer's own voice speaks, and Windows has no Arabic voice.
 */
export function arabicUnheard(
  v: VoiceInfo,
  e: VoiceEdits = editsFrom(v),
): boolean {
  const engine = activeEngine(v, e);
  // ElevenLabs has no Arabic voice until the user pastes one.
  const arabic =
    engine === "elevenlabs" && !e.elevenlabs.voice_ar.trim()
      ? "builtin"
      : engine;
  return (
    e.enabled &&
    v.system.platform === "windows" &&
    arabic === "builtin" &&
    !hasSystemVoice(v, "ar")
  );
}

/** Company names are the same in every language. */
export function engineName(e: CloudEngine): string {
  return e === "azure" ? "Microsoft Azure" : "ElevenLabs";
}

/** Where each voice company hands out keys; opened by `open_key_page`. */
export const VOICE_KEY_PAGES: Record<CloudEngine, string> = {
  azure: "azure-speech",
  elevenlabs: "elevenlabs",
};

const VOICE_ERRORS: Record<string, string> = {
  no_voice: "voice.errNoVoice",
  not_supported: "voice.errNotSupported",
  config: "voice.errConfig",
  bad_request: "voice.errBadRequest",
  local_only: "voice.errLocalOnly",
};

/** Wording for a failed voice test or save. Pass `{ provider }` when translating. */
export function voiceErrorKey(code: string | undefined): string {
  return (code && VOICE_ERRORS[code]) || errorKey(code);
}

/** The sentence the Test buttons read, looked up in the language being tested. */
export const SAMPLE_KEY = "voice.sample";

/** Every string key this file can produce, for the test that checks they exist. */
export const ALL_KEYS: string[] = [
  ...Object.values(VOICE_ERRORS),
  SAMPLE_KEY,
  "voice.regionMissing",
  "voice.regionInvalid",
];
