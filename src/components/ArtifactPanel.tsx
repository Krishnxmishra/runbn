import { Download, RotateCw, X } from "lucide-react";
import { useEffect, useState } from "react";
import { api } from "../lib/api";
import { baseName, pageFor, type Artifact } from "../lib/artifacts";
import { useApp } from "../state";
import { CopyButton } from "./Markdown";
import { IconButton } from "./ui";

// North America prints on Letter, everyone else on A4.
const letter = /-(US|CA|MX|PH)$/.test(navigator.language);

/** The ways to save something, by the name on the button. Each returns the file name it used. */
function formats(artifact: Artifact): Record<string, () => Promise<string>> {
  const name = baseName(artifact);
  switch (artifact.kind) {
    case "document":
      return {
        Word: async () => api.saveDocument(`${name}.docx`, await (await import("../lib/word")).wordFile(artifact.code, artifact.title, letter)),
        PDF: async () => api.savePdf(name, await pageFor(artifact), letter),
      };
    case "table":
      return {
        Excel: async () => {
          const { parseTable, toCells } = await import("../lib/table");
          return api.saveWorkbook(name, toCells(parseTable(artifact.code)));
        },
      };
    default:
      return { Save: () => api.saveArtifact(`${name}.${artifact.kind === "picture" ? "svg" : "html"}`, artifact.code) };
  }
}

/** Shows a picture, page or document the AI made, in a sandbox with no access to the app or the internet. */
export function ArtifactPanel() {
  const { artifact, setArtifact, setNotice } = useApp();
  const [tab, setTab] = useState<"preview" | "code">("preview");
  const [address, setAddress] = useState("");
  const [round, setRound] = useState(0);
  const [saving, setSaving] = useState("");

  useEffect(() => {
    if (!artifact) return;
    let current = true;
    setTab("preview");
    pageFor(artifact)
      .then(api.preview)
      .then((url) => current && setAddress(url))
      .catch((error) => setNotice(String(error)));
    return () => {
      current = false;
    };
  }, [artifact, setNotice]);

  if (!artifact) return null;
  const plays = artifact.kind === "page" || artifact.kind === "picture";
  const save = async (format: string, make: () => Promise<string>) => {
    setSaving(format);
    try {
      setNotice(`Saved to Downloads as ${await make()}`);
    } catch (error) {
      setNotice(error instanceof Error ? error.message : String(error));
    } finally {
      setSaving("");
    }
  };
  return (
    <section
      aria-label={artifact.title}
      className="appear flex h-full w-[48%] shrink-0 flex-col border-l border-line bg-navy max-[1100px]:absolute max-[1100px]:inset-0 max-[1100px]:z-10 max-[1100px]:w-full"
    >
      <header className="flex h-14 shrink-0 items-center gap-1 border-b border-line pr-3 pl-5">
        <h2 className="min-w-0 flex-1 truncate font-semibold">{artifact.title}</h2>
        <div className="mr-1 flex rounded-full bg-raised p-0.5" role="group" aria-label="View">
          {(["preview", "code"] as const).map((key) => (
            <button
              key={key}
              type="button"
              aria-pressed={tab === key}
              onClick={() => setTab(key)}
              className={`h-7 rounded-full px-3 text-sm font-medium ${tab === key ? "bg-white text-black" : "text-muted hover:text-text"}`}
            >
              {key === "preview" ? "Preview" : plays ? "Code" : "Text"}
            </button>
          ))}
        </div>
        {tab === "preview" && plays ? (
          <IconButton label="Play again" onClick={() => setRound(round + 1)}>
            <RotateCw size={16} />
          </IconButton>
        ) : (
          tab === "code" && <CopyButton text={() => artifact.code} />
        )}
        {Object.entries(formats(artifact)).map(([format, make]) => (
          <button
            key={format}
            type="button"
            disabled={!!saving}
            title="Save to Downloads"
            onClick={() => void save(format, make)}
            className="inline-flex h-8 items-center gap-1.5 rounded-full px-3 text-sm font-medium text-muted transition-colors hover:bg-raised hover:text-text disabled:opacity-60"
          >
            <Download size={15} /> {saving === format ? "Saving…" : format}
          </button>
        ))}
        <IconButton label="Close" onClick={() => setArtifact(null)}>
          <X size={18} />
        </IconButton>
      </header>
      {tab === "code" ? (
        <pre className="selectable min-h-0 flex-1 overflow-auto p-5 text-[0.82rem] leading-relaxed">{artifact.code}</pre>
      ) : (
        address && <iframe key={`${address}${round}`} src={address} title={artifact.title} sandbox="allow-scripts" className="min-h-0 w-full flex-1 bg-white" />
      )}
    </section>
  );
}
