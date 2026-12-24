import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { ErrorBoundary } from "./components/ErrorBoundary";
import { SettingsProvider } from "./settings/SettingsContext";
import { turnOffBrowserFeatures } from "./lib/browser";
import { applyTheme, loadSettings } from "./lib/settings";
import "./index.css";
import "./i18n";

// Apply the saved theme before the first render to avoid a flash
applyTheme(loadSettings().theme);

// While developing, reloading and the inspector are needed
if (!import.meta.env.DEV) turnOffBrowserFeatures();

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <ErrorBoundary>
      <SettingsProvider>
        <App />
      </SettingsProvider>
    </ErrorBoundary>
  </React.StrictMode>,
);
