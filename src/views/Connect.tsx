import { openUrl } from "@tauri-apps/plugin-opener";
import { Check, Plug, Square } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { CopyButton } from "../components/Markdown";
import { Progress } from "../components/Progress";
import { Button, Page } from "../components/ui";
import { api, chats, type ConnectStatus, type Job } from "../lib/api";
import { duration } from "../lib/format";
import { useApp } from "../state";

function Copyable({ label, text }: { label: string; text: string }) {
  return (
    <div className="overflow-hidden rounded-2xl border border-line bg-[#09090a]">
      <div className="flex items-center justify-between border-b border-line px-4 py-1 text-xs text-muted">
        {label}
        <CopyButton text={() => text} />
      </div>
      <pre className="selectable overflow-x-auto p-4 text-[0.85rem] leading-relaxed whitespace-pre-wrap">{text}</pre>
    </div>
  );
}

function JobCard({ job }: { job: Job }) {
  const name = (path: string) => path.split(/[\\/]/).pop();
  const running = job.state === "running";
  const status = {
    running: `${job.done} of ${job.total} rows${job.secondsLeft === null ? "" : `, ${duration(job.secondsLeft)}`}`,
    done: `All ${job.total} rows are done`,
    stopped: `Stopped after ${job.done} of ${job.total} rows`,
    failed: job.error ?? "The job stopped.",
  }[job.state];
  return (
    <section className="mb-8 rounded-3xl border border-line-bright bg-navy px-6 pt-5 pb-4">
      <h2 className="font-semibold">{name(job.file)}</h2>
      <p className="text-sm text-muted">
        {job.model} is working for {job.client}
      </p>
      <Progress label={`Working through ${name(job.file)}`} share={job.total ? job.done / job.total : 0} status={status} running={running} failed={job.state === "failed"}>
        {running && (
          <Button onClick={() => void api.stopJob()}>
            <Square size={13} fill="currentColor" /> Stop
          </Button>
        )}
      </Progress>
      <p className="selectable text-sm break-all text-muted">Results: {job.output}</p>
      {job.failed.length > 0 && <p className="mt-1 text-sm text-warn">{job.failed.length} rows have no result. They were empty, too long or couldn't be answered.</p>}
    </section>
  );
}

/** Lets coding apps on this PC hand simple work to the installed models. */
export function Connect() {
  const { installed, setNotice, setView } = useApp();
  const [status, setStatus] = useState<ConnectStatus | null>(null);

  const refresh = useCallback(() => void api.connectStatus().then(setStatus).catch(() => {}), []);
  useEffect(() => {
    refresh();
    const unlisten = api.onConnect(refresh);
    return () => void unlisten.then((stop) => stop());
  }, [refresh]);

  if (!status) return null;
  const { enabled, program, clients, job } = status;
  const server = { command: program, args: ["mcp"] };
  const config = JSON.stringify({ mcpServers: { runbn: server } }, null, 2);
  const message = `Add an MCP server called "runbn" to my user-level settings for this app, so it works in every project. It uses stdio. Command: ${program}\nArguments: mcp\nKeep my other MCP servers as they are, then tell me if I need to restart.`;
  const hasModel = installed?.some(chats);

  const toggle = () =>
    api
      .setConnect(!enabled)
      .catch((error) => setNotice(String(error)))
      .then(refresh);
  const open = (url: string) => openUrl(url).catch(() => setNotice("Couldn't open that app. Use the setup message or the settings below instead."));

  return (
    <Page
      title="Workers"
      intro="Your local models, working for Claude Code, Cursor and VS Code. Hand them simple jobs such as sorting, tagging or summarising a long list, or have them make a picture or video."
      action={
        <Button kind={enabled ? "secondary" : "primary"} large onClick={() => void toggle()}>
          {enabled ? "Turn off" : "Turn on"}
        </Button>
      }
    >
      {job && <JobCard job={job} />}

      <p role="status" className="mb-8 flex items-center gap-3 text-muted">
        {clients.length ? <Check size={18} className="text-cyan" /> : <Plug size={18} />}
        {!enabled ? "Off. No other app can use your models." : clients.length ? `Connected: ${clients.join(", ")}` : "On. Waiting for an app to connect."}
      </p>

      {enabled && !hasModel && (
        <div className="mb-8 flex items-center justify-between gap-4 rounded-2xl border border-line bg-navy px-5 py-4">
          <p>You need a chat model before apps can use this.</p>
          <Button onClick={() => setView({ page: "models" })}>Discover models</Button>
        </div>
      )}

      {enabled && (
        <div className="space-y-9">
          <section>
            <h2 className="text-lg font-bold">Set it up</h2>
            <p className="mt-1 mb-4 max-w-[62ch] text-muted">Paste this into the chat of your coding app, and it will add runbn itself. This works for Claude Code, Codex and most others.</p>
            <Copyable label="Setup message" text={message} />
            <div className="mt-4 flex flex-wrap gap-2">
              <Button onClick={() => void open(`vscode:mcp/install?${encodeURIComponent(JSON.stringify({ name: "runbn", ...server }))}`)}>Add to VS Code</Button>
              <Button onClick={() => void open(`cursor://anysphere.cursor-deeplink/mcp/install?name=runbn&config=${encodeURIComponent(btoa(String.fromCharCode(...new TextEncoder().encode(JSON.stringify(server)))))}`)}>
                Add to Cursor
              </Button>
            </div>
            <details className="mt-4 text-muted">
              <summary className="cursor-pointer rounded-lg hover:text-text">Set it up by hand</summary>
              <div className="mt-4 space-y-4">
                <Copyable label="Settings for Claude Desktop and other apps" text={config} />
                <Copyable label="Claude Code in a terminal" text={`claude mcp add --scope user runbn "${program}" mcp`} />
              </div>
            </details>
          </section>

          <section>
            <h2 className="text-lg font-bold">Then ask for something like</h2>
            <p className="mt-2 max-w-[62ch] text-[#c4c4ca]">“Use runbn to label every row in reviews.csv as bug, praise or question. Try 20 rows first.”</p>
            <p className="mt-2 max-w-[62ch] text-[#c4c4ca]">“Start a runbn chat about notes.txt and ask it for the three main points.” The chat appears in your sidebar, and you can carry on with it here.</p>
            <p className="mt-2 max-w-[62ch] text-[#c4c4ca]">“Have runbn make a video of a paper plane flying over a city.” It lands in your Downloads folder. You need an image or video model for this.</p>
          </section>

          <section>
            <h2 className="text-lg font-bold">Good to know</h2>
            <ul className="mt-2 max-w-[62ch] list-disc space-y-1.5 pl-5 text-muted">
              <li>Keep runbn open while a job runs. Your own chats go first.</li>
              <li>Results go to a new file, and your original isn't changed.</li>
              <li>In a runbn chat, connected apps can have any text file on this PC read, and they get the answers. Only connect apps you trust.</li>
              <li>runbn doesn't send rows from a file back to the coding app. If that app opens the file or the results itself, its AI provider may see them.</li>
              <li>Local models make mistakes, so check a sample before you rely on the results.</li>
            </ul>
          </section>
        </div>
      )}
    </Page>
  );
}
