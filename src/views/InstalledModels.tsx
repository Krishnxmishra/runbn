import { Image, MessageCircle, Trash2 } from "lucide-react";
import { useState } from "react";
import { Confirm } from "../components/Confirm";
import { Runner } from "../components/Runner";
import { Button, IconButton, Page } from "../components/ui";
import { makesPictures, type Installed } from "../lib/api";
import { size } from "../lib/format";
import { useApp } from "../state";

export function InstalledModels() {
  const { installed, downloads, hardware, deleteModel, setModelId, openChat, setView } = useApp();
  const [removing, setRemoving] = useState<Installed | null>(null);
  const models = installed ?? [];
  const pending = Object.values(downloads);
  const used = models.reduce((sum, m) => sum + m.size, 0);

  const intro = models.length
    ? `${size(used)} used${hardware ? `, with ${size(hardware.diskFree)} free on this drive` : ""}. These work without internet.`
    : "Models you install are kept here and work without internet.";

  return (
    <Page title="My models" intro={intro}>
      {pending.length > 0 && (
        <ul className="mb-6 divide-y divide-line rounded-3xl border border-line bg-navy/60">
          {pending.map((download) => (
            <li key={download.id} className="px-5 py-4">
              <p className="font-semibold">{download.name}</p>
              <Runner download={download} />
            </li>
          ))}
        </ul>
      )}

      {models.length > 0 && (
        <ul className="divide-y divide-line rounded-3xl border border-line bg-navy/60">
          {models.map((model) => (
            <li key={model.id} className="flex items-center gap-5 px-5 py-4">
              <div className="min-w-0 flex-1">
                <p className="flex items-baseline gap-2.5">
                  <span className="font-semibold">{model.name}</span>
                  <span className="text-sm text-muted">{model.creator}</span>
                </p>
                <p className="mt-1 text-sm text-muted">{model.description}</p>
              </div>
              <span className="text-sm text-muted tabular-nums">{size(model.size)}</span>
              <Button
                onClick={() => {
                  setModelId(model.id);
                  void openChat(null);
                }}
              >
                {makesPictures(model) ? <Image size={16} /> : <MessageCircle size={16} />} {makesPictures(model) ? "Create" : "Chat"}
              </Button>
              <IconButton label={`Delete ${model.name}`} onClick={() => setRemoving(model)}>
                <Trash2 size={17} />
              </IconButton>
            </li>
          ))}
        </ul>
      )}

      {models.length === 0 && pending.length === 0 && (
        <div className="rounded-3xl border border-line bg-navy/60 p-8">
          <p className="font-semibold">No models yet</p>
          <p className="mt-1 text-muted">Pick one that suits your PC and it will be ready to chat in minutes.</p>
          <Button kind="primary" className="mt-5" onClick={() => setView({ page: "models" })}>
            Discover models
          </Button>
        </div>
      )}

      {removing && (
        <Confirm
          title={`Delete ${removing.name}?`}
          detail={`This frees up ${size(removing.size)}. Your chats stay, and you can install the model again later.`}
          action="Delete model"
          onConfirm={() => void deleteModel(removing.id)}
          onClose={() => setRemoving(null)}
        />
      )}
    </Page>
  );
}
