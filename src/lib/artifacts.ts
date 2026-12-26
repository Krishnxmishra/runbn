export interface Artifact {
  kind: "picture" | "page" | "document" | "table" | "slides";
  title: string;
  code: string;
}

/** Decides whether a code block is something to show rather than code to read. */
export function asArtifact(language: string, code: string): Artifact | null {
  const source = code.trim();
  const drawing = /^(<\?xml[^>]*>\s*)?(<!--[\s\S]*?-->\s*)?(<!doctype svg[^>]*>\s*)?<svg[\s>]/i.test(source);
  if (["svg", "xml", "html"].includes(language) && drawing) return { kind: "picture", title: titleOf(source) ?? "Picture", code: source };
  const page = /<(!doctype html|html|body|script|style|canvas|svg)[\s>]/i.test(source);
  if (language === "html" && page) return { kind: "page", title: titleOf(source) ?? "Page", code: source };
  // Smaller models often call a document Markdown.
  const written = ["markdown", "md"].includes(language) && /^#\s/.test(source) && source.length > 300;
  if (DOCUMENT.includes(language) || written) return asDocument(source);
  if (SLIDES.includes(language)) return { kind: "slides", title: headingIn(source) || "Presentation", code: source };
  if (TABLE.includes(language)) return { kind: "table", title: "Spreadsheet", code: source };
  return null;
}

const DOCUMENT = ["document", "doc", "docx", "word", "pdf"];
const SLIDES = ["slides", "slide", "presentation", "powerpoint", "pptx"];
const TABLE = ["csv", "tsv", "excel", "xlsx", "spreadsheet"];

export function asDocument(source: string): Artifact {
  return { kind: "document", title: headingIn(source) || "Document", code: source };
}

const headingIn = (source: string) => /^#{1,3}\s+(.+)$/m.exec(source)?.[1].replace(/[*_`]/g, "").trim().slice(0, 80);

/** The same thing after its text was edited. */
export function edited(artifact: Artifact, code: string): Artifact {
  const title = artifact.kind === "document" || artifact.kind === "slides" ? headingIn(code) : undefined;
  return { ...artifact, code, title: title || artifact.title };
}

/**
 * Code inside a document would end it early, since both use the same marks. This gives the
 * document longer marks, which Markdown allows for exactly this.
 */
export function widenDocuments(text: string): string {
  const lines = text.split("\n");
  let start = -1;
  let inside = false;
  lines.forEach((line, i) => {
    const fence = /^\s*```(?!`)\s*([\w+#-]*)\s*$/.exec(line);
    if (!fence) return;
    if (start < 0) {
      if ([...DOCUMENT, "markdown", "md"].includes(fence[1].toLowerCase())) start = i;
      else inside = !!fence[1] || !inside;
    } else if (fence[1]) inside = true;
    else if (inside) inside = false;
    else {
      lines[start] = lines[start].replace("```", "``````");
      lines[i] = "``````";
      start = -1;
    }
  });
  if (start >= 0) lines[start] = lines[start].replace("```", "``````");
  return lines.join("\n");
}

/** The finished document, table or presentation in an answer. */
export function artifactIn(text: string): Artifact | null {
  for (const [, , language, code] of widenDocuments(withoutFileMarks(text)).matchAll(/^(`{3,})([\w+#-]*)[ \t]*\n([\s\S]*?)\n\1[ \t]*$/gm)) {
    const artifact = asArtifact(language.toLowerCase(), code);
    if (artifact && ["document", "table", "slides"].includes(artifact.kind)) return artifact;
  }
  return null;
}

/** Files are handed to models between <file> marks, which they sometimes copy into the answer. */
export function withoutFileMarks(text: string): string {
  if (!/<\/?file\b/.test(text)) return text;
  return text.replace(/\n?<\/file>\s*```\s*$/, "").replace(/^<\/?file(\s+name="[^"\n]*")?>[ \t]*\n?/gm, "");
}

function titleOf(source: string) {
  const title = source.match(/<title[^>]*>([^<]{1,80})<\/title>/i)?.[1].trim();
  return title || undefined;
}

/** The page to load in the preview. Drawings are centred and scaled to fit. */
export async function pageFor({ kind, code }: Artifact): Promise<string> {
  if (kind === "page") return code;
  if (kind === "document") return (await import("./page")).documentPage(code);
  if (kind === "slides") return (await import("./page")).slidesPage(code);
  if (kind === "table") return (await import("./page")).tablePage(code);
  const svg = code.slice(code.search(/<svg[\s>]/i));
  return `<!doctype html><meta charset="utf-8"><style>html,body{height:100%;margin:0;background:#fff}body{display:grid;place-items:center;padding:24px;box-sizing:border-box}svg{max-width:100%;max-height:100%;width:100%;height:100%}</style>${svg}`;
}

export function baseName({ title }: Artifact): string {
  return title.replace(/[^\p{L}\p{N} _-]/gu, "").replace(/ +/g, " ").trim().slice(0, 60) || "runbn";
}
