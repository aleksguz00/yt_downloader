import { Link2 } from "lucide-react";
import { useTranslation } from "react-i18next";

import { PageHeader } from "../components/PageHeader";
import { StubNotice } from "../components/StubNotice";

export function LinksPage() {
  const { t } = useTranslation();
  return (
    <>
      <PageHeader title={t("pages.links.title")} />
      <StubNotice icon={Link2} text={t("pages.links.stub")} />
    </>
  );
}
