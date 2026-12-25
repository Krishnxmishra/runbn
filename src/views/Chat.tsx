import { ArrowUp, Check, ChevronDown, Image, Lightbulb, Square } from "lucide-react";
import { Fragment, useEffect, useLayoutEffect, useRef, useState } from "react";
import { Bunny, RunningBunny } from "../components/Logo";
import { CopyButton, Markdown } from "../components/Markdown";
import { PictureView } from "../components/PictureView";
import { Progress } from "../components/Progress";
import { Button } from "../components/ui";
import { api, makesPictures, type Message } from "../lib/api";
import { useApp, type Reply } from "../state";
import { Mentioned } from "../components/Mentioned";

const STARTERS = [
  "Explain how a rainbow forms, like I'm ten",
  "Write a friendly email asking to move a meeting to Friday",
  "Plan three easy dinners using rice and eggs",
];

const PICTURE_STARTERS = [
  "A red fox sitting in fresh snow at sunrise",
  "A cosy bookshop on a rainy evening, watercolour",
  "A poster that says “Hello” in bold paper-cut letters",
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
        {model && makesPictures(model) && <Image size={15} />} {model?.name} <ChevronDown size={15} />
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
                <span className="block text-xs text-muted">{makesPictures(m) ? "Makes pictures" : m.creator}</span>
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
  searching: "Looking through runbn's models…",
};

function Bubble({ message, phase }: { message: Message; phase?: Reply["phase"] }) {
  if (message.role === "user") {
    return <div className="selectable ml-auto w-fit max-w-[85%] rounded-3xl rounded-br-lg bg-raised px-5 py-3 leading-relaxed whitespace-pre-wrap">{message.content}</div>;
  }
  return (
    <div className={message.picture && message.content ? "space-y-4" : undefined}>
      {message.thinking && <Thinking text={message.thinking} active={phase === "thinking"} />}
      {message.content && <Markdown text={message.content} live={!!phase} />}
      {message.picture && <PictureView picture={message.picture} />}
      {phase === "writing" && <span className="caret mt-1 inline-block h-4 w-1.5 rounded-full bg-cyan" aria-hidden />}
      {!phase && message.content && (
        <div className="mt-2 -ml-1.5">
          <CopyButton text={() => message.content} />
        </div>
      )}
    </div>
  );
}

function Composer({ onSend, busy }: { onSend: (text: string, think: boolean) => void; busy: boolean }) {
  const { model } = useApp();
  const [text, setText] = useState("");
  const [think, setThink] = useState(false);
  const input = useRef<HTMLTextAreaElement>(null);

  useLayoutEffect(() => {
    const el = input.current;
    if (!el) return;
    el.style.height = "auto";
    el.style.height = `${Math.min(el.scrollHeight, 200)}px`;
  }, [text]);

  const submit = () => {
    if (!text.trim() || busy) return;
    onSend(text.trim(), think);
    setText("");
  };

  return (
    <form
      onSubmit={(e) => {
        e.preventDefault();
        submit();
      }}
      className="rounded-3xl border border-line-bright bg-navy p-2 focus-within:border-sky"
    >
      <textarea
        ref={input}
        autoFocus
        rows={1}
        value={text}
        onChange={(e) => setText(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
            e.preventDefault();
            submit();
          }
        }}
        placeholder={model && makesPictures(model) ? "Describe the picture you want" : `Message ${model?.name ?? ""}`}
        aria-label="Message"
        className="selectable block w-full resize-none bg-transparent px-3.5 pt-2.5 pb-2 leading-relaxed outline-none placeholder:text-muted"
      />
      <div className="flex items-center gap-1">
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
          <button type="submit" aria-label="Send" title="Send" disabled={!text.trim()} className="grid size-10 place-items-center rounded-full bg-white text-black transition-colors hover:bg-[#dcdce0] disabled:bg-raised disabled:text-muted">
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
  const waiting = phase && PHASES[phase];
  const painting = phase === "painting" ? reply?.painting : undefined;
  const painter = !!model && makesPictures(model);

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

  const submit = (text: string, think: boolean) => {
    if (!model) return;
    pinned.current = true;
    const title = text.split("\n")[0];
    void send(
      {
        id: chat?.id ?? crypto.randomUUID(),
        title: chat?.title ?? (title.length > 60 ? `${title.slice(0, 57).trimEnd()}…` : title),
        modelId: model.id,
        updated: Date.now(),
        messages: [...messages, { role: "user", content: text }],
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
            <h1 className="mt-6 text-3xl font-bold tracking-tight">{painter ? "What should I make?" : "What can I help with?"}</h1>
            <p className="mt-2 text-muted">{model?.name} is running on your PC. Nothing you type leaves it.</p>
            <ul className="mt-7 -ml-4 space-y-1">
              {(painter ? PICTURE_STARTERS : STARTERS).map((starter) => (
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
                  label="Making your picture"
                  share={painting.share}
                  status={painting.share ? `${painting.model} is making your picture…` : `Getting ${painting.model} ready…`}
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
