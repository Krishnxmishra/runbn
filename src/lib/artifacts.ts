export interface Artifact {
  kind: "picture" | "page";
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
  return null;
}

function titleOf(source: string) {
  const title = source.match(/<title[^>]*>([^<]{1,80})<\/title>/i)?.[1].trim();
  return title || undefined;
}

/** The document to load in the preview. Drawings are centred and scaled to fit. */
export function documentFor({ kind, code }: Artifact): string {
  if (kind === "page") return code;
  const svg = code.slice(code.search(/<svg[\s>]/i));
  return `<!doctype html><meta charset="utf-8"><style>html,body{height:100%;margin:0;background:#fff}body{display:grid;place-items:center;padding:24px;box-sizing:border-box}svg{max-width:100%;max-height:100%;width:100%;height:100%}</style>${svg}`;
}

export function fileName({ kind, title }: Artifact): string {
  const name = title.replace(/[^\p{L}\p{N} _-]/gu, "").trim().slice(0, 60) || "runbn";
  return `${name}.${kind === "picture" ? "svg" : "html"}`;
}
