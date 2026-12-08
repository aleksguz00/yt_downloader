import { CircleUser } from "lucide-react";
import { useTranslation } from "react-i18next";

import { PageHeader } from "../components/PageHeader";
import { StubNotice } from "../components/StubNotice";

export function AccountPage() {
  const { t } = useTranslation();
  return (
    <>
      <PageHeader title={t("pages.account.title")} />
      <StubNotice icon={CircleUser} text={t("pages.account.stub")} />
    </>
  );
}
