import type { ReactNode } from "react";
import { Bunny, RunningBunny } from "./Logo";

/** The bunny, how far along it is, and the bar, one above the other. The bunny rests when work stops. */
export function Progress({ label, share, status, running = true, failed = false, children }: {
  label: string;
  share: number;
  status: string;
  running?: boolean;
  failed?: boolean;
  /** Buttons shown next to the status. */
  children?: ReactNode;
}) {
  const percent = Math.floor(share * 100);
  return (
    <div className="flex flex-col items-center">
      <div className="grid h-20 place-items-center">
        {running ? <RunningBunny className="h-20" /> : <Bunny className={`h-12 ${failed ? "opacity-40" : "opacity-70"}`} />}
      </div>
      <p className="mt-1 text-2xl font-bold tracking-tight tabular-nums" aria-hidden>
        {percent}%
      </p>
      <div
        role="progressbar"
        aria-label={label}
        aria-valuenow={percent}
        aria-valuetext={`${percent}%, ${status}`}
        className="mt-2.5 h-2 w-full overflow-hidden rounded-full bg-raised"
      >
        <div className="h-full rounded-full bg-linear-to-r from-[#1557ff] to-cyan transition-[width] duration-500 ease-linear" style={{ width: `${share * 100}%` }} />
      </div>
      <div className="mt-1.5 flex min-h-10 w-full items-center justify-between gap-3">
        <p className={`text-sm tabular-nums ${failed ? "text-bad" : "text-muted"}`}>{status}</p>
        {children && <div className="-mr-2 flex shrink-0">{children}</div>}
      </div>
    </div>
  );
}
