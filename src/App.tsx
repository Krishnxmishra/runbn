import { X } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { ArtifactPanel } from "./components/ArtifactPanel";
import { Sidebar } from "./components/Sidebar";
import { IconButton } from "./components/ui";
import { useApp } from "./state";
import { Chat } from "./views/Chat";
import { Connect } from "./views/Connect";
import { InstalledModels } from "./views/InstalledModels";
import { Models } from "./views/Models";
import { Welcome } from "./views/Welcome";

export default function App() {
  const { view, installed, notice, setNotice } = useApp();
  const [welcomed, setWelcomed] = useState(() => localStorage.getItem("welcomed") === "yes");
  const finishWelcome = useCallback(() => {
    localStorage.setItem("welcomed", "yes");
    setWelcomed(true);
  }, []);

  useEffect(() => {
    if (!notice) return;
    const timer = setTimeout(() => setNotice(null), 9000);
    return () => clearTimeout(timer);
  }, [notice, setNotice]);

  if (!installed) return <div className="backdrop h-full" />;

  return (
    <>
      {!welcomed ? (
        <Welcome onDone={finishWelcome} />
      ) : (
        <div className="backdrop flex h-full">
          <Sidebar />
          <main className="min-w-0 flex-1">
            {view.page === "models" && <Models />}
            {view.page === "installed" && <InstalledModels />}
            {view.page === "connect" && <Connect />}
            {view.page === "chat" && (
              <div className="relative flex h-full">
                <div className="h-full min-w-0 flex-1">
                  <Chat chatId={view.chatId} />
                </div>
                <ArtifactPanel />
              </div>
            )}
          </main>
        </div>
      )}
      {notice && (
        <div role="alert" className="appear fixed right-6 bottom-6 z-20 flex max-w-sm items-start gap-2 rounded-2xl border border-line-bright bg-raised py-3 pr-2 pl-4 shadow-2xl shadow-black/60">
          <p className="py-1">{notice}</p>
          <IconButton label="Dismiss" onClick={() => setNotice(null)}>
            <X size={16} />
          </IconButton>
        </div>
      )}
    </>
  );
}
