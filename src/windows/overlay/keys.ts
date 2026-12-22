// Shortcut names shown inside sentences. Isolated left-to-right, so an Arabic
// sentence keeps the order of the keys. The shortcuts are set in the Rust core.
export const guideKeys = (next: string) => ({
  next: `\u2066${next}\u2069`,
  stop: "\u2066Ctrl+Shift+Space\u2069",
});
