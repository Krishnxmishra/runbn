import { useMemo } from "react";
import { size } from "../lib/format";
import { mentioned } from "../lib/mentions";
import { useApp } from "../state";
import { InstallButton } from "../views/Models";
import { Runner } from "./Runner";
import { RatingLabel } from "./ui";

/** Install cards for models the AI recommended. */
export function Mentioned({ text, current }: { text: string; current?: string }) {
  const { catalog, downloads, installed } = useApp();
  const models = useMemo(() => mentioned(text, catalog?.models ?? [], current).slice(0, 3), [text, catalog, current]);
  if (!models.length) return null;
  return (
    <ul className="-mt-3 divide-y divide-line rounded-2xl border border-line bg-navy" aria-label="Models mentioned">
      {models.map((model) => (
        <li key={model.id} className="px-4 py-3">
          <div className="flex items-center gap-4">
            <div className="min-w-0 flex-1">
              <p className="font-semibold">{model.name}</p>
              <p className="mt-0.5 flex items-center gap-3 text-sm text-muted">
                <RatingLabel rating={model.fit.rating} />
                <span className="tabular-nums">{size(model.size)}</span>
              </p>
            </div>
            {!downloads[model.id] && <InstallButton model={model} />}
          </div>
          {!model.fit.enoughDisk && !downloads[model.id] && !installed?.some((m) => m.id === model.id) && (
            <p className="mt-2 text-sm text-warn">Free up {size(model.size + 1e9)} on this drive to install it.</p>
          )}
          {downloads[model.id] && <Runner download={downloads[model.id]} />}
        </li>
      ))}
    </ul>
  );
}
