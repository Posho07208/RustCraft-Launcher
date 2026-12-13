import { useState } from "react";
import { AlertTriangle, Loader2 } from "lucide-react";
import type { PageId } from "./lib/types";
import { useLauncher } from "./state/LauncherContext";
import { Titlebar } from "./components/Titlebar";
import { Sidebar } from "./components/Sidebar";
import { Toasts } from "./components/Toasts";
import { HomePage } from "./pages/Home";
import { LibraryPage } from "./pages/Library";
import { ExplorePage } from "./pages/Explore";
import { DownloadsPage } from "./pages/Downloads";
import { AdminPage } from "./pages/Admin";
import { SettingsPage } from "./pages/Settings";
import { ProfilePage } from "./pages/Profile";
import { AccountSetupPage } from "./pages/AccountSetup";
import logoUrl from "../assets/icon.svg";

export default function App() {
  const { ready, fatal, appVersion, needsAccountSetup } = useLauncher();
  const [page, setPage] = useState<PageId>("inicio");

  if (fatal) {
    return (
      <div className="app-shell">
        <Titlebar />
        <div className="boot-screen">
          <div className="boot-card">
            <AlertTriangle size={34} />
            <h1>No se pudo iniciar RustCraft</h1>
            <p>{fatal}</p>
            <p className="muted small">Revisa los permisos de la carpeta de datos o reinstala la aplicación.</p>
          </div>
        </div>
      </div>
    );
  }

  if (!ready) {
    return (
      <div className="app-shell">
        <Titlebar />
        <div className="boot-screen">
          <div className="boot-card">
            <img src={logoUrl} alt="" className="boot-logo" />
            <h1>RustCraft Launcher</h1>
            <p className="muted">Preparando catálogo, perfiles y entorno de Minecraft…</p>
            <Loader2 size={22} className="spin" />
          </div>
        </div>
      </div>
    );
  }

  if (needsAccountSetup) {
    return (
      <div className="app-shell">
        <Titlebar />
        <AccountSetupPage />
        <Toasts />
      </div>
    );
  }

  return (
    <div className="app-shell">
      <Titlebar />
      <div className="app-body">
        <Sidebar page={page} onNavigate={setPage} />
        <main className="content">
          {page === "inicio" && <HomePage onNavigate={setPage} />}
          {page === "biblioteca" && <LibraryPage onNavigate={setPage} />}
          {page === "explorar" && <ExplorePage onNavigate={setPage} />}
          {page === "descargas" && <DownloadsPage />}
          {page === "administracion" && <AdminPage />}
          {page === "ajustes" && <SettingsPage />}
          {page === "perfil" && <ProfilePage onOpenSettings={() => setPage("ajustes")} />}
          <footer className="app-footer">
            <span>RustCraft Launcher {appVersion}</span>
            <span>No afiliado a Mojang Studios ni Microsoft.</span>
          </footer>
        </main>
      </div>
      <Toasts />
    </div>
  );
}
