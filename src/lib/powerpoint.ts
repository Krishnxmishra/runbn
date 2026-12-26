import PptxGenJS from "pptxgenjs";
import { parseSlides, pieces } from "./slides";

const INK = "1B1B1D";
const BLUE = "2563EB";

/** Builds a PowerPoint file with real titles, points and tables, so it can be edited as usual. */
export async function powerPointFile(source: string, title: string): Promise<Uint8Array> {
  const file = new PptxGenJS();
  file.layout = "LAYOUT_WIDE";
  file.title = title;
  file.author = "runbn";
  file.theme = { headFontFace: "Segoe UI Semibold", bodyFontFace: "Segoe UI" };
  file.defineSlideMaster({
    title: "Opening",
    background: { color: "0C0C0D" },
    objects: [
      { rect: { x: 0, y: 0, w: 0.22, h: 7.5, fill: { color: BLUE } } },
      { placeholder: { options: { name: "title", type: "title", x: 1, y: 2.1, w: 11.3, h: 1.9, fontSize: 44, bold: true, color: "FFFFFF", align: "left", valign: "bottom" }, text: "" } },
    ],
  });
  file.defineSlideMaster({
    title: "Content",
    background: { color: "FFFFFF" },
    objects: [
      { rect: { x: 0.75, y: 1.42, w: 0.9, h: 0.06, fill: { color: BLUE } } },
      { placeholder: { options: { name: "title", type: "title", x: 0.65, y: 0.4, w: 12, h: 0.95, fontSize: 30, bold: true, color: INK, align: "left", valign: "bottom" }, text: "" } },
    ],
    slideNumber: { x: 12.4, y: 6.95, w: 0.6, h: 0.3, fontSize: 11, color: "8A8A92", align: "right" },
  });

  parseSlides(source).forEach((content, i) => {
    const opening = i === 0 && !content.table && content.points.length <= 2;
    const slide = file.addSlide({ masterName: opening ? "Opening" : "Content" });
    slide.addText(content.title || title, { placeholder: "title" });
    if (content.notes) slide.addNotes(content.notes);
    if (content.points.length) {
      const letters = content.points.reduce((n, p) => n + p.text.length, 0);
      const size = opening ? 20 : letters > 700 || content.points.length > 7 ? 16 : letters > 420 ? 18 : 22;
      slide.addText(
        content.points.flatMap((point) => {
          const parts = pieces(point.text);
          return parts.map((part, n) => ({
            text: part.text,
            options: {
              bold: part.bold,
              italic: part.italic,
              // The settings of a paragraph belong on its first piece, and the last one ends it.
              ...(n === 0 && !opening && point.bullet ? { bullet: { indent: 18 }, indentLevel: point.level } : {}),
              breakLine: n === parts.length - 1,
            },
          }));
        }),
        opening
          ? { x: 1, y: 4.15, w: 11.3, h: 1.2, fontSize: size, color: "B9C6E6", valign: "top" }
          : { x: 0.65, y: 1.75, w: 12, h: content.table ? 1.6 : 5, fontSize: size, color: INK, valign: "top", paraSpaceAfter: 9, fit: "shrink" },
      );
    }
    if (content.table) {
      const width = Math.max(...content.table.map((row) => row.length));
      slide.addTable(
        content.table.map((row, r) =>
          Array.from({ length: width }, (_, c) => ({
            text: (row[c] ?? "").replace(/[*`]/g, ""),
            options: { bold: r === 0, fill: { color: r === 0 ? "EEF2FB" : "FFFFFF" } },
          })),
        ),
        { x: 0.75, y: content.points.length ? 3.5 : 1.85, w: 11.8, fontSize: content.table.length > 9 ? 12 : 15, color: INK, border: { type: "solid", pt: 0.75, color: "CFCFD6" }, margin: 0.08 },
      );
    }
  });
  return (await file.write({ outputType: "uint8array" })) as Uint8Array;
}
