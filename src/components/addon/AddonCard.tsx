import React, { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Globe } from "lucide-react";
import { Spinner } from "../ui/Spinner";
import { DoneMark } from "../shared/DoneMark";
import { AddonSteps } from "./AddonSteps";
import { useAddon } from "./useAddon";

const primary =
  "min-h-9 inline-flex items-center justify-center gap-2 rounded-full border border-transparent bg-linear-to-b from-[#3a78ff] to-[#2a5ff0] px-[18px] text-[13px] font-medium text-white shadow-[0_8px_30px_rgba(47,107,255,0.35)] cursor-pointer hover:brightness-110 focus-visible:outline-2 focus-visible:outline-accent-soft";

/** The Meetings tab's card: one button to add Bolke to the browser a call
 * just happened in without it (design/wireframes/MeetingsAddon.dc.html).
 * "Not now" hides it for two weeks; once the add-on is in, it says so and
 * goes. */
export const AddonCard: React.FC = () => {
  const { t } = useTranslation();
  const addon = useAddon();
  const suggest = addon.status?.suggest ?? null;
  // Remembered so "Added" can show after the suggestion is gone.
  const [shown, setShown] = useState<string | null>(null);
  const [done, setDone] = useState(false);

  useEffect(() => {
    if (suggest) setShown(suggest.name);
  }, [suggest?.name]);

  const added =
    !!shown && !!addon.browsers?.some((b) => b.name === shown && b.added);
  useEffect(() => {
    if (!added) return;
    const timer = setTimeout(() => setDone(true), 4000);
    return () => clearTimeout(timer);
  }, [added]);

  if (!shown || done || (!suggest && !added)) return null;
  const waiting = addon.adding?.name === shown;
  const steps = waiting && !addon.adding?.opened.store;

  return (
    <section
      aria-label={t("addon.cardTitle")}
      className="flex flex-col gap-3 rounded-[18px] border border-[rgba(58,120,255,0.55)] bg-[rgba(12,18,40,0.75)] px-[18px] py-4 animate-rise motion-reduce:animate-none"
    >
      <div className="flex flex-wrap items-center gap-[14px]">
        <span
          aria-hidden="true"
          className="grid size-[38px] shrink-0 place-items-center rounded-[12px] bg-wash text-ink-2"
        >
          <Globe size={18} />
        </span>
        <div className="flex min-w-[220px] flex-1 flex-col gap-[3px]">
          <span className="text-[14px] font-medium text-text">
            {added
              ? t("addon.cardAddedTitle", { name: shown })
              : t("addon.cardTitle")}
          </span>
          <span className="text-[12px] leading-[1.45] text-ink-2">
            {added
              ? t("addon.cardAddedText", { name: shown })
              : t("addon.cardText", { name: shown })}
          </span>
        </div>
        {added ? (
          <span
            role="status"
            className="inline-flex items-center gap-[6px] text-small font-semibold text-moss animate-rise motion-reduce:animate-none"
          >
            <DoneMark />
            {t("addon.added")}
          </span>
        ) : waiting ? (
          <span className="inline-flex items-center gap-2 text-[12px] text-ink-2 animate-fade motion-reduce:animate-none">
            <Spinner className="shrink-0" />
            {t("addon.waiting")}
          </span>
        ) : (
          <div className="flex items-center gap-1">
            <button
              type="button"
              className={primary}
              onClick={() => addon.add(shown)}
            >
              {t("addon.add", { name: shown })}
            </button>
            <button
              type="button"
              onClick={addon.snooze}
              className="min-h-9 cursor-pointer rounded-full border-0 bg-transparent px-3 text-[13px] font-medium text-ink-2 hover:text-text"
            >
              {t("addon.notNow")}
            </button>
          </div>
        )}
      </div>
      {addon.failed && (
        <span role="alert" className="text-[12px] text-warning">
          {t("addon.failed", { name: addon.failed })}
        </span>
      )}
      {steps && addon.adding && (
        <AddonSteps
          browser={shown}
          folder={addon.adding.opened.folder}
          onOpenPage={() => addon.add(shown)}
          onCheck={() => addon.check(shown)}
        />
      )}
    </section>
  );
};

/** A meeting's People tab, when its names were only guessed: the same one
 * button, for next time. */
export const AddonPeopleHint: React.FC = () => {
  const { t } = useTranslation();
  const addon = useAddon();
  const browser = addon.status?.missing_in;
  if (!browser || browser.added) return null;
  const waiting = addon.adding?.name === browser.name;
  return (
    <div className="flex flex-col gap-3 rounded-[16px] border border-line-strong bg-[rgba(12,18,40,0.6)] px-4 py-3 animate-rise motion-reduce:animate-none">
      <div className="flex flex-wrap items-center gap-[14px]">
        <p className="m-0 min-w-[220px] flex-1 text-[13px] leading-[1.5] text-[#c9d3ee]">
          {t("addon.peopleHint", { name: browser.name })}
        </p>
        {waiting ? (
          <span className="inline-flex items-center gap-2 text-[12px] text-ink-2">
            <Spinner className="shrink-0" />
            {t("addon.waiting")}
          </span>
        ) : (
          <button
            type="button"
            className={primary}
            onClick={() => addon.add(browser.name)}
          >
            {t("addon.add", { name: browser.name })}
          </button>
        )}
      </div>
      {waiting && addon.adding && !addon.adding.opened.store && (
        <AddonSteps
          browser={browser.name}
          folder={addon.adding.opened.folder}
          onOpenPage={() => addon.add(browser.name)}
          onCheck={() => addon.check(browser.name)}
        />
      )}
    </div>
  );
};
