/**
 * Images d'ambiance du site, dessinées ici. Leur motif est l'aller-retour du logo : une
 * requête part, tourne, et revient. Couleurs du thème, donc claires et sombres.
 */

/** Bord haut ou bas de la première vue : une requête part et revient, loin du texte. */
export function RoundTrips({
  side,
  className = "",
}: {
  side: "top" | "bottom";
  className?: string;
}) {
  const trips =
    side === "top"
      ? [
          { from: -20, turn: 560, to: 380, color: "accent", at: 300 },
          { from: 1460, turn: 980, to: 1120, color: "method-get", at: 1240 },
        ]
      : [
          { from: -20, turn: 300, to: 160, color: "method-patch", at: 120 },
          { from: 1460, turn: 720, to: 860, color: "method-post", at: 1050 },
        ];
  return (
    <svg
      viewBox="0 0 1440 64"
      fill="none"
      strokeWidth="2"
      strokeLinecap="round"
      strokeLinejoin="round"
      preserveAspectRatio="xMidYMid slice"
      aria-hidden="true"
      className={className}
    >
      {trips.map(({ from, turn, to, color, at }) => {
        // Sens du départ : 1 vers la droite, -1 vers la gauche.
        const way = turn > from ? 1 : -1;
        return (
          <g key={color} stroke={`var(--uf-color-${color})`}>
            <path d={`M${from} 12H${turn}a20 20 0 0 ${way > 0 ? 1 : 0} 0 40H${to}`} opacity="0.4" />
            <path d={`M${to + way * 10} 42l${-way * 10} 10 ${way * 10} 10`} opacity="0.8" />
            <circle
              cx={at}
              cy="12"
              r="5"
              fill={`var(--uf-color-${color})`}
              className="trip"
              stroke="none"
            />
          </g>
        );
      })}
    </svg>
  );
}

/** Données : l'ordinateur garde fichiers et secrets, seule la requête sort. */
export function LocalData({ className = "" }: { className?: string }) {
  return (
    <svg
      viewBox="0 0 480 320"
      fill="none"
      stroke="var(--uf-color-fg-muted)"
      strokeWidth="2"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
      className={className}
    >
      <rect x="24" y="40" width="288" height="196" rx="14" fill="var(--uf-color-bg)" />
      <path d="M8 268h320M128 236l-8 32M208 236l8 32" />
      {[0, 1, 2].map((i) => (
        <g key={i} transform={`translate(${48 + i * 58} ${72 + i * 16})`}>
          <path
            d="M0 6a6 6 0 0 1 6-6h28l14 14v46a6 6 0 0 1-6 6H6a6 6 0 0 1-6-6z"
            fill="var(--uf-color-bg-raised)"
          />
          <path d="M34 0v14h14" />
          <path d="M10 28h22M10 40h28M10 52h16" stroke="var(--uf-color-accent)" />
        </g>
      ))}
      <g transform="translate(238 160)" stroke="var(--uf-color-warning)">
        <rect width="50" height="42" rx="7" fill="var(--uf-color-bg-raised)" />
        <path d="M12 0v-12a13 13 0 0 1 26 0V0M25 17v9" />
      </g>
      <g stroke="var(--uf-color-accent)">
        <path d="M312 104h92a34 34 0 0 1 0 68h-80" />
        <path d="M336 160l-12 12 12 12" />
      </g>
      <circle cx="372" cy="104" r="5" fill="var(--uf-color-accent)" stroke="none" />
    </svg>
  );
}

/** CORS : la page web s'arrête à la porte que le serveur n'a pas ouverte. */
export function BrowserLimit({ className = "" }: { className?: string }) {
  return (
    <svg
      viewBox="0 0 480 220"
      fill="none"
      stroke="var(--uf-color-fg-muted)"
      strokeWidth="2"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
      className={className}
    >
      <rect x="16" y="24" width="132" height="76" rx="9" fill="var(--uf-color-bg)" />
      <path d="M16 46h132M30 35h.01M42 35h.01M54 35h.01" />
      <rect x="16" y="132" width="132" height="68" rx="9" fill="var(--uf-color-bg)" />
      <path d="M60 212h44" />
      <g fill="var(--uf-color-bg-raised)">
        <rect x="372" y="56" width="92" height="46" rx="7" />
        <rect x="372" y="118" width="92" height="46" rx="7" />
      </g>
      <path d="M388 79h.01M388 141h.01M404 79h40M404 141h40" />
      <path d="M262 20v84" strokeDasharray="5 8" />
      <g stroke="var(--uf-color-danger)">
        <path d="M148 62h84" />
        <path d="M252 52l20 20M272 52l-20 20" />
      </g>
      <g stroke="var(--uf-color-success)">
        <path d="M148 166h188a22 22 0 0 0 22-22v0" />
        <path d="M350 154l8-10 8 10" />
      </g>
    </svg>
  );
}
