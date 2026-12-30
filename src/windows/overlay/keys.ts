// Shortcut names shown inside sentences. Isolated left-to-right, so an Arabic
// sentence keeps the order of the keys. The shortcuts are set in the Rust core.
export const keyName = (keys: string) => `\u2066${keys}\u2069`;

export const guideKeys = (guide: { next: string; stop: string }) => ({
  next: keyName(guide.next),
  stop: keyName(guide.stop),
});
