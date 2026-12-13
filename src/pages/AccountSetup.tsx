import { BadgeCheck, Compass, Download, Gamepad2, ShieldCheck, UserRound } from "lucide-react";
import { useLauncher } from "../state/LauncherContext";
import { MicrosoftLogin } from "../components/MicrosoftLogin";
import { OfflineAccountForm } from "../components/OfflineAccountForm";
import logoUrl from "../../assets/icon.svg";

/** Primer inicio (o sin cuentas guardadas): elegir cómo jugar. */
export function AccountSetupPage() {
  const { skipAccountSetup } = useLauncher();

  return (
    <div className="setup-screen">
      <div className="setup-inner">
        <header className="setup-header">
          <img src={logoUrl} alt="" className="setup-logo" />
          <p className="eyebrow">Bienvenido a RustCraft</p>
          <h1>¿Cómo quieres jugar?</h1>
          <p className="page-subtitle">
            Puedes tener varias cuentas de ambos tipos y cambiar entre ellas cuando quieras.
            Tus perfiles, modpacks y mundos son los mismos con cualquier cuenta.
          </p>
        </header>

        <div className="setup-cards">
          <section className="setup-card setup-premium">
            <div className="setup-card-icon">
              <ShieldCheck size={26} />
            </div>
            <span className="kind-badge kind-premium">
              <BadgeCheck size={12} /> PREMIUM
            </span>
            <h2>Iniciar sesión con Microsoft</h2>
            <p className="muted">
              Para quien tiene <strong>Minecraft: Java Edition</strong>. Inicio de sesión oficial de Microsoft;
              RustCraft nunca ve tu contraseña.
            </p>
            <ul className="setup-list">
              <li>Verificamos tu licencia de Minecraft Java.</li>
              <li>Juegas con tu nombre, skin y UUID oficiales.</li>
              <li>Puedes usar servidores con autenticación oficial.</li>
            </ul>
            <MicrosoftLogin />
          </section>

          <section className="setup-card setup-offline">
            <div className="setup-card-icon">
              <UserRound size={26} />
            </div>
            <span className="kind-badge kind-offline">
              <UserRound size={12} /> NO PREMIUM
            </span>
            <h2>Crear cuenta No Premium</h2>
            <p className="muted">
              Cuenta local con solo un nombre de usuario. No es una licencia oficial de Minecraft ni se conecta a
              servicios de Microsoft.
            </p>
            <ul className="setup-list">
              <li>Juegas en un jugador y en servidores con <code>online-mode=false</code>.</li>
              <li>Instalas modpacks y loaders igual que con Premium.</li>
              <li>Sin skin oficial ni acceso a servidores con autenticación.</li>
            </ul>
            <OfflineAccountForm submitLabel="Crear cuenta y entrar" />
          </section>
        </div>

        <footer className="setup-footer">
          <span>
            <Compass size={14} /> <Download size={14} /> <Gamepad2 size={14} />
            Explorar, descargar, instalar y administrar funciona con cualquier cuenta.
          </span>
          <button type="button" className="link-button" onClick={skipAccountSetup}>
            Omitir por ahora (podrás explorar e instalar, pero no jugar)
          </button>
        </footer>
      </div>
    </div>
  );
}
