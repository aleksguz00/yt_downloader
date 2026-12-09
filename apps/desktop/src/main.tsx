import "./styles/global.css";
import "./i18n";

import { StrictMode } from "react";
import { createRoot } from "react-dom/client";

import { App } from "./App";
import { installGlobalErrorLogging } from "./lib/logger";
import { AppUpdateProvider } from "./state/AppUpdateProvider";
import { DepsProvider } from "./state/DepsProvider";
import { JobsProvider } from "./state/JobsProvider";
import { LinksProvider } from "./state/LinksProvider";
import { SettingsProvider } from "./state/SettingsProvider";

installGlobalErrorLogging();

const root = document.getElementById("root");
if (!root) throw new Error("#root element not found");

createRoot(root).render(
  <StrictMode>
    <SettingsProvider>
      <DepsProvider>
        <JobsProvider>
          <LinksProvider>
            <AppUpdateProvider>
              <App />
            </AppUpdateProvider>
          </LinksProvider>
        </JobsProvider>
      </DepsProvider>
    </SettingsProvider>
  </StrictMode>,
);
