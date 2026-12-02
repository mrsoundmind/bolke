import React, { useEffect, useState } from "react";
import { Trans, useTranslation } from "react-i18next";
import { useOsType } from "@/hooks/useOsType";
import { copyToClipboard } from "../settings/history/clipboard";

const Key: React.FC<{ children?: React.ReactNode }> = ({ children }) => (
  <kbd className="mx-[2px] rounded-[6px] border border-line-strong bg-wash px-[6px] py-[1px] font-mono text-[12px] text-text">
    {children}
  </kbd>
);

const button =
  "min-h-8 shrink-0 cursor-pointer rounded-full border border-line-strong bg-transparent px-[14px] text-[12px] text-text hover:border-accent-soft";

/** Each step rises in this long after the one before. */
const STAGGER_MS = 90;

/** One step: what to do, and a button that goes straight there. */
const Step: React.FC<{
  index: number;
  i18nKey: string;
  action: React.ReactNode;
}> = ({ index, i18nKey, action }) => (
  <li
    className="flex flex-wrap items-center gap-x-3 gap-y-2 animate-rise [animation-fill-mode:both] motion-reduce:animate-none"
    style={{ animationDelay: `${(index + 1) * STAGGER_MS}ms` }}
  >
    <span
      aria-hidden="true"
      className="grid size-[22px] shrink-0 place-items-center rounded-full bg-[#1a2650] text-[11px] font-semibold text-[#c3d6ff]"
    >
      {index + 1}
    </span>
    <span className="min-w-[200px] flex-1">
      <Trans
        i18nKey={i18nKey}
        components={{ b: <b className="font-semibold" />, k: <Key /> }}
      />
    </span>
    {action}
  </li>
);

/** The three steps on a browser's add-ons page, until Bolke is in its
 * store, each with its own button. A browser lets only its user turn on
 * Developer mode and pick the folder, so the buttons take them there. */
export const AddonSteps: React.FC<{
  browser: string;
  /** The add-on's folder, already copied once. */
  folder: string;
  onOpenPage: () => void;
  /** Looks again; true once the add-on is in. */
  onCheck: () => Promise<boolean>;
}> = ({ browser, folder, onOpenPage, onCheck }) => {
  const { t } = useTranslation();
  const os = useOsType();
  const [copied, setCopied] = useState(false);
  const [notYet, setNotYet] = useState(false);

  useEffect(() => {
    if (!copied) return;
    const timer = setTimeout(() => setCopied(false), 2000);
    return () => clearTimeout(timer);
  }, [copied]);

  const step2 =
    os === "macos"
      ? "addon.step2Mac"
      : os === "windows"
        ? "addon.step2Windows"
        : "addon.step2Linux";

  return (
    <div
      role="region"
      aria-live="polite"
      className="flex w-full flex-col gap-[10px] rounded-[16px] border border-[#3a78ff] bg-[rgba(14,22,52,0.9)] px-[18px] py-[14px] text-start animate-rise motion-reduce:animate-none"
    >
      <span className="text-[13px] font-medium text-[#c3d6ff]">
        {t("addon.stepsIntro", { name: browser })}
      </span>
      <ol className="m-0 flex list-none flex-col gap-[10px] p-0 text-[13px] leading-[1.5] text-[#c9d3ee]">
        <Step
          index={0}
          i18nKey="addon.step1"
          action={
            <button type="button" className={button} onClick={onOpenPage}>
              {t("addon.openPage")}
            </button>
          }
        />
        <Step
          index={1}
          i18nKey={step2}
          action={
            <button
              type="button"
              className={button}
              onClick={async () => setCopied(await copyToClipboard(folder))}
            >
              <span
                key={copied ? "copied" : "copy"}
                className="inline-block animate-fade motion-reduce:animate-none"
              >
                {copied ? t("addon.copied") : t("addon.copyFolder")}
              </span>
            </button>
          }
        />
        <Step
          index={2}
          i18nKey="addon.step3"
          action={
            <span className="inline-flex shrink-0 items-center gap-2">
              {notYet && (
                <span className="text-[12px] text-ink-2 animate-fade motion-reduce:animate-none">
                  {t("addon.notIn", { name: browser })}
                </span>
              )}
              <button
                type="button"
                className={button}
                onClick={async () => setNotYet(!(await onCheck()))}
              >
                {t("addon.check")}
              </button>
            </span>
          }
        />
      </ol>
    </div>
  );
};
