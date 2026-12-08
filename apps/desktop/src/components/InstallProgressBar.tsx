import type { InstallProgress } from "@ytd/shared";
import { useTranslation } from "react-i18next";

import { formatBytes } from "../lib/format";
import { ProgressBar } from "./ProgressBar";

/** Прогресс установки компонента с подписью этапа. */
export function InstallProgressBar({ progress }: { progress: InstallProgress | undefined }) {
  const { t, i18n } = useTranslation();
  if (!progress) return <ProgressBar value={null} label={t("components.phase.starting")} />;

  const { phase, downloaded, total } = progress;
  if (phase === "downloading") {
    const done = formatBytes(downloaded, i18n.language);
    return total ? (
      <ProgressBar
        value={downloaded / total}
        label={t("components.phase.downloading", {
          done,
          total: formatBytes(total, i18n.language),
        })}
      />
    ) : (
      <ProgressBar value={null} label={t("components.phase.downloadingNoTotal", { done })} />
    );
  }
  return <ProgressBar value={phase === "done" ? 1 : null} label={t(`components.phase.${phase}`)} />;
}
