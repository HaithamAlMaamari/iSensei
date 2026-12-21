// Bundled fonts, both SIL OFL 1.1 and drawn as one family: IBM Plex Sans Arabic
// for Arabic letters and IBM Plex Sans for Latin, so both languages share one
// look. Loaded from the app bundle, never from the network. Anything they don't
// cover falls through to Segoe UI.

import ar400 from "@fontsource/ibm-plex-sans-arabic/files/ibm-plex-sans-arabic-arabic-400-normal.woff2";
import ar600 from "@fontsource/ibm-plex-sans-arabic/files/ibm-plex-sans-arabic-arabic-600-normal.woff2";
import la400 from "@fontsource/ibm-plex-sans/files/ibm-plex-sans-latin-400-normal.woff2";
import la500 from "@fontsource/ibm-plex-sans/files/ibm-plex-sans-latin-500-normal.woff2";
import la600 from "@fontsource/ibm-plex-sans/files/ibm-plex-sans-latin-600-normal.woff2";
import "./fonts.css";

/** Family names used in fonts.css. */
export const ARABIC_FAMILY = "iSensei Arabic";
export const LATIN_FAMILY = "iSensei Latin";

/** The range of the Latin file (Fontsource's "latin" subset). */
const LATIN_RANGE =
  "U+0000-00FF,U+0131,U+0152-0153,U+02BB-02BC,U+02C6,U+02DA,U+02DC,U+0304,U+0308,U+0329,U+2000-206F,U+20AC,U+2122,U+2191,U+2193,U+2212,U+2215,U+FEFF,U+FFFD";

const ARABIC_RANGE =
  "U+0600-06FF,U+0750-077F,U+0870-088E,U+0890-0891,U+0897-08E1,U+08E3-08FF,U+200C-200E,U+2010-2011,U+204F,U+2E41,U+FB50-FDFF,U+FE70-FE74,U+FE76-FEFC,U+102E0-102FB,U+10E60-10E7E,U+10EC2-10EC4,U+10EFC-10EFF,U+1EE00-1EE03,U+1EE05-1EE1F,U+1EE21-1EE22,U+1EE24,U+1EE27,U+1EE29-1EE32,U+1EE34-1EE37,U+1EE39,U+1EE3B,U+1EE42,U+1EE47,U+1EE49,U+1EE4B,U+1EE4D-1EE4F,U+1EE51-1EE52,U+1EE54,U+1EE57,U+1EE59,U+1EE5B,U+1EE5D,U+1EE5F,U+1EE61-1EE62,U+1EE64,U+1EE67-1EE6A,U+1EE6C-1EE72,U+1EE74-1EE77,U+1EE79-1EE7C,U+1EE7E,U+1EE80-1EE89,U+1EE8B-1EE9B,U+1EEA1-1EEA3,U+1EEA5-1EEA9,U+1EEAB-1EEBB,U+1EEF0-1EEF1";

/** Register the bundled fonts. Call once per window. */
export function loadFonts(): void {
  if (typeof FontFace === "undefined") return;
  for (const [family, url, weight, unicodeRange] of [
    [ARABIC_FAMILY, ar400, "400", ARABIC_RANGE],
    [ARABIC_FAMILY, ar600, "600", ARABIC_RANGE],
    [LATIN_FAMILY, la400, "400", LATIN_RANGE],
    [LATIN_FAMILY, la500, "500", LATIN_RANGE],
    [LATIN_FAMILY, la600, "600", LATIN_RANGE],
  ] as const) {
    const face = new FontFace(family, `url(${url}) format("woff2")`, {
      weight,
      unicodeRange,
      display: "swap",
    });
    document.fonts.add(face);
    face.load().catch(() => {});
  }
}
