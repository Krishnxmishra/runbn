import { ArrowUp, Check, ChevronDown, Clapperboard, FileCheck, FileText, FolderOpen, Image, Lightbulb, Paperclip, Square, X } from "lucide-react";
import { Fragment, useEffect, useLayoutEffect, useRef, useState } from "react";
import { Bunny, RunningBunny } from "../components/Logo";
import { CopyButton, Markdown } from "../components/Markdown";
import { PictureView } from "../components/PictureView";
import { Progress } from "../components/Progress";
import { Button } from "../components/ui";
import { api, chats, makesPictures, makesVideos, type Attachment, type Message } from "../lib/api";
import { artifactIn, asDocument } from "../lib/artifacts";
import { READABLE, readFile } from "../lib/reading";
import { useApp, type Reply } from "../state";
import { Mentioned } from "../components/Mentioned";

const STARTERS = [
  "Explain how a rainbow forms, like I'm ten",
  "Write a friendly email asking to move a meeting to Friday",
  "Make a monthly budget spreadsheet",
];

const PICTURE_STARTERS = [
  "A red fox sitting in fresh snow at sunrise",
  "A cosy bookshop on a rainy evening, watercolour",
  "A poster that says “Hello” in bold paper-cut letters",
];

const VIDEO_STARTERS = [
  "A red fox walking through fresh snow at sunrise",
  "Waves rolling onto a beach, seen from above",
  "A paper boat drifting down a rainy street",
];

function ModelPicker() {
  const { installed, model, setModelId, setView } = useApp();
  const [open, setOpen] = useState(false);
  const root = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!open) return;
    const close = (e: Event) => {
      if (e instanceof KeyboardEvent ? e.key === "Escape" : !root.current?.contains(e.target as Node)) setOpen(false);
    };
    window.addEventListener("pointerdown", close);
    window.addEventListener("keydown", close);
    return () => {
      window.removeEventListener("pointerdown", close);
      window.removeEventListener("keydown", close);
    };
  }, [open]);

  return (
    <div ref={root} className="relative">
      <button
        type="button"
        onClick={() => setOpen(!open)}
        aria-haspopup="menu"
        aria-expanded={open}
        aria-label={`Model: ${model?.name}`}
        className="flex h-9 items-center gap-1.5 rounded-xl px-3 text-sm font-medium text-muted transition-colors hover:bg-raised hover:text-text"
      >
        {model && makesPictures(model) && <Image size={15} />}
        {model && makesVideos(model) && <Clapperboard size={15} />} {model?.name} <ChevronDown size={15} />
      </button>
      {open && (
        <div role="menu" className="absolute bottom-11 left-0 z-10 w-72 rounded-2xl border border-line-bright bg-navy p-1.5 shadow-2xl shadow-black/60">
          {installed?.map((m) => (
            <button
              key={m.id}
              type="button"
              role="menuitemradio"
              aria-checked={m.id === model?.id}
              onClick={() => {
                setModelId(m.id);
                setOpen(false);
              }}
              className="flex w-full items-center justify-between rounded-xl px-3 py-2 text-left hover:bg-raised"
            >
              <span>
                <span className="block text-sm font-medium">{m.name}</span>
                <span className="block text-xs text-muted">{makesPictures(m) ? "Makes pictures" : makesVideos(m) ? "Makes videos" : m.creator}</span>
              </span>
              {m.id === model?.id && <Check size={16} className="text-cyan" />}
            </button>
          ))}
          <button
            type="button"
            role="menuitem"
            onClick={() => setView({ page: "models" })}
            className="mt-1 w-full rounded-xl border-t border-line px-3 py-2.5 text-left text-sm text-[#7fb1ff] hover:bg-raised"
          >
            Get more models
          </button>
        </div>
      )}
    </div>
  );
}

function Thinking({ text, active }: { text: string; active: boolean }) {
  return (
    <details className="group mb-3 text-sm text-muted">
      <summary className="inline-flex cursor-pointer list-none items-center gap-1.5 rounded-lg hover:text-text">
        <Lightbulb size={15} /> {active ? "Thinking…" : "How it got there"}
        <ChevronDown size={14} className="transition-transform group-open:rotate-180" />
      </summary>
      <div className="selectable mt-2 border-l-2 border-line pl-4 leading-relaxed whitespace-pre-wrap">{text.trim()}</div>
    </details>
  );
}

const PHASES: Partial<Record<Reply["phase"], string>> = {
  loading: "Waking up the model. The first reply takes a moment.",
  reading: "Reading…",
  saving: "Making your file…",
  searching: "Looking through runbn's models…",
};

function FileChip({ file, onRemove }: { file: { name: string; cut?: boolean }; onRemove?: () => void }) {
  return (
    <span className="inline-flex max-w-full items-center gap-2 rounded-xl border border-line-bright bg-navy py-1.5 pr-2.5 pl-3 text-sm" title={file.name}>
      <FileText size={15} className="shrink-0 text-cyan" aria-hidden />
      <span className="max-w-60 truncate">{file.name}</span>
      {file.cut && <span className="text-xs text-muted">beginning only</span>}
      {onRemove && (
        <button type="button" aria-label={`Remove ${file.name}`} onClick={onRemove} className="text-muted hover:text-text">
          <X size={14} />
        </button>
      )}
    </span>
  );
}

/** A finished file, ready to open. */
function SavedFile({ name }: { name: string }) {
  const { setNotice } = useApp();
  const open = (folder: boolean) => void api.openSaved(name, folder).catch((error) => setNotice(String(error)));
  return (
    <div className="mt-3 flex items-center gap-2 rounded-2xl border border-line-bright bg-navy py-2.5 pr-3 pl-4">
      <FileCheck size={22} className="mr-2 shrink-0 text-cyan" aria-hidden />
      <span className="min-w-0 flex-1">
        <span className="block truncate font-semibold">{name}</span>
        <span className="block text-sm text-muted">Saved to Downloads</span>
      </span>
      <button type="button" aria-label="Show in folder" title="Show in folder" onClick={() => open(true)} className="grid size-9 place-items-center rounded-xl text-muted transition-colors hover:bg-raised hover:text-text">
        <FolderOpen size={17} />
      </button>
      <Button kind="primary" onClick={() => open(false)}>
        Open
      </Button>
    </div>
  );
}

/** Any longer answer can be saved as Word or PDF, even if the model didn't make a document. */
function AsDocument({ text }: { text: string }) {
  const { setArtifact } = useApp();
  if (text.length < 200 || artifactIn(text)) return null;
  return (
    <button
      type="button"
      onClick={() => setArtifact(asDocument(text))}
      className="inline-flex items-center gap-1.5 rounded-md px-1.5 py-1 text-xs text-muted transition-colors hover:text-text"
    >
      <FileText size={14} /> Open as document
    </button>
  );
}

function Bubble({ message, phase }: { message: Message; phase?: Reply["phase"] }) {
  if (message.role === "user") {
    return (
      <div className="flex flex-col items-end gap-2">
        {message.files && (
          <div className="flex max-w-[85%] flex-wrap justify-end gap-2">
            {message.files.map((file, i) => (
              <FileChip key={i} file={file} />
            ))}
          </div>
        )}
        <div className="selectable w-fit max-w-[85%] rounded-3xl rounded-br-lg bg-raised px-5 py-3 leading-relaxed whitespace-pre-wrap">{message.content}</div>
      </div>
    );
  }
  return (
    <div className={message.picture && message.content ? "space-y-4" : undefined}>
      {message.thinking && <Thinking text={message.thinking} active={phase === "thinking"} />}
      {message.content && <Markdown text={message.content} live={!!phase} />}
      {message.picture && <PictureView picture={message.picture} />}
      {phase === "writing" && <span className="caret mt-1 inline-block h-4 w-1.5 rounded-full bg-cyan" aria-hidden />}
      {message.saved && <SavedFile name={message.saved} />}
      {!phase && message.partial && (
        <p className="mt-3 text-sm text-muted">Your files are too long to read at once, so this is based on the parts that match your question.</p>
      )}
      {!phase && message.content && (
        <div className="mt-2 -ml-1.5 flex items-center gap-1">
          <CopyButton text={() => message.content} />
          <AsDocument text={message.content} />
        </div>
      )}
    </div>
  );
}

function Composer({ onSend, busy }: { onSend: (text: string, think: boolean, files: Attachment[]) => void; busy: boolean }) {
  const { model, setNotice } = useApp();
  const [files, setFiles] = useState<Attachment[]>([]);
  const [reading, setReading] = useState(0);
  const [scan, setScan] = useState<[number, number] | null>(null);
  const [dragging, setDragging] = useState(false);
  const picker = useRef<HTMLInputElement>(null);
  const takesFiles = !!model && chats(model);
  const [text, setText] = useState("");
  const [think, setThink] = useState(false);
  const input = useRef<HTMLTextAreaElement>(null);

  useLayoutEffect(() => {
    const el = input.current;
    if (!el) return;
    el.style.height = "auto";
    el.style.height = `${Math.min(el.scrollHeight, 200)}px`;
  }, [text]);

  const add = async (chosen: File[]) => {
    if (!chosen.length) return;
    if (!takesFiles) return setNotice("Image and video models can't read files. Pick a chat model first.");
    setReading((n) => n + 1);
    for (const file of chosen) {
      try {
        const read = await readFile(file, (done, total) => setScan([done, total]));
        setFiles((now) => [...now.filter((f) => f.name !== read.name), read]);
      } catch (error) {
        setNotice(error instanceof Error ? error.message : String(error));
      }
      setScan(null);
    }
    setReading((n) => n - 1);
    input.current?.focus();
  };

  // Files can be dropped anywhere in the window. Without this, it would open them instead.
  const drop = useRef(add);
  drop.current = add;
  useEffect(() => {
    const over = (e: DragEvent) => {
      if (!e.dataTransfer?.types.includes("Files")) return;
      e.preventDefault();
      setDragging(true);
    };
    const leave = (e: DragEvent) => !e.relatedTarget && setDragging(false);
    const dropped = (e: DragEvent) => {
      setDragging(false);
      if (!e.dataTransfer?.files.length) return;
      e.preventDefault();
      void drop.current([...e.dataTransfer.files]);
    };
    window.addEventListener("dragover", over);
    window.addEventListener("dragleave", leave);
    window.addEventListener("drop", dropped);
    return () => {
      window.removeEventListener("dragover", over);
      window.removeEventListener("dragleave", leave);
      window.removeEventListener("drop", dropped);
    };
  }, []);

  const ready = !reading && (!!text.trim() || files.length > 0);
  const submit = () => {
    if (!ready || busy) return;
    onSend(text.trim() || (files.length > 1 ? "What's in these files?" : "What's in this file?"), think, files);
    setText("");
    setFiles([]);
  };

  return (
    <form
      onSubmit={(e) => {
        e.preventDefault();
        submit();
      }}
      className={`rounded-3xl border bg-navy p-2 focus-within:border-sky ${dragging ? "border-cyan" : "border-line-bright"}`}
    >
      {(files.length > 0 || reading > 0) && (
        <div className="flex flex-wrap items-center gap-2 px-2 pt-2 pb-1">
          {files.map((file) => (
            <FileChip key={file.name} file={file} onRemove={() => setFiles((now) => now.filter((f) => f !== file))} />
          ))}
          {reading > 0 && (
            <span role="status" className="px-1 text-sm text-muted">
              {scan ? `Recognising the text on scanned pages, ${scan[0]} of ${scan[1]}…` : "Reading your file…"}
            </span>
          )}
        </div>
      )}
      <textarea
        ref={input}
        autoFocus
        rows={1}
        value={text}
        onChange={(e) => setText(e.target.value)}
        onPaste={(e) => {
          // Copied text from Office comes with a picture of itself, so text wins.
          if (!e.clipboardData.files.length || e.clipboardData.types.includes("text/plain")) return;
          e.preventDefault();
          void add([...e.clipboardData.files]);
        }}
        onKeyDown={(e) => {
          if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
            e.preventDefault();
            submit();
          }
        }}
        placeholder={dragging ? "Drop your files here" : model && makesVideos(model) ? "Describe the video you want" : model && makesPictures(model) ? "Describe the picture you want" : `Message ${model?.name ?? ""}`}
        aria-label="Message"
        className="selectable block w-full resize-none bg-transparent px-3.5 pt-2.5 pb-2 leading-relaxed outline-none placeholder:text-muted"
      />
      <div className="flex items-center gap-1">
        {takesFiles && (
          <>
            <input
              ref={picker}
              type="file"
              multiple
              hidden
              accept={READABLE}
              onChange={(e) => {
                void add([...(e.target.files ?? [])]);
                e.target.value = "";
              }}
            />
            <button
              type="button"
              aria-label="Add files"
              title="Add files"
              onClick={() => picker.current?.click()}
              className="grid size-9 place-items-center rounded-xl text-muted transition-colors hover:bg-raised hover:text-text"
            >
              <Paperclip size={17} />
            </button>
          </>
        )}
        <ModelPicker />
        {model?.canThink && (
          <button
            type="button"
            aria-pressed={think}
            onClick={() => setThink(!think)}
            title="Slower, but better at tricky questions"
            className={`flex h-9 items-center gap-1.5 rounded-xl px-3 text-sm font-medium transition-colors ${think ? "bg-cyan/12 text-cyan" : "text-muted hover:bg-raised hover:text-text"}`}
          >
            <Lightbulb size={15} /> Think first
          </button>
        )}
        <span className="flex-1" />
        {busy ? (
          <button type="button" aria-label="Stop" title="Stop" onClick={() => void api.stop()} className="grid size-10 place-items-center rounded-full bg-text text-midnight">
            <Square size={14} fill="currentColor" />
          </button>
        ) : (
          <button type="submit" aria-label="Send" title="Send" disabled={!ready} className="grid size-10 place-items-center rounded-full bg-white text-black transition-colors hover:bg-[#dcdce0] disabled:bg-raised disabled:text-muted">
            <ArrowUp size={19} />
          </button>
        )}
      </div>
    </form>
  );
}

export function Chat({ chatId }: { chatId: string | null }) {
  const { opened, model, installed, downloads, send, reply, replyError, cutShort, setView } = useApp();
  const chat = chatId ? opened[chatId] : undefined;
  const messages = chat?.messages ?? [];
  const phase = reply && reply.chatId === chatId ? reply.phase : undefined;
  const error = replyError && replyError.chatId === chatId ? replyError.text : null;
  const portion = phase === "reading" ? reply?.portion : undefined;
  const waiting = portion ? `Reading all of it, part ${portion.part} of ${portion.total}…` : phase && PHASES[phase];
  const painting = phase === "painting" ? reply?.painting : undefined;
  const creates = !!model && !chats(model);
  const starters = !model || chats(model) ? STARTERS : makesVideos(model) ? VIDEO_STARTERS : PICTURE_STARTERS;
  // Only the name of the model at work is known while it is busy.
  const filming = installed?.some((m) => m.name === painting?.model && makesVideos(m));

  const scroller = useRef<HTMLDivElement>(null);
  const pinned = useRef(true);
  const last = messages.at(-1);
  // Follow the reply unless the reader has scrolled up.
  useLayoutEffect(() => {
    if (pinned.current) scroller.current?.scrollTo({ top: scroller.current.scrollHeight });
  }, [last?.content, last?.thinking, last?.picture, phase, error]);
  useLayoutEffect(() => {
    pinned.current = true;
    scroller.current?.scrollTo({ top: scroller.current.scrollHeight });
  }, [chatId]);

  const submit = (text: string, think: boolean, files: Attachment[] = []) => {
    if (!model) return;
    pinned.current = true;
    const title = text.split("\n")[0];
    void send(
      {
        id: chat?.id ?? crypto.randomUUID(),
        title: chat?.title ?? (title.length > 60 ? `${title.slice(0, 57).trimEnd()}…` : title),
        modelId: model.id,
        updated: Date.now(),
        messages: [...messages, { role: "user", content: text, ...(files.length && { files }) }],
      },
      think,
    );
  };

  if (installed && !model && !chat) {
    const busy = Object.keys(downloads).length > 0;
    return (
      <div className="grid h-full place-items-center p-8">
        <div className="max-w-sm text-center">
          <Bunny className="mx-auto h-16" />
          <h1 className="mt-6 text-2xl font-bold tracking-tight">{busy ? "Your model is on its way" : "First, pick a model"}</h1>
          <p className="mt-2 text-muted">{busy ? "You can start chatting as soon as the download finishes." : "A model is the AI you talk to. We'll show you which ones suit this PC."}</p>
          <Button kind="primary" large className="mt-6" onClick={() => setView({ page: busy ? "installed" : "models" })}>
            {busy ? "Show progress" : "Discover models"}
          </Button>
        </div>
      </div>
    );
  }

  return (
    <div className="flex h-full flex-col">
      <div
        ref={scroller}
        onScroll={(e) => {
          const el = e.currentTarget;
          pinned.current = el.scrollHeight - el.scrollTop - el.clientHeight < 60;
        }}
        className="min-h-0 flex-1 overflow-y-auto"
      >
        {messages.length === 0 ? (
          <div className="mx-auto flex min-h-full max-w-[46rem] flex-col justify-end px-6 pb-8">
            <Bunny className="h-16 self-start" />
            <h1 className="mt-6 text-3xl font-bold tracking-tight">{creates ? "What should I make?" : "What can I help with?"}</h1>
            <p className="mt-2 text-muted">{model?.name} is running on your PC. Nothing you type leaves it.</p>
            <ul className="mt-7 -ml-4 space-y-1">
              {starters.map((starter) => (
                <li key={starter}>
                  <button type="button" onClick={() => submit(starter, false)} className="rounded-xl px-4 py-2 text-left text-[#c4c4ca] transition-colors hover:bg-raised hover:text-text">
                    {starter}
                  </button>
                </li>
              ))}
            </ul>
          </div>
        ) : (
          <div className="mx-auto max-w-[46rem] space-y-7 px-6 py-10">
            {messages.map((message, i) => (
              <Fragment key={i}>
                <Bubble message={message} phase={i === messages.length - 1 ? phase : undefined} />
                {message.role === "assistant" && !(phase && i === messages.length - 1) && <Mentioned text={message.content} current={chat?.modelId} />}
              </Fragment>
            ))}
            {waiting && (
              <p role="status" className="flex items-center gap-3.5 text-muted">
                <RunningBunny className="h-9" /> {waiting}
              </p>
            )}
            {painting && (
              <div className="max-w-[32rem] rounded-3xl border border-line-bright bg-navy px-6 pt-5 pb-3">
                <Progress
                  label={filming ? "Making your video" : "Making your picture"}
                  share={painting.share}
                  status={painting.share ? filming ? `${painting.model} is making your video. This takes a few minutes or more.` : `${painting.model} is making your picture…` : `Getting ${painting.model} ready…`}
                />
              </div>
            )}
            {cutShort === chatId && !phase && <p className="text-sm text-muted">This reply reached the length limit. Send “continue” to get the rest.</p>}
            {error && (
              <p role="alert" className="rounded-2xl border border-bad/35 bg-bad/8 px-4 py-3 text-bad">
                {error}
              </p>
            )}
          </div>
        )}
      </div>
      <div className="mx-auto w-full max-w-[46rem] px-6 pb-4">
        {model ? (
          <Composer onSend={submit} busy={!!phase} />
        ) : (
          <div className="flex items-center justify-between rounded-3xl border border-line bg-navy px-5 py-4">
            <p className="text-muted">Install a model to continue this chat.</p>
            <Button kind="primary" onClick={() => setView({ page: "models" })}>
              Discover models
            </Button>
          </div>
        )}
        <p className="mt-2.5 text-center text-xs text-muted">AI can be wrong. Check anything important.</p>
      </div>
    </div>
  );
}
