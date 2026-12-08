import { Search } from "lucide-react";
import { useTranslation } from "react-i18next";

import { StubNotice } from "../components/StubNotice";
import styles from "./SearchPage.module.css";

export function SearchPage() {
  const { t } = useTranslation();
  return (
    <>
      <div className={styles.searchBar}>
        <Search size={18} />
        <input type="search" placeholder={t("pages.search.placeholder")} disabled />
      </div>
      <StubNotice icon={Search} text={t("pages.search.stub")} />
    </>
  );
}
