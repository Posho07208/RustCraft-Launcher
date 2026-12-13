import {
  Compass,
  Download,
  Home,
  Library,
  Settings,
  ShieldCheck,
  User,
  Sparkles,
} from "lucide-react";
import type { PageId } from "../lib/types";
import { useLauncher } from "../state/LauncherContext";
import { statusLabel } from "../lib/accounts";
import { AccountBadge } from "./AccountBadge";
import { PlayerAvatar } from "./PlayerAvatar";
import logoUrl from "../../assets/icon.svg";

interface SidebarProps {
  page: PageId;
  onNavigate: (page: PageId) => void;
}

const NAV: { id: PageId; label: string; icon: typeof Home }[] = [
  { id: "inicio", label: "Inicio", icon: Home },
  { id: "biblioteca", label: "Biblioteca", icon: Library },
  { id: "explorar", label: "Explorar", icon: Compass },
  { id: "descargas", label: "Descargas", icon: Download },
  { id: "administracion", label: "Administración", icon: ShieldCheck },
  { id: "ajustes", label: "Configuración", icon: Settings },
  { id: "perfil", label: "Perfil", icon: User },
];

const CATALOG_SOURCE_LABEL: Record<string, string> = {
  remote: "Catálogo sincronizado desde GitHub",
  cache: "Catálogo en caché (sin conexión)",
  seed: "Catálogo local incluido en la app",
};

export function Sidebar({ page, onNavigate }: SidebarProps) {
  const { account, accounts, instances, installs, catalog } = useLauncher();
  const activeView = accounts?.accounts.find((item) => item.id === accounts.activeId) ?? null;
  const installing = Object.values(installs).filter((item) => !item.done).length;
  const catalogLabel = CATALOG_SOURCE_LABEL[catalog?.source ?? "seed"] ?? CATALOG_SOURCE_LABEL.seed;

  return (
    <aside className="sidebar">
      <div className="sidebar-brand">
        <img src={logoUrl} alt="RustCraft" />
        <div>
          <strong>RustCraft</strong>
          <span>Launcher</span>
        </div>
      </div>

      <nav className="sidebar-nav" aria-label="Navegación principal">
        {NAV.map(({ id, label, icon: Icon }) => (
          <button
            key={id}
            type="button"
            className={`nav-item ${page === id ? "active" : ""}`}
            onClick={() => onNavigate(id)}
          >
            <Icon size={18} strokeWidth={2} />
            <span>{label}</span>
            {id === "biblioteca" && instances.length > 0 && (
              <em className="nav-badge">{instances.length}</em>
            )}
            {id === "descargas" && installing > 0 && <em className="nav-badge accent">{installing}</em>}
          </button>
        ))}
      </nav>

      <div className="sidebar-footer">
        <button type="button" className="account-chip" onClick={() => onNavigate("perfil")}>
          <span className="account-avatar">
            {account ? <PlayerAvatar id={account.id} skinUrl={account.skinUrl} size={34} /> : <User size={17} />}
          </span>
          <span className="account-meta">
            <strong>{account?.name ?? "Sin cuenta"}</strong>
            <small>
              {activeView ? statusLabel(activeView.kind, activeView.status) : "Sin sesión"}
            </small>
          </span>
          {account ? <AccountBadge kind={account.kind} compact /> : <span className="kind-badge kind-offline compact">SIN SESIÓN</span>}
        </button>
        <div className="sidebar-tip">
          <Sparkles size={14} />
          <span>{catalogLabel}</span>
        </div>
      </div>
    </aside>
  );
}
