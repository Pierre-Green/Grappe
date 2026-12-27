/** Une ligne de menu contextuel. */
export interface MenuItem {
  label: string;
  run?: () => void;
  /** Ouvre un sous-menu ; sert aussi à confirmer une suppression. */
  children?: MenuItem[];
  /** Coche affichée ; `undefined` : pas de case. */
  checked?: boolean;
  danger?: boolean;
  disabled?: boolean;
  /** Raccourci clavier, rappelé à droite. */
  keys?: string;
  /** Trait au-dessus. */
  separated?: boolean;
}

/** Suppression définitive : un sous-menu tient lieu de confirmation. */
export const confirmDelete = (run: () => void, warning?: string | null): MenuItem => ({
  label: "Supprimer",
  danger: true,
  separated: true,
  children: [
    ...(warning ? [{ label: warning, disabled: true }] : []),
    { label: "Supprimer définitivement", danger: true, run },
  ],
});
