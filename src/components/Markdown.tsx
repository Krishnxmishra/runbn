import { openUrl } from "@tauri-apps/plugin-opener";
import "katex/dist/katex.min.css";
import { AppWindow, Check, Copy, FileText, Image, Presentation, Sheet } from "lucide-react";
import { createContext, memo, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import ReactMarkdown, { type Components } from "react-markdown";
import rehypeHighlight from "rehype-highlight";
import rehypeKatex from "rehype-katex";
import remarkGfm from "remark-gfm";
import remarkMath from "remark-math";
import { asArtifact, widenDocuments, withoutFileMarks, type Artifact } from "../lib/artifacts";
import { normaliseMath } from "../lib/math";
import { useApp } from "../state";
import { RunningBunny } from "./Logo";

export function CopyButton({ text, label = "Copy" }: { text: () => string; label?: string }) {
  const [copied, setCopied] = useState(false);
  return (
    <button
      type="button"
      onClick={() => {
        void navigator.clipboard.writeText(text());
        setCopied(true);
        setTimeout(() => setCopied(false), 1500);
      }}
      className="inline-flex items-center gap-1.5 rounded-md px-1.5 py-1 text-xs text-muted transition-colors hover:text-text"
    >
      {copied ? <Check size={14} /> : <Copy size={14} />}
      {copied ? "Copied" : label}
    </button>
  );
}

function CodeBlock({ children, language }: { children: ReactNode; language: string }) {
  const block = useRef<HTMLPreElement>(null);
  return (
    <div className="overflow-hidden rounded-2xl border border-line bg-[#09090a]">
      <div className="flex items-center justify-between border-b border-line px-4 py-1 text-xs text-muted">
        {language}
        <CopyButton text={() => block.current?.innerText ?? ""} label="Copy code" />
      </div>
      <pre ref={block} className="overflow-x-auto p-4 text-[0.85rem] leading-relaxed">
        {children}
      </pre>
    </div>
  );
}

const KINDS = {
  picture: { icon: Image, making: "Drawing your picture…" },
  page: { icon: AppWindow, making: "Building your page…" },
  document: { icon: FileText, making: "Writing your document…" },
  slides: { icon: Presentation, making: "Making your slides…" },
  table: { icon: Sheet, making: "Filling in your spreadsheet…" },
};

/** Stands in for the code of a picture, page or document: progress while it's written, then a way to open it. */
function ArtifactCard({ artifact, writing }: { artifact: Artifact; writing: boolean }) {
  const { artifact: open, setArtifact } = useApp();
  const wasWriting = useRef(false);
  useEffect(() => {
    if (writing) wasWriting.current = true;
    else if (wasWriting.current) {
      wasWriting.current = false;
      setArtifact(artifact);
    }
  }, [writing, artifact, setArtifact]);

  if (writing) {
    return (
      <div role="status" className="relative overflow-hidden rounded-2xl border border-line-bright bg-[radial-gradient(20rem_8rem_at_100%_130%,#1557ff99,transparent),#0c0c0d] px-5 py-4">
        <div className="flex items-center gap-4">
          <RunningBunny className="h-12" />
          <div>
            <p className="font-semibold">{KINDS[artifact.kind].making}</p>
            <p className="text-sm text-muted tabular-nums">{artifact.code.split("\n").length} lines so far</p>
          </div>
        </div>
      </div>
    );
  }
  const Icon = KINDS[artifact.kind].icon;
  const current = open?.code === artifact.code;
  return (
    <button
      type="button"
      onClick={() => setArtifact(current ? null : artifact)}
      aria-pressed={current}
      className={`flex w-full items-center gap-4 rounded-2xl border bg-navy px-4 py-3 text-left transition-colors hover:bg-raised ${current ? "border-sky" : "border-line-bright"}`}
    >
      <Icon size={22} className="text-cyan" aria-hidden />
      <span className="min-w-0 flex-1">
        <span className="block truncate font-semibold">{artifact.title}</span>
        <span className="block text-sm text-muted">{current ? "Open on the right" : "Click to open"}</span>
      </span>
    </button>
  );
}

const Source = createContext({ text: "", live: false });

const components: Components = {
  pre: function Pre({ children, node }) {
    const { text, live } = useContext(Source);
    const code = node?.children[0];
    const names = code?.type === "element" ? code.properties.className : [];
    const language = (Array.isArray(names) ? names.map(String).find((n) => n.startsWith("language-")) : undefined)?.slice(9) ?? "text";
    const block = text.slice(node?.position?.start.offset ?? 0, node?.position?.end.offset ?? 0);
    const body = block.replace(/^\s*[`~]{3,}[^\n]*\n?/, "");
    const closed = /\n\s*[`~]{3,}\s*$/.test(block);
    const artifact = useMemo(() => asArtifact(language.toLowerCase(), body.replace(/\n?\s*[`~]{3,}\s*$/, "")), [language, body]);
    if (artifact) return <ArtifactCard artifact={artifact} writing={live && !closed} />;
    return <CodeBlock language={language}>{children}</CodeBlock>;
  },
  a: ({ href, children }) => (
    <a
      href={href}
      onClick={(e) => {
        e.preventDefault();
        if (href?.startsWith("https://")) void openUrl(href);
      }}
    >
      {children}
    </a>
  ),
};

export const Markdown = memo(function Markdown({ text, live = false }: { text: string; live?: boolean }) {
  const source = useMemo(() => ({ text: widenDocuments(normaliseMath(withoutFileMarks(text))), live }), [text, live]);
  return (
    <Source.Provider value={source}>
      <div className="prose selectable">
        <ReactMarkdown
          remarkPlugins={[remarkGfm, [remarkMath, { singleDollarTextMath: false }]]}
          rehypePlugins={[[rehypeKatex, { throwOnError: false, errorColor: "#9c9ca3" }], [rehypeHighlight, { detect: false }]]}
          // Remote pictures would contact other servers, so they are never loaded.
          disallowedElements={["img"]}
          components={components}
        >
          {source.text}
        </ReactMarkdown>
      </div>
    </Source.Provider>
  );
});
