import { X } from "lucide-react";
import { SPOKEN_LANGUAGES, useI18n, type Key } from "../lib/i18n";
import { Select } from "./ui";

/** The languages spoken in a recording: chips plus an "add" menu; none means automatic detection. */
export function LanguagePicker({ value, onChange }: { value: string[]; onChange: (v: string[]) => void }) {
  const { t } = useI18n();
  const name = (code: string) => t(`lang.${code}` as Key);
  const remaining = SPOKEN_LANGUAGES.filter((l) => !value.includes(l));

  return (
    <div className="space-y-2">
      <div className="flex min-h-9 flex-wrap items-center gap-1.5">
        {value.length === 0 && <span className="text-sm text-muted">{t("new.languageAuto")}</span>}
        {value.map((code) => (
          <span key={code} className="flex h-8 items-center gap-1 rounded-lg bg-sunk pl-3 pr-1 text-[13px] font-medium text-ink">
            {name(code)}
            <button
              type="button"
              onClick={() => onChange(value.filter((c) => c !== code))}
              aria-label={t("new.languageRemove", { language: name(code) })}
              className="flex h-6 w-6 items-center justify-center rounded-md text-muted hover:bg-line hover:text-ink"
            >
              <X size={13} strokeWidth={2} />
            </button>
          </span>
        ))}
      </div>
      {remaining.length > 0 && (
        <Select<string>
          value=""
          onChange={(code) => code && onChange([...value, code])}
          options={[{ value: "", label: t("new.languageAdd") }, ...remaining.map((l) => ({ value: l as string, label: name(l) }))]}
        />
      )}
    </div>
  );
}
