import { useEffect, useState } from "react";
import { api } from "../lib/api";
import { useApp } from "../state";
import { Button } from "./ui";

const TWELVE_HOURS = 12 * 60 * 60 * 1000;

/** Appears in the sidebar when a newer runbn is out. */
export function UpdateNotice() {
  const { setNotice } = useApp();
  const [version, setVersion] = useState<string | null>(null);
  const [share, setShare] = useState<number | null>(null);

  useEffect(() => {
    const check = () => void api.checkUpdate().then(setVersion).catch(() => {});
    check();
    const timer = setInterval(check, TWELVE_HOURS);
    return () => clearInterval(timer);
  }, []);

  if (!version) return null;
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
