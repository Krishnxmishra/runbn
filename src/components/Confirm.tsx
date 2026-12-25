import { useEffect, useRef } from "react";
import { Button } from "./ui";

export function Confirm({ title, detail, action, onConfirm, onClose }: { title: string; detail: string; action: string; onConfirm: () => void; onClose: () => void }) {
  const dialog = useRef<HTMLDialogElement>(null);
  useEffect(() => dialog.current?.showModal(), []);
  return (
    <dialog
      ref={dialog}
      onClose={onClose}
      onClick={(e) => e.target === dialog.current && onClose()}
      className="m-auto w-[25rem] rounded-3xl border border-line-bright bg-navy p-0 text-text backdrop:bg-midnight/75"
    >
      <div className="p-6">
        <h2 className="text-lg font-bold">{title}</h2>
        <p className="mt-2 text-muted">{detail}</p>
        <div className="mt-6 flex justify-end gap-2">
          <Button onClick={onClose}>Keep it</Button>
          <Button
            kind="danger"
            onClick={() => {
              onConfirm();
              onClose();
            }}
          >
            {action}
          </Button>
        </div>
      </div>
    </dialog>
  );
}
