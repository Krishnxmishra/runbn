import { openUrl } from "@tauri-apps/plugin-opener";
import { ArrowDownToLine, ChevronDown, ExternalLink, Image, MessageCircle, RefreshCw, WifiOff } from "lucide-react";
import { useState } from "react";
import { RunningBunny } from "../components/Logo";
import { Runner } from "../components/Runner";
import { Button, Page, RatingLabel } from "../components/ui";
import { makesPictures, type Category, type Listing } from "../lib/api";
import { CATEGORIES, graphics, memory, size } from "../lib/format";
import { useApp } from "../state";

export function InstallButton({ model, large }: { model: Listing; large?: boolean }) {
  const { install, installed, setModelId, openChat } = useApp();
  if (installed?.some((m) => m.id === model.id)) {
    return (
      <Button
        large={large}
        onClick={() => {
          setModelId(model.id);
          void openChat(null);
        }}
      >
        {makesPictures(model) ? <Image size={16} /> : <MessageCircle size={16} />} {makesPictures(model) ? "Create" : "Chat"}
      </Button>
    );
  }
  const blocked = model.fit.rating === "no" || !model.fit.enoughDisk;
  return (
    <Button kind={large ? "primary" : "secondary"} large={large} disabled={blocked} onClick={() => void install(model.id)} aria-label={`Install ${model.name}`}>
      <ArrowDownToLine size={large ? 19 : 16} /> Install
    </Button>
  );
}

function Details({ model }: { model: Listing }) {
  const facts = [
    ["Good for", model.categories.map((c) => CATEGORIES[c]).join(", ")],
    ["On this PC", model.fit.reason],
    [makesPictures(model) ? "Memory while it works" : "Memory while chatting", `About ${memory(model.fit.memory)}`],
    ...(makesPictures(model) ? [] : [["Speed", model.fit.rating === "no" ? "Not available on this PC" : `Roughly ${Math.max(1, Math.round(model.fit.tokensPerSecond * 0.75))} words per second`]]),
    ["Version chosen for you", `${model.quality} (${model.quant})`],
  ];
  return (
    <div className="appear mt-4 border-t border-line pt-4">
      <dl className="grid grid-cols-2 gap-x-8 gap-y-3 text-sm">
        {facts.map(([term, value]) => (
          <div key={term}>
            <dt className="text-muted">{term}</dt>
            <dd className="mt-0.5">{value}</dd>
          </div>
        ))}
      </dl>
      <button
        type="button"
        onClick={() => void openUrl(`https://huggingface.co/${model.id}`)}
        className="mt-4 inline-flex items-center gap-1.5 text-sm text-[#7fb1ff] hover:underline"
      >
        License and details on Hugging Face <ExternalLink size={14} />
      </button>
    </div>
  );
}

function Row({ model }: { model: Listing }) {
  const { downloads } = useApp();
  const [open, setOpen] = useState(false);
  const download = downloads[model.id];
  return (
    <li className="px-5 py-4">
      <div className="flex items-center gap-5">
        <button type="button" onClick={() => setOpen(!open)} aria-expanded={open} className="group min-w-0 flex-1 rounded-lg text-left">
          <span className="flex items-baseline gap-2.5">
            <span className="font-semibold">{model.name}</span>
            <span className="text-sm text-muted">{model.creator}</span>
            <ChevronDown size={15} className={`self-center text-muted transition-transform group-hover:text-text ${open ? "rotate-180" : ""}`} aria-hidden />
          </span>
          <span className="mt-1 block text-sm text-muted">{model.fit.rating === "no" ? model.fit.reason : model.description}</span>
        </button>
        <span className="w-32 shrink-0">
          <RatingLabel rating={model.fit.rating} />
          <span className="mt-1 block pl-4 text-sm text-muted tabular-nums">{size(model.size)}</span>
        </span>
        <span className="flex w-28 shrink-0 justify-end">{!download && <InstallButton model={model} />}</span>
      </div>
      {!model.fit.enoughDisk && model.fit.rating !== "no" && <p className="mt-2 text-sm text-warn">Free up {size(model.size + 1e9)} on this drive to install it.</p>}
      {model.fit.closeApps && model.fit.enoughDisk && open && <p className="mt-3 text-sm text-warn">Close other apps before you use this one. It needs more memory than is free right now.</p>}
      {download && (
        <div className="mt-2">
          <Runner download={download} />
        </div>
      )}
      {open && <Details model={model} />}
    </li>
  );
}

export function Featured({ model }: { model: Listing }) {
  const { downloads } = useApp();
  const download = downloads[model.id];
  return (
    <section className="relative overflow-hidden rounded-[1.75rem] border border-line-bright bg-[radial-gradient(22rem_15rem_at_104%_120%,#00d5e8a6,transparent),radial-gradient(38rem_22rem_at_100%_120%,#1557ffb3,transparent),linear-gradient(#0c0c0d,#0c0c0d)] p-7">
      <p className="text-sm font-medium text-muted">Best match for this PC</p>
      <div className="mt-2 flex items-end justify-between gap-6">
        <div>
          <h2 className="text-2xl font-bold tracking-tight">{model.name}</h2>
          <p className="mt-1.5 max-w-[48ch] text-[#c4c4ca]">{model.description}</p>
          <div className="mt-4 flex items-center gap-5 text-sm text-[#c4c4ca]">
            <RatingLabel rating={model.fit.rating} />
            <span className="tabular-nums">{size(model.size)} download</span>
          </div>
        </div>
        {!download && <InstallButton model={model} large />}
      </div>
      {download && (
        <div className="mt-5">
          <Runner download={download} />
        </div>
      )}
    </section>
  );
}

const TABS: [Category | "all", string][] = [["all", "All"], ...(Object.entries(CATEGORIES) as [Category, string][])];

/** Enough choice to be useful without becoming a wall of names. */
const SHORT_LIST = 8;

export function Models() {
  const { catalog, catalogError, catalogLoading, loadCatalog, hardware, downloads } = useApp();
  const [tab, setTab] = useState<Category | "all">("all");
  const [showAll, setShowAll] = useState(false);
  const [expanded, setExpanded] = useState(false);

  const gpu = hardware && graphics(hardware);
  const intro = hardware
    ? `Matched to your ${memory(hardware.ramTotal)} of memory${gpu ? ` and ${gpu.name}` : ""}. Speeds are estimates, so real results may differ.`
    : "Checking what your PC can run…";

  const models = catalog?.models.filter((m) => tab === "all" || m.categories.includes(tab)) ?? [];
  const featured = tab === "all" ? models.find((m) => m.recommended) : undefined;
  const runnable = models.filter((m) => m !== featured && m.fit.rating !== "no");
  const shown = expanded ? runnable : runnable.filter((m, i) => i < SHORT_LIST || downloads[m.id]);
  const tooBig = models.filter((m) => m.fit.rating === "no");

  return (
    <Page
      title="Discover models"
      intro={intro}
      action={
        <Button kind="quiet" disabled={catalogLoading} onClick={() => void loadCatalog(true)}>
          <RefreshCw size={15} className={catalogLoading ? "animate-spin" : ""} /> Refresh
        </Button>
      }
    >
      {catalog?.offline && (
        <p className="mb-6 flex items-center gap-3 rounded-2xl border border-line bg-navy px-4 py-3 text-sm text-muted">
          <WifiOff size={17} /> You're offline, so this is the last list we saved. Installed models still work.
        </p>
      )}

      {!catalog && !catalogError && (
        <div className="flex flex-col items-center py-24 text-muted">
          <RunningBunny className="h-20" />
          <p className="mt-6">Fetching the latest models from Hugging Face…</p>
        </div>
      )}
      {catalogError && (
        <div className="mb-6 rounded-2xl border border-line bg-navy p-6">
          <p>{catalogError}</p>
          <Button className="mt-4" onClick={() => void loadCatalog(true)}>
            Try again
          </Button>
        </div>
      )}

      {catalog && (
        <>
          <div className="mb-6 flex flex-wrap gap-1" role="group" aria-label="Filter by use">
            {TABS.map(([key, label]) => (
              <button
                key={key}
                type="button"
                aria-pressed={tab === key}
                onClick={() => {
                  setTab(key);
                  setExpanded(false);
                }}
                className={`h-9 rounded-full px-4 text-sm font-medium transition-colors ${tab === key ? "bg-text text-midnight" : "text-muted hover:bg-raised hover:text-text"}`}
              >
                {label}
              </button>
            ))}
          </div>

          {featured && <Featured model={featured} />}

          {runnable.length > 0 && (
            <ul className={`divide-y divide-line rounded-3xl border border-line bg-navy/60 ${featured ? "mt-6" : ""}`}>
              {shown.map((model) => (
                <Row key={model.id} model={model} />
              ))}
            </ul>
          )}
          {shown.length < runnable.length && (
            <Button className="mt-4" onClick={() => setExpanded(true)}>
              Show all {runnable.length} models
            </Button>
          )}
          {!featured && runnable.length === 0 && <p className="py-10 text-center text-muted">None of these models fit this PC yet. Try another category.</p>}

          {tooBig.length > 0 && (
            <div className="mt-6">
              <Button kind="quiet" onClick={() => setShowAll(!showAll)} aria-expanded={showAll}>
                <ChevronDown size={16} className={`transition-transform ${showAll ? "rotate-180" : ""}`} />
                {showAll ? "Hide" : "Show"} {tooBig.length} {tooBig.length === 1 ? "model that needs" : "models that need"} a more powerful PC
              </Button>
              {showAll && (
                <ul className="mt-3 divide-y divide-line rounded-3xl border border-line bg-navy/40">
                  {tooBig.map((model) => (
                    <Row key={model.id} model={model} />
                  ))}
                </ul>
              )}
            </div>
          )}
        </>
      )}
    </Page>
  );
}
