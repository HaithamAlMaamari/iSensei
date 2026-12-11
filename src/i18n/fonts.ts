// Bundled Arabic font. IBM Plex Sans Arabic (SIL OFL 1.1), Arabic glyphs only:
// Arabic text always renders in Plex, Latin text stays in Segoe UI. Loaded from
// the app bundle, never from the network.

import ar400 from "@fontsource/ibm-plex-sans-arabic/files/ibm-plex-sans-arabic-arabic-400-normal.woff2";
import ar600 from "@fontsource/ibm-plex-sans-arabic/files/ibm-plex-sans-arabic-arabic-600-normal.woff2";
import "./fonts.css";

/** Family name used in fonts.css. */
export const ARABIC_FAMILY = "iSensei Arabic";

const ARABIC_RANGE =
  "U+0600-06FF,U+0750-077F,U+0870-088E,U+0890-0891,U+0897-08E1,U+08E3-08FF,U+200C-200E,U+2010-2011,U+204F,U+2E41,U+FB50-FDFF,U+FE70-FE74,U+FE76-FEFC,U+102E0-102FB,U+10E60-10E7E,U+10EC2-10EC4,U+10EFC-10EFF,U+1EE00-1EE03,U+1EE05-1EE1F,U+1EE21-1EE22,U+1EE24,U+1EE27,U+1EE29-1EE32,U+1EE34-1EE37,U+1EE39,U+1EE3B,U+1EE42,U+1EE47,U+1EE49,U+1EE4B,U+1EE4D-1EE4F,U+1EE51-1EE52,U+1EE54,U+1EE57,U+1EE59,U+1EE5B,U+1EE5D,U+1EE5F,U+1EE61-1EE62,U+1EE64,U+1EE67-1EE6A,U+1EE6C-1EE72,U+1EE74-1EE77,U+1EE79-1EE7C,U+1EE7E,U+1EE80-1EE89,U+1EE8B-1EE9B,U+1EEA1-1EEA3,U+1EEA5-1EEA9,U+1EEAB-1EEBB,U+1EEF0-1EEF1";

/** Register the Arabic font. Call once per window. */
export function loadFonts(): void {
  if (typeof FontFace === "undefined") return;
  for (const [url, weight] of [
    [ar400, "400"],
    [ar600, "600"],
  ] as const) {
    const face = new FontFace(ARABIC_FAMILY, `url(${url}) format("woff2")`, {
      weight,
      unicodeRange: ARABIC_RANGE,
      display: "swap",
    });
    document.fonts.add(face);
    face.load().catch(() => {});
  }
}
