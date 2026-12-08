import { Download } from "lucide-react";
import { useTranslation } from "react-i18next";

import { PageHeader } from "../components/PageHeader";
import { StubNotice } from "../components/StubNotice";

export function QueuePage() {
  const { t } = useTranslation();
  return (
    <>
      <PageHeader title={t("pages.queue.title")} />
      <StubNotice icon={Download} text={t("pages.queue.stub")} />
    </>
  );
}
