import { open } from "@tauri-apps/plugin-dialog";
import type { Account, AccountFeed, Browser, Keyring } from "@ytd/shared";
import {
  CircleCheck,
  CircleUser,
  FileText,
  Globe,
  ListChecks,
  LogOut,
  RefreshCw,
  ShieldCheck,
} from "lucide-react";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";

import { ErrorBox } from "../components/ErrorBox";
import { PageHeader } from "../components/PageHeader";
import { Segmented } from "../components/Segmented";
import { isErrorPayload } from "../lib/api";
import { ACCOUNT_FEEDS, FEED_PLAYLIST_URL, useAccount } from "../state/account-context";
import { BrowseContext } from "../state/browse-context";
import { useSettings } from "../state/settings-context";
import styles from "./AccountPage.module.css";
import { Loading, ToolsNotice, ViewScreen } from "./BrowseScreens";
import { FeedBody } from "./FeedGrid";

const BROWSER_LABEL: Record<Browser, string> = {
  firefox: "Firefox",
  zen: "Zen Browser",
  chrome: "Google Chrome",
  chromium: "Chromium",
  edge: "Microsoft Edge",
  brave: "Brave",
  opera: "Opera",
  vivaldi: "Vivaldi",
  whale: "Naver Whale",
};

/** Браузеры на Firefox: хранилища ключей у них нет, в Windows вход читается без помех. */
const FIREFOX_BASED: Browser[] = ["firefox", "zen"];

const KEYRINGS: Keyring[] = ["gnomeKeyring", "kwallet6", "kwallet5", "basicText"];

/** Причины, которые при входе можно объяснить точнее, чем общий текст ошибки. */
const LOGIN_ERRORS = ["loginRequired", "cookiesExpired", "cookiesUnreadable"] as const;
type LoginErrorKind = (typeof LOGIN_ERRORS)[number];

function loginErrorKind(e: unknown): LoginErrorKind | null {
  if (!isErrorPayload(e) || e.code !== "download" || !e.downloadKind) return null;
  const kind = e.downloadKind;
  return (LOGIN_ERRORS as readonly string[]).includes(kind) ? (kind as LoginErrorKind) : null;
}

/** Ошибка входа или проверки входа — с советом, что делать. */
function LoginError({ error, onRelogin }: { error: unknown; onRelogin?: () => void }) {
  const { t } = useTranslation();
  const kind = loginErrorKind(error);
  return (
    <>
      <ErrorBox error={error} text={kind ? t(`pages.account.loginErrors.${kind}`) : undefined} />
      {onRelogin && (
        <button type="button" className={styles.relogin} onClick={onRelogin}>
          <LogOut size={16} /> {t("pages.account.relogin")}
        </button>
      )}
    </>
  );
}

/** Аккаунт (этап 7): вход через cookies (ACC-1, ACC-4) и разделы аккаунта (ACC-2). */
export function AccountPage() {
  const { t } = useTranslation();
  const acc = useAccount();
  const top = acc.browse.views.at(-1);
  const signedIn = !!acc.account;
  const { showSection } = acc;
  // Раздел загружается при первом открытии страницы (и после входа), а не при запуске.
  useEffect(() => {
    if (signedIn) showSection();
  }, [signedIn, showSection]);

  let body;
  if (acc.account === undefined) body = null;
  else if (acc.account === null) body = <LoginForm />;
  else if (top) body = <ViewScreen key={top.id} view={top} />;
  else body = <SignedIn account={acc.account} />;

  return (
    <BrowseContext.Provider value={acc.browse}>
      <div className={styles.page}>
        <ToolsNotice text={t("pages.account.needComponents")} />
        {body}
      </div>
    </BrowseContext.Provider>
  );
}

// ---------- Вход ----------

function LoginForm() {
  const { t } = useTranslation();
  const acc = useAccount();
  const busy = acc.busy === "login";

  const benefits = [
    t("pages.account.about.feeds"),
    t("pages.account.about.restricted"),
    t("pages.account.about.everywhere"),
  ];

  return (
    <>
      <PageHeader title={t("pages.account.title")} />
      <section className={styles.login}>
        <div className={styles.loginHead}>
          <div className={styles.loginIcon}>
            <CircleUser size={28} strokeWidth={1.5} />
          </div>
          <div>
            <h2>{t("pages.account.login.title")}</h2>
            <p>{t("pages.account.login.subtitle")}</p>
          </div>
        </div>
        <BrowserLogin busy={busy} />
        {busy && (
          <Loading text={t("pages.account.checking")} hint={t("pages.account.checkingHint")} />
        )}
        {!busy && acc.error !== null && <LoginError error={acc.error} />}
      </section>

      <section className={styles.about}>
        <h2>{t("pages.account.about.title")}</h2>
        <ul>
          {benefits.map((text) => (
            <li key={text}>
              <CircleCheck size={16} />
              <span>{text}</span>
            </li>
          ))}
        </ul>
        <p className={styles.privacy}>
          <ShieldCheck size={16} />
          <span>
            {t("pages.account.about.how")} {t("pages.account.about.privacy")}
          </span>
        </p>
      </section>
    </>
  );
}

function BrowserLogin({ busy }: { busy: boolean }) {
  const { t } = useTranslation();
  const { appInfo } = useSettings();
  const acc = useAccount();
  const found = acc.browsers.filter((b) => b.found).map((b) => b.browser);
  const [picked, setPicked] = useState<Browser | null>(null);
  const [profile, setProfile] = useState("");
  const [keyring, setKeyring] = useState<Keyring | "auto">("auto");
  const browser = picked ?? found[0] ?? "firefox";
  const chromium = !FIREFOX_BASED.includes(browser);
  const linux = appInfo.os === "linux";
  // Найденные — первыми: их и стоит выбирать.
  const list = [...acc.browsers.filter((b) => b.found), ...acc.browsers.filter((b) => !b.found)];

  const login = () =>
    void acc.login({
      kind: "browser",
      browser,
      profile: profile.trim() || null,
      keyring: linux && chromium && keyring !== "auto" ? keyring : null,
    });

  return (
    <>
      <div className={styles.loginRow}>
        <select
          value={browser}
          disabled={busy}
          aria-label={t("pages.account.browser.label")}
          onChange={(e) => setPicked(e.target.value as Browser)}
        >
          {list.map((b) => (
            <option key={b.browser} value={b.browser}>
              {b.found
                ? BROWSER_LABEL[b.browser]
                : t("pages.account.browser.notFound", { browser: BROWSER_LABEL[b.browser] })}
            </option>
          ))}
        </select>
        <button type="button" data-variant="primary" disabled={busy} onClick={login}>
          <Globe size={16} />{" "}
          {t("pages.account.browser.login", { browser: BROWSER_LABEL[browser] })}
        </button>
      </div>
      {appInfo.os === "windows" && chromium && (
        <p className={styles.warn}>{t("pages.account.browser.windowsChromium")}</p>
      )}
      <details className={styles.more}>
        <summary>{t("pages.account.browser.more")}</summary>
        <div className={styles.moreBody}>
          <label className={styles.field}>
            <span>{t("pages.account.browser.profile")}</span>
            <input
              type="text"
              value={profile}
              disabled={busy}
              placeholder={t("pages.account.browser.profilePlaceholder")}
              spellCheck={false}
              onChange={(e) => setProfile(e.target.value)}
            />
            <small>{t("pages.account.browser.profileHint")}</small>
          </label>
          {linux && chromium && (
            <label className={styles.field}>
              <span>{t("pages.account.browser.keyring")}</span>
              <select
                value={keyring}
                disabled={busy}
                onChange={(e) => setKeyring(e.target.value as Keyring | "auto")}
              >
                <option value="auto">{t("pages.account.keyring.auto")}</option>
                {KEYRINGS.map((k) => (
                  <option key={k} value={k}>
                    {t(`pages.account.keyring.${k}`)}
                  </option>
                ))}
              </select>
              <small>{t("pages.account.browser.keyringHint")}</small>
            </label>
          )}
          <FileLogin busy={busy} />
        </div>
      </details>
    </>
  );
}

/** Запасной способ — файл cookies.txt: спрятан в «Дополнительно», обычному входу не мешает. */
function FileLogin({ busy }: { busy: boolean }) {
  const { t } = useTranslation();
  const acc = useAccount();
  const steps = [
    t("pages.account.file.step1"),
    t("pages.account.file.step2"),
    t("pages.account.file.step3"),
  ];

  const pick = async () => {
    const path = await open({
      multiple: false,
      directory: false,
      title: t("pages.account.file.pickTitle"),
      filters: [
        { name: "cookies.txt", extensions: ["txt"] },
        { name: t("pages.account.file.allFiles"), extensions: ["*"] },
      ],
    });
    if (typeof path === "string") await acc.login({ kind: "file", path });
  };

  return (
    <div className={styles.fileLogin}>
      <span className={styles.fileTitle}>{t("pages.account.file.title")}</span>
      <p className={styles.hint}>{t("pages.account.file.hint")}</p>
      <ol className={styles.steps}>
        {steps.map((text) => (
          <li key={text}>{text}</li>
        ))}
      </ol>
      <div>
        <button type="button" disabled={busy} onClick={() => void pick()}>
          <FileText size={16} /> {t("pages.account.file.pick")}
        </button>
      </div>
    </div>
  );
}

// ---------- Разделы аккаунта ----------

function SignedIn({ account }: { account: Account }) {
  const { t, i18n } = useTranslation();
  const acc = useAccount();
  const feed = acc.browse.feed;
  const playlistUrl = FEED_PLAYLIST_URL[acc.section];
  const checking = acc.busy === "check";
  const source =
    account.source.kind === "browser"
      ? t("pages.account.via.browser", { browser: BROWSER_LABEL[account.source.browser] })
      : t("pages.account.via.file");
  const checked = new Date(account.checkedAt * 1000).toLocaleString(i18n.language, {
    dateStyle: "medium",
    timeStyle: "short",
  });
  const sectionTitle = (s: AccountFeed) => t(`pages.account.sections.${s}`);

  return (
    <>
      <header className={styles.accountBar}>
        <div className={styles.avatar}>
          <CircleUser size={32} strokeWidth={1.5} />
        </div>
        <div className={styles.accountText}>
          <h1 title={account.name ?? undefined}>{account.name ?? t("pages.account.signedIn")}</h1>
          <p>
            {source} · {t("pages.account.checked", { time: checked })}
          </p>
        </div>
        <div className={styles.accountActions}>
          <button
            type="button"
            title={t("pages.account.checkHint")}
            disabled={checking}
            onClick={acc.check}
          >
            <RefreshCw size={16} className={checking ? styles.spin : undefined} />
            {t("pages.account.check")}
          </button>
          <button type="button" title={t("pages.account.logoutHint")} onClick={acc.logout}>
            <LogOut size={16} /> {t("pages.account.logout")}
          </button>
        </div>
      </header>

      {!checking && acc.error !== null && <LoginError error={acc.error} onRelogin={acc.logout} />}

      <div className={styles.sections}>
        <Segmented<AccountFeed>
          value={acc.section}
          options={ACCOUNT_FEEDS.map((s) => [s, sectionTitle(s)])}
          onChange={acc.setSection}
        />
      </div>
      <div className={styles.toolbar}>
        <button type="button" onClick={() => acc.showSection(true)}>
          <RefreshCw size={16} /> {t("pages.account.refresh")}
        </button>
        {playlistUrl && (
          <button
            type="button"
            title={t("pages.account.pickHint")}
            onClick={() =>
              acc.browse.openPlaylist({ url: playlistUrl, title: sectionTitle(acc.section) })
            }
          >
            <ListChecks size={16} /> {t("pages.search.channel.pick")}
          </button>
        )}
      </div>
      {feed && <FeedBody feed={feed} viewId={null} emptyText={t("pages.account.empty")} />}
    </>
  );
}
