import { clampPercent } from "../lib/format";

interface ProgressBarProps {
  percent: number;
  tone?: "accent" | "cool" | "danger";
  indeterminate?: boolean;
}

export function ProgressBar({ percent, tone = "accent", indeterminate }: ProgressBarProps) {
  const value = clampPercent(percent);
  return (
    <div className={`progress ${indeterminate ? "indeterminate" : ""}`} role="progressbar" aria-valuenow={value}>
      <div className={`progress-fill tone-${tone}`} style={{ width: `${indeterminate ? 40 : value}%` }} />
    </div>
  );
}
