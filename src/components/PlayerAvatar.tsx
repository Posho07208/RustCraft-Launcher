import type { CSSProperties } from "react";

interface PlayerAvatarProps {
  id: string;
  skinUrl?: string | null;
  size?: number;
  className?: string;
}

/** Cabeza de 8×8 del personaje por defecto. H = pelo, S = piel, E = ojo, P = pupila, N = nariz, M = boca. */
const FACE = [
  "HHHHHHHH",
  "HHHHHHHH",
  "HSSSSSSH",
  "SEPSSPES",
  "SSSSSSSS",
  "SSSNNSSS",
  "SSMMMMSS",
  "SSSSSSSS",
];

const PALETTES = {
  steve: { H: "#4b3322", S: "#c4906c", E: "#ffffff", P: "#3d3a9a", N: "#a8704f", M: "#7a4a37" },
  alex: { H: "#c26a25", S: "#e3b48f", E: "#ffffff", P: "#2f7a43", N: "#c8946f", M: "#9a5d49" },
} as const;

/** Igual que Minecraft: el personaje por defecto (Steve/Alex) depende de la paridad del UUID. */
function defaultSkin(id: string): keyof typeof PALETTES {
  const last = id.replace(/-/g, "").slice(-1);
  const value = parseInt(last, 16);
  return Number.isNaN(value) || value % 2 === 0 ? "steve" : "alex";
}

/**
 * Avatar del jugador. Con skin oficial recorta la cara (y la capa de sombrero) de la
 * textura; sin skin dibuja localmente un Steve/Alex, sin descargar nada.
 */
export function PlayerAvatar({ id, skinUrl, size = 34, className }: PlayerAvatarProps) {
  if (skinUrl) {
    const base: CSSProperties = {
      position: "absolute",
      inset: 0,
      backgroundImage: `url(${skinUrl})`,
      backgroundSize: `${size * 8}px ${size * 8}px`,
      backgroundRepeat: "no-repeat",
      imageRendering: "pixelated",
    };
    return (
      <span
        className={`player-avatar ${className ?? ""}`}
        style={{ width: size, height: size }}
        aria-hidden
      >
        <span style={{ ...base, backgroundPosition: `-${size}px -${size}px` }} />
        <span style={{ ...base, backgroundPosition: `-${size * 5}px -${size}px` }} />
      </span>
    );
  }
  const palette = PALETTES[defaultSkin(id)];
  return (
    <svg
      className={`player-avatar ${className ?? ""}`}
      width={size}
      height={size}
      viewBox="0 0 8 8"
      shapeRendering="crispEdges"
      aria-hidden
    >
      {FACE.flatMap((row, y) =>
        row.split("").map((cell, x) => (
          <rect
            key={`${x}-${y}`}
            x={x}
            y={y}
            width={1}
            height={1}
            fill={palette[cell as keyof typeof palette]}
          />
        )),
      )}
    </svg>
  );
}
