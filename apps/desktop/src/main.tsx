import "./styles/global.css";
import "./i18n";

import { StrictMode } from "react";
import { createRoot } from "react-dom/client";

import { App } from "./App";
import { installGlobalErrorLogging } from "./lib/logger";
import { AccountProvider } from "./state/AccountProvider";
import { AppUpdateProvider } from "./state/AppUpdateProvider";
import { BatchProvider } from "./state/BatchProvider";
import { DepsProvider } from "./state/DepsProvider";
import { JobsProvider } from "./state/JobsProvider";
import { LinksProvider } from "./state/LinksProvider";
import { PlaylistProvider } from "./state/PlaylistProvider";
import { SearchProvider } from "./state/SearchProvider";
import { SettingsProvider } from "./state/SettingsProvider";

installGlobalErrorLogging();

const root = document.getElementById("root");
if (!root) throw new Error("#root element not found");

createRoot(root).render(
  <StrictMode>
    <SettingsProvider>
      {/* Выше остальных: от входа в аккаунт зависят тексты ошибок во всём приложении. */}
      <AccountProvider>
        <DepsProvider>
          <JobsProvider>
            <PlaylistProvider>
              <LinksProvider>
                <BatchProvider>
                  <SearchProvider>
                    <AppUpdateProvider>
                      <App />
                    </AppUpdateProvider>
                  </SearchProvider>
                </BatchProvider>
              </LinksProvider>
            </PlaylistProvider>
          </JobsProvider>
        </DepsProvider>
      </AccountProvider>
    </SettingsProvider>
  </StrictMode>,
);
