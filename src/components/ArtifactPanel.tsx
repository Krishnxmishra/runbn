import { Download, RotateCw, X } from "lucide-react";
import { useEffect, useState } from "react";
import { api } from "../lib/api";
import { documentFor, fileName } from "../lib/artifacts";
import { useApp } from "../state";
import { CopyButton } from "./Markdown";
import { IconButton } from "./ui";

/** Shows a picture or page the AI made, in a sandbox with no access to the app or the internet. */
export function ArtifactPanel() {
  const { artifact, setArtifact, setNotice } = useApp();
  const [tab, setTab] = useState<"preview" | "code">("preview");
  const [address, setAddress] = useState("");
  const [round, setRound] = useState(0);

  useEffect(() => {
    if (!artifact) return;
    let current = true;
    setTab("preview");
    api
      .preview(documentFor(artifact))
      .then((url) => current && setAddress(url))
      .catch((error) => setNotice(String(error)));
    return () => {
      current = false;
    };
  }, [artifact, setNotice]);

  if (!artifact) return null;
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
              {key === "preview" ? "Preview" : "Code"}
            </button>
          ))}
        </div>
        {tab === "preview" ? (
          <IconButton label="Play again" onClick={() => setRound(round + 1)}>
            <RotateCw size={16} />
          </IconButton>
        ) : (
          <CopyButton text={() => artifact.code} />
        )}
        <IconButton
          label="Save to Downloads"
          onClick={() =>
            void api
              .saveArtifact(fileName(artifact), artifact.code)
              .then((name) => setNotice(`Saved to Downloads as ${name}`))
              .catch((error) => setNotice(String(error)))
          }
        >
          <Download size={17} />
        </IconButton>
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
