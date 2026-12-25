import { Cpu, HardDrive, MemoryStick, Monitor } from "lucide-react";
import { useEffect, useState } from "react";
import { Bunny, RunningBunny, Wordmark } from "../components/Logo";
import { Button } from "../components/ui";
import { graphics, memory, size } from "../lib/format";
import { useApp } from "../state";
import { Featured } from "./Models";

/** First launch: look at the PC, suggest one model, install it, start chatting. */
export function Welcome({ onDone }: { onDone: () => void }) {
  const { hardware, catalog, catalogError, loadCatalog, installed, setView, openChat } = useApp();
  const [revealed, setRevealed] = useState(0);

  // Show the findings one at a time so people can see what was checked.
  useEffect(() => {
    if (!hardware || revealed >= 4) return;
    const timer = setTimeout(() => setRevealed(revealed + 1), 260);
    return () => clearTimeout(timer);
  }, [hardware, revealed]);

  useEffect(() => {
    if (!installed?.length) return;
    void openChat(null);
    onDone();
  }, [installed, openChat, onDone]);

  const gpu = hardware && graphics(hardware);
  const findings = hardware
    ? [
        { icon: Cpu, label: "Processor", value: hardware.cpu },
        { icon: MemoryStick, label: "Memory", value: memory(hardware.ramTotal) },
        { icon: Monitor, label: "Graphics", value: gpu ? `${gpu.name}${gpu.unified ? "" : `, ${memory(gpu.vram)}`}` : "None found, which is fine" },
        { icon: HardDrive, label: "Free space", value: size(hardware.diskFree) },
      ]
    : [];
  const pick = catalog?.models.find((m) => m.recommended);
  const ready = revealed >= 4;

  const browse = () => {
    setView({ page: "models" });
    onDone();
  };

  return (
    <main className="backdrop h-full overflow-y-auto">
      <div className="mx-auto flex min-h-full max-w-[44rem] flex-col justify-center px-8 py-12">
        <div className="flex items-center gap-4">
          {ready && (pick || catalogError) ? <Bunny className="h-14" /> : <RunningBunny className="-my-3 h-20" />}
          <Wordmark className="h-10" />
        </div>
        <h1 className="mt-8 text-3xl font-bold tracking-tight">{ready ? "Your PC is ready for AI" : "Checking your PC"}</h1>
        <p className="mt-2 max-w-[56ch] text-muted">
          Chats stay on this computer. runbn only goes online for the model list, the models you choose and its own updates.
        </p>

        <dl className="mt-7 grid min-h-[7.25rem] grid-cols-2 gap-x-8 gap-y-5">
          {findings.slice(0, revealed).map(({ icon: Icon, label, value }) => (
            <div key={label} className="appear flex items-start gap-3">
              <Icon size={20} className="mt-0.5 shrink-0 text-muted" aria-hidden />
              <div className="min-w-0">
                <dt className="text-sm text-muted">{label}</dt>
                <dd className="font-medium">{value}</dd>
              </div>
            </div>
          ))}
        </dl>

        <div className="mt-8 min-h-[14rem]">
          {ready && pick && (
            <div className="appear">
              <Featured model={pick} />
              <Button kind="quiet" className="mt-4 -ml-4" onClick={browse}>
                See all models
              </Button>
            </div>
          )}
          {ready && !pick && !catalogError && !catalog && <p className="text-muted">Finding the best model for it…</p>}
          {ready && catalog && !pick && (
            <Button kind="primary" onClick={browse}>
              See all models
            </Button>
          )}
          {ready && catalogError && (
            <div className="rounded-2xl border border-line bg-navy p-6">
              <p>{catalogError}</p>
              <Button className="mt-4" onClick={() => void loadCatalog(true)}>
                Try again
              </Button>
            </div>
          )}
        </div>
      </div>
    </main>
  );
}
