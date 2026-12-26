import { ChevronDown, Download, RotateCw, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { api } from "../lib/api";
import { pageFor, type Artifact } from "../lib/artifacts";
import { formats } from "../lib/saving";
import { useApp } from "../state";
import { CopyButton } from "./Markdown";
import { IconButton } from "./ui";

/** One button that lists the formats, or saves right away if there is only one. */
function SaveButton({ artifact }: { artifact: Artifact }) {
  const { setNotice } = useApp();
  const [open, setOpen] = useState(false);
  const [saving, setSaving] = useState(false);
  const root = useRef<HTMLDivElement>(null);
  const choices = Object.entries(formats(artifact));

  useEffect(() => {
    if (!open) return;
    const close = (e: Event) => {
      if (e instanceof KeyboardEvent ? e.key === "Escape" : !root.current?.contains(e.target as Node)) setOpen(false);
    };
    window.addEventListener("pointerdown", close);
    window.addEventListener("keydown", close);
    // Clicks on the preview don't reach this window.
    window.addEventListener("blur", close);
    return () => {
      window.removeEventListener("pointerdown", close);
      window.removeEventListener("keydown", close);
      window.removeEventListener("blur", close);
    };
  }, [open]);

  const save = async (make: () => Promise<string>) => {
    setOpen(false);
    setSaving(true);
    try {
      setNotice(`Saved to Downloads as ${await make()}`);
    } catch (error) {
      setNotice(error instanceof Error ? error.message : String(error));
    } finally {
      setSaving(false);
    }
  };

  return (
    <div ref={root} className="relative">
      <button
        type="button"
        disabled={saving}
        aria-haspopup={choices.length > 1 ? "menu" : undefined}
        aria-expanded={choices.length > 1 ? open : undefined}
        onClick={() => (choices.length > 1 ? setOpen(!open) : void save(choices[0][1]))}
        className="inline-flex h-8 items-center gap-1.5 rounded-full px-3 text-sm font-medium text-muted transition-colors hover:bg-raised hover:text-text disabled:opacity-60"
      >
        <Download size={15} /> {saving ? "Saving…" : "Save"} {choices.length > 1 && <ChevronDown size={14} />}
      </button>
      {open && (
        <div role="menu" className="absolute top-10 right-0 z-20 w-44 rounded-2xl border border-line-bright bg-navy p-1.5 shadow-2xl shadow-black/60">
          {choices.map(([format, make]) => (
            <button key={format} type="button" role="menuitem" onClick={() => void save(make)} className="block w-full rounded-xl px-3 py-2 text-left text-sm font-medium hover:bg-raised">
              {format}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}

/** Shows a picture, page or document the AI made, in a sandbox with no access to the app or the internet. */
export function ArtifactPanel() {
  const { artifact, setArtifact, editArtifact, setNotice, view, reply } = useApp();
  const [tab, setTab] = useState<"preview" | "code">("preview");
  const [address, setAddress] = useState("");
  const [round, setRound] = useState(0);
  const [draft, setDraft] = useState("");
  const mine = useRef("");

  useEffect(() => {
    if (!artifact) return;
    let current = true;
    setDraft(artifact.code);
    // Stay where the person is writing.
    if (mine.current !== artifact.code) setTab("preview");
    pageFor(artifact)
      .then((page) => (current ? api.preview(page) : ""))
      .then((url) => current && setAddress(url))
      .catch((error) => setNotice(String(error)));
    return () => {
      current = false;
    };
  }, [artifact, setNotice]);

  if (!artifact) return null;
  const plays = artifact.kind === "page" || artifact.kind === "picture";
  const chatId = view.page === "chat" ? view.chatId : null;
  // A reply that is being written would overwrite the change.
  const editable = !plays && !!chatId && reply?.chatId !== chatId;
  const keep = () => {
    if (!editable || !draft.trim() || draft === artifact.code) return;
    mine.current = draft;
    void editArtifact(chatId, artifact, draft);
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
              onClick={() => {
                keep();
                setTab(key);
              }}
              className={`h-7 rounded-full px-3 text-sm font-medium ${tab === key ? "bg-white text-black" : "text-muted hover:text-text"}`}
            >
              {key === "preview" ? "Preview" : plays ? "Code" : "Edit"}
            </button>
          ))}
        </div>
        {tab === "preview" && plays ? (
          <IconButton label="Play again" onClick={() => setRound(round + 1)}>
            <RotateCw size={16} />
          </IconButton>
        ) : (
          tab === "code" && <CopyButton text={() => draft} />
        )}
        <SaveButton artifact={artifact} />
        <IconButton label="Close" onClick={() => setArtifact(null)}>
          <X size={18} />
        </IconButton>
      </header>
      {tab === "code" ? (
        plays ? (
          <pre className="selectable min-h-0 flex-1 overflow-auto p-5 text-[0.82rem] leading-relaxed">{artifact.code}</pre>
        ) : (
          <textarea
            aria-label="Text of the file"
            value={draft}
            readOnly={!editable}
            spellCheck
            onChange={(e) => setDraft(e.target.value)}
            onBlur={keep}
            className="selectable min-h-0 flex-1 resize-none bg-transparent p-5 text-[0.9rem] leading-relaxed outline-none"
          />
        )
      ) : (
        address && <iframe key={`${address}${round}`} src={address} title={artifact.title} sandbox="allow-scripts" className="min-h-0 w-full flex-1 bg-white" />
      )}
    </section>
  );
}
