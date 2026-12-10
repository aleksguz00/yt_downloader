import { createHashRouter, Navigate } from "react-router";
import { RouterProvider } from "react-router/dom";

import { Layout } from "./components/Layout";
import { AccountPage } from "./pages/AccountPage";
import { ComponentsPage } from "./pages/ComponentsPage";
import { HistoryPage } from "./pages/HistoryPage";
import { LinksPage } from "./pages/LinksPage";
import { QueuePage } from "./pages/QueuePage";
import { SearchPage } from "./pages/SearchPage";
import { SettingsPage } from "./pages/SettingsPage";

// Hash-роутер (#/search): адреса не зависят от того, как Tauri отдаёт файлы интерфейса.
const router = createHashRouter([
  {
    path: "/",
    element: <Layout />,
    children: [
      { index: true, element: <Navigate to="/search" replace /> },
      { path: "search", element: <SearchPage /> },
      { path: "links", element: <LinksPage /> },
      { path: "queue", element: <QueuePage /> },
      { path: "history", element: <HistoryPage /> },
      { path: "account", element: <AccountPage /> },
      { path: "components", element: <ComponentsPage /> },
      { path: "settings", element: <SettingsPage /> },
      { path: "*", element: <Navigate to="/search" replace /> },
    ],
  },
]);

export function App() {
  return <RouterProvider router={router} />;
}
