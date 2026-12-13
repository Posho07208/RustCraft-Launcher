import { BadgeCheck, UserRound } from "lucide-react";
import type { AccountKind } from "../lib/types";
import { kindLabel } from "../lib/accounts";

/** Distintivo discreto del tipo de cuenta: PREMIUM (naranja sutil) o NO PREMIUM (neutro). */
export function AccountBadge({ kind, compact }: { kind: AccountKind; compact?: boolean }) {
  const premium = kind === "microsoft";
  return (
    <span className={`kind-badge ${premium ? "kind-premium" : "kind-offline"} ${compact ? "compact" : ""}`}>
      {premium ? <BadgeCheck size={compact ? 10 : 12} /> : <UserRound size={compact ? 10 : 12} />}
      {kindLabel(kind)}
    </span>
  );
}
