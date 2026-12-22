// How tall the question box must be to show everything it holds. The window
// starts small and grows for a long answer, so "Open setup" never ends up
// below the edge. Rust keeps the result within bounds (`fit_question_box`).

export interface BoxMeasure {
  /** The window's current inner height. */
  viewport: number;
  /** Empty room below the last row, inside the box; negative when rows run past it. */
  free: number;
  /** Answer text cut off by its scroll area. */
  hidden: number;
}

/** The height that fits the content exactly, in whole CSS pixels. */
export function neededHeight(m: BoxMeasure): number {
  return Math.ceil(m.viewport - m.free + Math.max(0, m.hidden));
}

/** Reads the question box as laid out now. */
export function measureBox(box: HTMLElement): BoxMeasure {
  const style = getComputedStyle(box);
  const inner =
    box.getBoundingClientRect().bottom -
    parseFloat(style.paddingBlockEnd) -
    parseFloat(style.borderBlockEndWidth);
  const last = box.lastElementChild;
  const lines = box.querySelector<HTMLElement>(".answer .lines");
  return {
    viewport: window.innerHeight,
    free: last ? inner - last.getBoundingClientRect().bottom : 0,
    hidden: lines ? lines.scrollHeight - lines.clientHeight : 0,
  };
}
