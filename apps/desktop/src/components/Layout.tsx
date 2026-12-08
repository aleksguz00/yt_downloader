import { CircleUser, Download, Link2, type LucideIcon, Search, Settings } from "lucide-react";
import { useTranslation } from "react-i18next";
import { NavLink, Outlet } from "react-router";

import type ru from "../i18n/locales/ru.json";
import styles from "./Layout.module.css";

type NavKey = keyof typeof ru.nav;

interface NavEntry {
  to: string;
  navKey: NavKey;
  icon: LucideIcon;
}

const MAIN_NAV: NavEntry[] = [
  { to: "/search", navKey: "search", icon: Search },
  { to: "/links", navKey: "links", icon: Link2 },
  { to: "/queue", navKey: "queue", icon: Download },
  { to: "/account", navKey: "account", icon: CircleUser },
];

const BOTTOM_NAV: NavEntry[] = [{ to: "/settings", navKey: "settings", icon: Settings }];

/** Каркас окна: боковая навигация слева, текущий экран справа. */
export function Layout() {
  return (
    <div className={styles.root}>
      <nav className={styles.sidebar}>
        <div className={styles.brand}>
          <span className={styles.logo} aria-hidden>
            <Download size={16} strokeWidth={2.5} />
          </span>
          YT Downloader
        </div>
        <NavList entries={MAIN_NAV} />
        <NavList entries={BOTTOM_NAV} />
      </nav>
      <main className={styles.content}>
        <Outlet />
      </main>
    </div>
  );
}

function NavList({ entries }: { entries: NavEntry[] }) {
  const { t } = useTranslation();
  return (
    <ul className={styles.navList}>
      {entries.map(({ to, navKey, icon: Icon }) => (
        <li key={to}>
          <NavLink
            to={to}
            className={({ isActive }) =>
              isActive ? `${styles.link} ${styles.active}` : styles.link
            }
          >
            <Icon size={20} />
            <span>{t(`nav.${navKey}`)}</span>
          </NavLink>
        </li>
      ))}
    </ul>
  );
}
