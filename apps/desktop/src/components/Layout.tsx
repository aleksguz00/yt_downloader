import {
  CircleUser,
  Download,
  History,
  Link2,
  type LucideIcon,
  Package,
  Search,
  Settings,
} from "lucide-react";
import { useEffect } from "react";
import { useTranslation } from "react-i18next";
import { NavLink, Outlet, useNavigate } from "react-router";

import type ru from "../i18n/locales/ru.json";
import { events } from "../lib/api";
import { useDeps } from "../state/deps-context";
import { useJobs } from "../state/jobs-context";
import { AppUpdateCard } from "./AppUpdateCard";
import styles from "./Layout.module.css";
import { SetupDialog } from "./SetupDialog";

type NavKey = keyof typeof ru.nav;

interface NavEntry {
  to: string;
  navKey: NavKey;
  icon: LucideIcon;
  /** Показать точку-индикатор «требует внимания». */
  attention?: boolean;
  /** Число справа (активные загрузки); 0 — не показывать. */
  badge?: number;
}

/** Каркас окна: боковая навигация слева, текущий экран справа. */
export function Layout() {
  const { needsAttention } = useDeps();
  const { activeCount } = useJobs();
  const navigate = useNavigate();
  // Нажали на уведомление о завершении загрузок — показываем очередь.
  useEffect(() => {
    const subscription = events.onNotificationClicked(() => void navigate("/queue"));
    return () => void subscription.then((unlisten) => unlisten());
  }, [navigate]);
  const mainNav: NavEntry[] = [
    { to: "/search", navKey: "search", icon: Search },
    { to: "/links", navKey: "links", icon: Link2 },
    { to: "/queue", navKey: "queue", icon: Download, badge: activeCount },
    { to: "/history", navKey: "history", icon: History },
    { to: "/account", navKey: "account", icon: CircleUser },
  ];
  const bottomNav: NavEntry[] = [
    { to: "/components", navKey: "components", icon: Package, attention: needsAttention },
    { to: "/settings", navKey: "settings", icon: Settings },
  ];
  return (
    <div className={styles.root}>
      <nav className={styles.sidebar}>
        <div className={styles.brand}>
          <span className={styles.logo} aria-hidden>
            <Download size={16} strokeWidth={2.5} />
          </span>
          <span className={styles.brandText}>YT Downloader</span>
        </div>
        <NavList entries={mainNav} />
        <div className={styles.bottom}>
          <AppUpdateCard />
          <NavList entries={bottomNav} />
        </div>
      </nav>
      <main className={styles.content}>
        <Outlet />
      </main>
      <SetupDialog />
    </div>
  );
}

function NavList({ entries }: { entries: NavEntry[] }) {
  const { t } = useTranslation();
  return (
    <ul className={styles.navList}>
      {entries.map(({ to, navKey, icon: Icon, attention, badge }) => (
        <li key={to}>
          <NavLink
            to={to}
            title={t(`nav.${navKey}`)}
            className={({ isActive }) =>
              isActive ? `${styles.link} ${styles.active}` : styles.link
            }
          >
            <Icon size={20} />
            <span className={styles.text}>{t(`nav.${navKey}`)}</span>
            {attention && <span className={styles.dot} aria-label="!" />}
            {!!badge && <span className={styles.badge}>{badge}</span>}
          </NavLink>
        </li>
      ))}
    </ul>
  );
}
