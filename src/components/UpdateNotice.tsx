import { getVersion } from "@tauri-apps/api/app";
import { useEffect, useState } from "react";
import { api } from "../lib/api";
import { useApp } from "../state";
import { Button } from "./ui";

/** Shown once after an update. Change it for every release. */
const NEWS = "New: make PowerPoint files, add photos and scans, edit documents, and say “give me that as a PDF” to save one.";
const TWELVE_HOURS = 12 * 60 * 60 * 1000;

/** At the bottom of the sidebar: the version in use, and an update when a newer one is out. */
export function UpdateNotice() {
  const { setNotice } = useApp();
  const [version, setVersion] = useState<string | null>(null);
  const [current, setCurrent] = useState("");
  const [checking, setChecking] = useState(false);
  const [share, setShare] = useState<number | null>(null);

  useEffect(() => {
    const check = () => void api.checkUpdate().then(setVersion).catch(() => {});
    check();
    void getVersion().then((now) => {
      setCurrent(now);
      const before = localStorage.getItem("version");
      // Versions before 0.2.0 didn't note their number, but they did remember the chosen model.
      if (before ? before !== now : localStorage.getItem("model")) setNotice(`runbn was updated to ${now}. ${NEWS}`);
      localStorage.setItem("version", now);
    });
    const timer = setInterval(check, TWELVE_HOURS);
    return () => clearInterval(timer);
  }, [setNotice]);

  if (!version) {
    const checkNow = async () => {
      setChecking(true);
      try {
        const found = await api.checkUpdate();
        setVersion(found);
        if (!found) setNotice("You have the newest version of runbn.");
      } catch (error) {
        setNotice(String(error));
      }
      setChecking(false);
    };
    return (
      <div className="flex items-center justify-between px-6 pt-2.5 pb-3 text-xs text-muted">
        <span>Version {current}</span>
        <button type="button" disabled={checking} onClick={() => void checkNow()} className="rounded hover:text-text">
          {checking ? "Checking…" : "Check for updates"}
        </button>
      </div>
    );
  }
  const install = () => {
    setShare(0);
    api.installUpdate(setShare).catch((error) => {
      setShare(null);
      setNotice(String(error));
    });
  };
  return (
    <div className="appear mx-3 mb-3 rounded-2xl border border-line-bright bg-navy p-4" role="status">
      <p className="font-semibold">runbn {version} is out</p>
      <p className="mt-1 text-sm text-muted">{share === null ? "Your chats and models stay." : "runbn will close and open again by itself."}</p>
      <Button kind="primary" className="mt-3 w-full" disabled={share !== null} onClick={install}>
        {share === null ? "Update and restart" : `Downloading… ${Math.floor(share * 100)}%`}
      </Button>
    </div>
  );
}
