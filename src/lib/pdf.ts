import { api } from "./api";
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
/** Recognising a page takes up to a second. */
const MAX_SCANS = 200;

/** The text of a PDF with its page numbers. Pages without text are scans, which Windows can recognise. */
export async function readPdf(name: string, data: Uint8Array, onScan: (done: number, total: number) => void): Promise<{ text: string; cut: boolean }> {
  // The reader takes over what it is given, and scans need it again.
  const task = getDocument({ data: data.slice(), BinaryDataFactory: LocalFiles, cMapUrl: "cmaps/", useWorkerFetch: false, disableFontFace: true, stopAtErrors: false });
  try {
    const pdf = await task.promise;
    const pages: string[] = [];
    const scans: number[] = [];
    let length = 0;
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
      pages.push(body.trim());
      if (body.trim().length < 15) scans.push(number);
      length += body.length;
      cut = length > MAX_TEXT;
    }
    if (scans.length) {
      const chosen = scans.slice(0, MAX_SCANS);
      cut ||= scans.length > MAX_SCANS;
      onScan(0, chosen.length);
      const unlisten = await api.onScanned(onScan);
      try {
        (await api.readScans(name, data, chosen)).forEach((found, i) => {
          if (found.trim()) pages[chosen[i] - 1] = found.trim();
        });
      } catch (error) {
        // A few pages without text are no reason to refuse the rest.
        if (pages.every((page) => page.length < 15)) throw new Error(String(error));
      } finally {
        unlisten();
      }
    }
    const text = pages.map((page, i) => (page ? `[Page ${i + 1}]\n${page}\n\n` : "")).join("");
    if (!text) throw new Error(`${name} has no readable text in it.`);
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
