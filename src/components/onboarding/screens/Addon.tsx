import React from "react";
import { useTranslation } from "react-i18next";
import { Globe } from "lucide-react";
import type { AddonBrowser } from "@/bindings";
import { Button } from "../../ui/Button";
import { Spinner } from "../../ui/Spinner";
import { DoneMark } from "../../shared/DoneMark";
import { AddonSteps } from "../../addon/AddonSteps";
import { useAddon } from "../../addon/useAddon";
import { OnboardingShell, ScreenHeader, ScreenMain } from "../OnboardingShell";
import { useOnboardingStore } from "../onboardingStore";

/** One browser: added, waiting for the add-on, or a button to add it. */
const BrowserRow: React.FC<{
  index: number;
  browser: AddonBrowser;
  waiting: boolean;
  onAdd: () => void;
}> = ({ index, browser, waiting, onAdd }) => {
  const { t } = useTranslation();
  const note = browser.added
    ? t("addon.noteAdded", { name: browser.name })
    : !browser.can_add
      ? t("addon.noteNotYet")
      : browser.in_store
        ? t("addon.noteStore")
        : t("addon.noteSteps");
  return (
    <div
      className="grid grid-cols-[38px_1fr_minmax(112px,auto)] items-center gap-[14px] py-[12px] [&+&]:border-t [&+&]:border-line animate-rise [animation-fill-mode:both] motion-reduce:animate-none"
      style={{ animationDelay: `${index * 70}ms` }}
    >
      <span className="grid size-[38px] place-items-center rounded-[10px] bg-wash text-ink-2">
        <Globe size={18} aria-hidden="true" />
      </span>
      <div className="min-w-0">
        <b className="block font-display text-row font-[650] leading-[1.3]">
          {browser.name}
          {browser.default && (
            <span className="ms-2 text-[12px] font-normal text-[#8fb4ff]">
              {t("addon.defaultBrowser")}
            </span>
          )}
        </b>
        <p className="mt-[2px] mb-0 text-small leading-[1.45] text-ink-2">
          {note}
        </p>
      </div>
      {browser.added ? (
        <span className="inline-flex items-center justify-self-end gap-[6px] text-small font-semibold text-moss animate-rise motion-reduce:animate-none">
          <DoneMark />
          {t("addon.added")}
        </span>
      ) : waiting ? (
        <span className="inline-flex items-center justify-self-end gap-[6px] text-small text-ink-3 animate-fade motion-reduce:animate-none">
          <Spinner className="shrink-0" />
          {t("addon.waiting")}
        </span>
      ) : browser.can_add ? (
        <Button
          variant={browser.default ? "primary" : "secondary"}
          size="md"
          onClick={onAdd}
          className="justify-self-end"
        >
          {t("addon.add", { name: browser.name })}
        </Button>
      ) : (
        <span className="justify-self-end text-small text-ink-3">
          {t("addon.notYet")}
        </span>
      )}
    </div>
  );
};

/** First launch: add Bolke to the browser for real names in calls
 * (design/wireframes/OnboardingAddon.dc.html). Can be skipped. */
export const Addon: React.FC<{
  progress: { index: number; count: number };
  isMac: boolean;
  onBack: () => void;
  onContinue: () => void;
}> = ({ progress, isMac, onBack, onContinue }) => {
  const { t } = useTranslation();
  const { preview } = useOnboardingStore();
  const addon = useAddon(preview);
  const browsers = addon.browsers ?? [];
  const anyAdded = browsers.some((b) => b.added);
  const steps = addon.adding && !addon.adding.opened.store;

  return (
    <OnboardingShell
      progress={progress}
      onBack={onBack}
      hint={
        addon.failed
          ? t("addon.failed", { name: addon.failed })
          : anyAdded
            ? ""
            : t(isMac ? "addon.laterMac" : "addon.laterOther")
      }
      hintTone={addon.failed ? "warning" : "quiet"}
      primary={
        <Button
          variant={anyAdded ? "primary" : "secondary"}
          size="lg"
          onClick={onContinue}
        >
          {anyAdded ? t("onboarding.shell.continue") : t("addon.skip")}
        </Button>
      }
    >
      <ScreenMain
        layout="top"
        header={
          <ScreenHeader title={t("addon.title")} sub={t("addon.subtitle")} />
        }
      >
        <div className="flex w-full flex-col gap-[12px] overflow-y-auto">
          <div className="flex w-full flex-col rounded-panel border border-line-strong px-[20px] py-[2px] text-start">
            {browsers.map((b, i) => (
              <BrowserRow
                key={b.name}
                index={i}
                browser={b}
                waiting={addon.adding?.name === b.name}
                onAdd={() => addon.add(b.name)}
              />
            ))}
          </div>
          {steps && addon.adding && (
            <AddonSteps
              browser={addon.adding.name}
              folder={addon.adding.opened.folder}
              onOpenPage={() => addon.add(addon.adding!.name)}
              onCheck={() => addon.check(addon.adding!.name)}
            />
          )}
        </div>
      </ScreenMain>
    </OnboardingShell>
  );
};
