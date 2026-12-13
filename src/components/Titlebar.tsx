import { getCurrentWindow } from "@tauri-apps/api/window";
import { Minus, Square, X } from "lucide-react";
import logoUrl from "../../assets/icon.svg";

const win = getCurrentWindow();

export function Titlebar() {
  return (
    <header className="titlebar" data-tauri-drag-region>
      <div className="titlebar-brand" data-tauri-drag-region>
        <img src={logoUrl} alt="" className="titlebar-logo" draggable={false} />
        <span data-tauri-drag-region>RustCraft Launcher</span>
      </div>
      <div className="titlebar-controls">
        <button
          type="button"
          className="window-button"
          aria-label="Minimizar"
          onClick={() => void win.minimize()}
        >
          <Minus size={15} strokeWidth={2.2} />
        </button>
        <button
          type="button"
          className="window-button"
          aria-label="Maximizar"
          onClick={() => void win.toggleMaximize()}
        >
          <Square size={12} strokeWidth={2.2} />
        </button>
        <button
          type="button"
          className="window-button window-button-danger"
          aria-label="Cerrar"
          onClick={() => void win.close()}
        >
          <X size={16} strokeWidth={2.2} />
        </button>
      </div>
    </header>
  );
}
