import { useCallback, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import {
  commands,
  type AddonBrowser,
  type AddonOpened,
  type AddonStatus,
} from "@/bindings";

/** Bolke says this when the add-on said hello or a call needed it. */
const CHANGED = "addon-changed";

/** The browsers on this computer and whether the add-on is in them, kept
 * current while the screen is open (design/wireframes/OnboardingAddon,
 * MeetingsAddon). */
export function useAddon(preview = false) {
  const [browsers, setBrowsers] = useState<AddonBrowser[] | null>(null);
  const [status, setStatus] = useState<AddonStatus | null>(null);
  /** The browser "Add to …" was pressed for, until the add-on is in it. */
  const [adding, setAdding] = useState<{
    name: string;
    opened: AddonOpened;
  } | null>(null);
  const [failed, setFailed] = useState<string | null>(null);

  const reload = useCallback(async () => {
    const [b, s] = await Promise.all([
      commands.addonBrowsers(),
      commands.addonStatus(),
    ]);
    setBrowsers(b);
    setStatus(s);
    return b;
  }, []);

  useEffect(() => {
    reload();
    const unlisten = listen(CHANGED, () => reload());
    // Back from the browser: look again.
    const onFocus = () => reload();
    window.addEventListener("focus", onFocus);
    return () => {
      unlisten.then((stop) => stop());
      window.removeEventListener("focus", onFocus);
    };
  }, [reload]);

  // Done waiting once the add-on is in.
  useEffect(() => {
    if (adding && browsers?.some((b) => b.name === adding.name && b.added))
      setAdding(null);
  }, [browsers, adding]);

  const add = async (name: string) => {
    setFailed(null);
    if (preview) return;
    const result = await commands.addAddon(name);
    if (result.status === "ok") setAdding({ name, opened: result.data });
    else setFailed(name);
  };

  const snooze = async () => {
    if (!preview) await commands.snoozeAddon();
    reload();
  };

  /** "Check" on the steps: looks again now. */
  const check = async (name: string) => {
    if (preview) return false;
    const b = await reload();
    return b.some((x) => x.name === name && x.added);
  };

  return {
    browsers,
    status,
    adding,
    failed,
    add,
    snooze,
    check,
  };
}
