import React from "react";
import { Trans, useTranslation } from "react-i18next";
import { useOsType } from "@/hooks/useOsType";

const Key: React.FC<{ children?: React.ReactNode }> = ({ children }) => (
  <kbd className="mx-[2px] rounded-[6px] border border-line-strong bg-wash px-[6px] py-[1px] font-mono text-[12px] text-text">
    {children}
  </kbd>
);

/** The three steps on a browser's add-ons page, until Bolke is in its
 * store. The folder is already copied. */
export const AddonSteps: React.FC<{
  browser: string;
  onOpenAgain: () => void;
  onShowFolder: () => void;
}> = ({ browser, onOpenAgain, onShowFolder }) => {
  const { t } = useTranslation();
  const os = useOsType();
  const step3 =
    os === "macos"
      ? "addon.step3Mac"
      : os === "windows"
        ? "addon.step3Windows"
        : "addon.step3Linux";
  const parts = { b: <b className="font-semibold" />, k: <Key /> };
  const link =
    "min-h-8 rounded-full border border-line-strong px-[14px] text-[12px] text-text hover:border-accent-soft cursor-pointer bg-transparent";
  return (
    <div
      role="region"
      aria-live="polite"
      className="flex w-full flex-col gap-[10px] rounded-[16px] border border-[#3a78ff] bg-[rgba(14,22,52,0.9)] px-[18px] py-[14px] text-start"
    >
      <span className="text-[13px] font-medium text-[#c3d6ff]">
        {t("addon.stepsIntro", { name: browser })}
      </span>
      <ol className="m-0 flex list-decimal flex-col gap-[6px] ps-[20px] text-[13px] leading-[1.5] text-[#c9d3ee]">
        <li>
          <Trans i18nKey="addon.step1" components={parts} />
        </li>
        <li>
          <Trans i18nKey="addon.step2" components={parts} />
        </li>
        <li>
          <Trans i18nKey={step3} components={parts} />
        </li>
      </ol>
      <div className="flex flex-wrap gap-2">
        <button type="button" className={link} onClick={onOpenAgain}>
          {t("addon.openAgain")}
        </button>
        <button type="button" className={link} onClick={onShowFolder}>
          {t("addon.showFolder")}
        </button>
      </div>
    </div>
  );
};
