import { getDocument, GlobalWorkerOptions } from "pdfjs-dist";
import worker from "pdfjs-dist/build/pdf.worker.min.mjs?url";

GlobalWorkerOptions.workerSrc = worker;

// Needed to read many Chinese, Japanese and Korean PDFs. They come with the app.
const tables = import.meta.glob<string>("/node_modules/pdfjs-dist/cmaps/*.bcmap", { query: "?url", import: "default", eager: true });

class LocalFiles {
  async fetch({ filename }: { filename: string }) {
    const address = tables[`/node_modules/pdfjs-dist/cmaps/${filename}`] ?? tables[`/node_modules/pdfjs-dist/cmaps/${filename}.bcmap`];
    if (!address) throw new Error(`No ${filename}`);
    return new Uint8Array(await (await fetch(address)).arrayBuffer());
  }
}

const MAX_TEXT = 2_000_000;

/** The text of a PDF with its page numbers. */
export async function readPdf(name: string, data: Uint8Array): Promise<{ text: string; cut: boolean }> {
  const task = getDocument({ data, BinaryDataFactory: LocalFiles, cMapUrl: "cmaps/", useWorkerFetch: false, disableFontFace: true, stopAtErrors: false });
  try {
    const pdf = await task.promise;
    let text = "";
    let words = false;
    let cut = false;
    for (let number = 1; number <= pdf.numPages && !cut; number++) {
      const page = await pdf.getPage(number);
      const { items } = await page.getTextContent();
      // The size most of the text has. Short lines in a larger size are headings.
      const sizes = new Map<number, number>();
      for (const item of items) if ("str" in item) sizes.set(Math.round(item.height), (sizes.get(Math.round(item.height)) ?? 0) + item.str.length);
      sizes.delete(0);
      const usual = [...sizes].sort((a, b) => b[1] - a[1])[0]?.[0] ?? 0;
      let body = "";
      let bottom: number | undefined;
      for (const item of items) {
        if (!("str" in item)) continue;
        const [, , , , , y] = item.transform as number[];
        // A gap larger than a line starts a new paragraph.
        if (bottom !== undefined && item.str && bottom - y > item.height * 1.9 && item.height) body = `${body.trimEnd()}\n\n`;
        const starts = !body || body.endsWith("\n");
        if (starts && item.str.trim() && item.str.length < 120 && item.height > usual * 1.15 + 0.5) body += "## ";
        body += item.str + (item.hasEOL ? "\n" : "");
        if (item.str.trim()) bottom = y;
      }
      page.cleanup();
      if (body.trim()) {
        words = true;
        text += `[Page ${number}]\n${body.trim()}\n\n`;
      }
      cut = text.length > MAX_TEXT;
    }
    if (!words) throw new Error(`${name} has no text in it. It may be a scan, and the models in runbn can only read text.`);
    return { text: text.slice(0, MAX_TEXT).trim(), cut };
  } catch (error) {
    if (error instanceof Error && error.name === "PasswordException") throw new Error(`${name} is protected by a password. Save a copy without one first.`);
    if (error instanceof Error && error.message.startsWith(name)) throw error;
    console.error(error);
    throw new Error(`${name} couldn't be read. It may be damaged.`);
  } finally {
    void task.destroy();
  }
}
