import { Pause, Play, X } from "lucide-react";
import type { Download } from "../lib/api";
import { duration, size, speed } from "../lib/format";
import { useApp } from "../state";
import { Progress } from "./Progress";
import { IconButton } from "./ui";

/** A download in progress, with its controls. */
export function Runner({ download }: { download: Download }) {
  const { pause, resume, cancel } = useApp();
  const { state, received, total, bytesPerSecond, secondsLeft } = download;
  const share = total ? Math.min(1, received / total) : 0;
  const running = state === "downloading" || state === "verifying";

  let status = "Starting…";
  if (state === "failed") status = download.error ?? "The download stopped.";
  else if (state === "paused") status = `Paused at ${size(received)} of ${size(total)}`;
  else if (state === "verifying") status = "Checking the file…";
  else if (received >= total && total) status = "Finishing up…";
  else if (bytesPerSecond > 0) {
    status = `${size(received)} of ${size(total)} at ${speed(bytesPerSecond)}`;
    if (secondsLeft !== null) status += `, ${duration(secondsLeft)}`;
  }

  return (
    <Progress label={`Downloading ${download.name}`} share={share} status={status} running={running} failed={state === "failed"}>
      {running ? (
        <IconButton label="Pause download" onClick={() => void pause(download.id)}>
          <Pause size={17} />
        </IconButton>
      ) : (
        <IconButton label="Resume download" onClick={() => resume(download.id)}>
          <Play size={17} />
        </IconButton>
      )}
      <IconButton label="Cancel download" onClick={() => cancel(download.id)}>
        <X size={18} />
      </IconButton>
    </Progress>
  );
}
