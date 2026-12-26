export interface Slide {
  title: string;
  /** Points and paragraphs, or a table. */
  points: { text: string; level: number; bullet: boolean }[];
  table?: string[][];
  notes?: string;
}

const FULL = 9;

/** Reads slides written as Markdown: a "# title" starts each one. Crowded slides are continued on another. */
export function parseSlides(source: string): Slide[] {
  const slides: Slide[] = [];
  let slide: Slide | undefined;
  for (const line of source.split("\n")) {
    const title = /^\s*#{1,3}\s+(.+)$/.exec(line)?.[1];
    if (title) {
      slide = { title: title.replace(/^slide \d+\s*[:.–-]\s*/i, ""), points: [] };
      slides.push(slide);
      continue;
    }
    const text = line.trim();
    if (!text || /^([-*_]\s*){3,}$/.test(text)) continue;
    if (!slide) slides.push((slide = { title: "", points: [] }));
    const note = /^(?:>|(?:speaker )?notes?:)\s*(.*)$/i.exec(text);
    if (note) slide.notes = [slide.notes, note[1]].filter(Boolean).join("\n");
    else if (text.startsWith("|")) {
      const cells = text.replace(/^\||\|$/g, "").split("|").map((cell) => cell.trim());
      if (!cells.every((cell) => /^:?-+:?$/.test(cell))) (slide.table ??= []).push(cells);
    } else {
      const point = /^(\s*)(?:[-*+•]|\d+[.)])\s+(.*)$/.exec(line);
      slide.points.push({ text: point ? point[2] : text, level: point && point[1].length >= 2 ? 1 : 0, bullet: !!point });
    }
  }
  return slides.flatMap((s) => {
    const rest = s.points.slice(FULL);
    if (!rest.length) return [s];
    const more: Slide[] = [];
    for (let i = 0; i < rest.length; i += FULL) more.push({ title: `${s.title} (continued)`, points: rest.slice(i, i + FULL) });
    return [{ ...s, points: s.points.slice(0, FULL) }, ...more];
  });
}

/** Splits "**bold** and *slanted*" into pieces. */
export function pieces(text: string): { text: string; bold?: boolean; italic?: boolean }[] {
  return text
    .split(/(\*\*[^*]+\*\*|__[^_]+__|\*[^*\s][^*]*\*|`[^`]+`)/)
    .filter(Boolean)
    .map((part) => {
      if (/^(\*\*|__)/.test(part)) return { text: part.slice(2, -2), bold: true };
      if (/^\*[^*]/.test(part) && part.endsWith("*") && part.length > 2) return { text: part.slice(1, -1), italic: true };
      if (/^`.+`$/.test(part)) return { text: part.slice(1, -1) };
      return { text: part };
    });
}
