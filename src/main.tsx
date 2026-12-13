import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import App from "./App";
import { LauncherProvider } from "./state/LauncherContext";
import "./styles.css";

createRoot(document.getElementById("root") as HTMLElement).render(
  <StrictMode>
    <LauncherProvider>
      <App />
    </LauncherProvider>
  </StrictMode>,
);
