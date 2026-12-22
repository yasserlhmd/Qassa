import "./legacyPrefs";
import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import "./styles.css";
import "./phone.css";
import "./workspace.css";
import "./vibe.css";
import { markPhone } from "./platform";
import { keepPopsOnScreen } from "./popFit";

markPhone();
keepPopsOnScreen();

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);
