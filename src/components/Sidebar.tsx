import { Compass, HardDrive, Plug, SquarePen, Trash2 } from "lucide-react";
import { useState, type ReactNode } from "react";
import { graphics, memory } from "../lib/format";
import { useApp } from "../state";
import { Confirm } from "./Confirm";
import { Bunny, Wordmark } from "./Logo";
import { UpdateNotice } from "./UpdateNotice";

function NavItem({ active, onClick, icon, children }: { active: boolean; onClick: () => void; icon: ReactNode; children: ReactNode }) {
  return (
    <button
      type="button"
      onClick={onClick}
      aria-current={active ? "page" : undefined}
      className={`flex h-10 w-full items-center gap-3 rounded-xl px-3 text-left font-medium transition-colors ${active ? "bg-raised text-text" : "text-muted hover:bg-raised/60 hover:text-text"}`}
    >
      {icon}
      <span className="flex flex-1 items-center justify-between">{children}</span>
    </button>
  );
}

export function Sidebar() {
  const { chats, view, setView, openChat, deleteChat, downloads, hardware } = useApp();
  const [removing, setRemoving] = useState<{ id: string; title: string } | null>(null);
  const active = Object.values(downloads).filter((d) => d.state === "downloading" || d.state === "verifying");
  const share = active.length
    ? active.reduce((sum, d) => sum + d.received, 0) / Math.max(1, active.reduce((sum, d) => sum + d.total, 0))
    : 0;
  const gpu = hardware && graphics(hardware);

  return (
    <aside className="flex w-64 shrink-0 flex-col border-r border-line/70 bg-midnight/50">
      <div className="flex items-center gap-2.5 px-5 pt-6 pb-5">
        <Bunny className="h-7" />
        <Wordmark className="h-[1.35rem]" />
      </div>

      <nav className="space-y-1 px-3" aria-label="Main">
        <NavItem active={view.page === "chat" && !view.chatId} onClick={() => void openChat(null)} icon={<SquarePen size={18} />}>
          New chat
        </NavItem>
        <NavItem active={view.page === "models"} onClick={() => setView({ page: "models" })} icon={<Compass size={18} />}>
          Discover models
          {active.length > 0 && <span className="text-xs text-cyan tabular-nums">{Math.floor(share * 100)}%</span>}
        </NavItem>
        <NavItem active={view.page === "installed"} onClick={() => setView({ page: "installed" })} icon={<HardDrive size={18} />}>
          My models
        </NavItem>
        <NavItem active={view.page === "connect"} onClick={() => setView({ page: "connect" })} icon={<Plug size={18} />}>
          Connect apps
        </NavItem>
      </nav>

      <div className="mt-6 min-h-0 flex-1 overflow-y-auto px-3 pb-4">
        {chats.length > 0 && <h2 className="px-3 pb-2 text-sm text-muted">Chats</h2>}
        <ul>
          {chats.map((chat) => {
            const current = view.page === "chat" && view.chatId === chat.id;
            return (
              <li key={chat.id} className={`group flex items-center rounded-xl pr-1 transition-colors ${current ? "bg-raised" : "hover:bg-raised/60"}`}>
                <button
                  type="button"
                  onClick={() => void openChat(chat.id)}
                  aria-current={current ? "page" : undefined}
                  title={chat.title}
                  className={`h-9 min-w-0 flex-1 truncate rounded-xl px-3 text-left text-sm ${current ? "text-text" : "text-muted group-hover:text-text"}`}
                >
                  {chat.title}
                </button>
                <button
                  type="button"
                  aria-label={`Delete chat: ${chat.title}`}
                  title="Delete chat"
                  onClick={() => setRemoving(chat)}
                  className="grid size-7 place-items-center rounded-lg text-muted opacity-0 group-hover:opacity-100 hover:text-bad focus-visible:opacity-100"
                >
                  <Trash2 size={15} />
                </button>
              </li>
            );
          })}
        </ul>
      </div>

      <UpdateNotice />

      {hardware && (
        <div className="border-t border-line/70 px-6 py-4 text-sm text-muted">
          <p className="font-medium text-text">This PC</p>
          <p className="mt-1">{memory(hardware.ramTotal)} memory</p>
          {gpu && (
            <p className="truncate" title={gpu.name}>
              {gpu.name}
            </p>
          )}
        </div>
      )}

      {removing && (
        <Confirm
          title="Delete this chat?"
          detail={`“${removing.title}” will be removed from this PC for good.`}
          action="Delete chat"
          onConfirm={() => void deleteChat(removing.id)}
          onClose={() => setRemoving(null)}
        />
      )}
    </aside>
  );
}
