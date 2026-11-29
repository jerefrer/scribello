// A reminder of the keyboard shortcuts, opened from the transcript top bar.

import type { ReactNode } from "react";
import type { Settings } from "../lib/api";
import { useI18n } from "../lib/i18n";
import { MOD, prettyAccelerator } from "../lib/shortcuts";
import { useApp } from "../state";
import { Kbd, Popover } from "../components/ui";

export function ShortcutsHelp({ anchor, settings, onClose }: { anchor: DOMRect; settings: Settings; onClose: () => void }) {
  const { t } = useI18n();
  const { setView } = useApp();
  const accel = (a: string) => prettyAccelerator(a).map((k) => <Kbd key={k}>{k}</Kbd>);
  const n = settings.skipSeconds;

  return (
    <Popover anchor={new DOMRect(anchor.right - 320, anchor.top, 320, anchor.height)} onClose={onClose} width={320}>
      <div className="px-1 pb-1">
        <Heading>{t("shortcuts.everywhere")}</Heading>
        <Row label={t("shortcuts.mediaKeys")}>
          <Kbd>⏮</Kbd>
          <Kbd>⏯</Kbd>
          <Kbd>⏭</Kbd>
        </Row>
        <Row label={t("settings.playPause")}>{accel(settings.shortcutPlayPause)}</Row>
        <Row label={t("player.back", { n })}>{accel(settings.shortcutBack)}</Row>
        <Row label={t("player.forward", { n })}>{accel(settings.shortcutForward)}</Row>

        <Heading className="mt-3">{t("shortcuts.inTranscript")}</Heading>
        <Row label={t("shortcuts.playFromWord")}>
          <Kbd>{t("shortcuts.click")}</Kbd>
        </Row>
        <Row label={t("shortcuts.placeCursor")}>
          <Kbd>{MOD.replace("+", "")}</Kbd>
          <Kbd>{t("shortcuts.click")}</Kbd>
        </Row>
        <Row label={t("shortcuts.find")}>
          <Kbd>{MOD.replace("+", "")}</Kbd>
          <Kbd>F</Kbd>
        </Row>

        <button
          onClick={() => {
            onClose();
            setView({ kind: "settings" });
          }}
          className="mt-3 text-[13px] font-medium text-accent hover:text-accent-strong"
        >
          {t("shortcuts.change")}
        </button>
      </div>
    </Popover>
  );
}

function Heading({ children, className = "" }: { children: ReactNode; className?: string }) {
  return <div className={`mb-1 text-[11.5px] font-semibold uppercase tracking-wide text-muted ${className}`}>{children}</div>;
}

function Row({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="flex h-8 items-center justify-between gap-3 text-[13.5px] text-ink">
      <span className="truncate">{label}</span>
      <span className="flex flex-none gap-1">{children}</span>
    </div>
  );
}
