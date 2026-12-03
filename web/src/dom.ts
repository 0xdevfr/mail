type Enfant = Node | string | null | undefined | false;
type Attributs = Record<string, string | boolean | ((e: Event) => void) | undefined>;

export function el<K extends keyof HTMLElementTagNameMap>(
  balise: K,
  attributs: Attributs = {},
  ...enfants: Enfant[]
): HTMLElementTagNameMap[K] {
  const element = document.createElement(balise);
  for (const [nom, valeur] of Object.entries(attributs)) {
    if (valeur === undefined || valeur === false) continue;
    if (typeof valeur === "function") {
      element.addEventListener(nom.replace(/^on/, ""), valeur);
    } else if (valeur === true) {
      element.setAttribute(nom, "");
    } else {
      element.setAttribute(nom, valeur);
    }
  }
  for (const enfant of enfants) {
    if (enfant === null || enfant === undefined || enfant === false) continue;
    element.append(enfant);
  }
  return element;
}

export function vider(element: Element, ...enfants: Enfant[]): void {
  element.replaceChildren();
  for (const enfant of enfants) {
    if (enfant === null || enfant === undefined || enfant === false) continue;
    element.append(enfant);
  }
}

export async function copier(texte: string, bouton: HTMLButtonElement): Promise<void> {
  const libelle = bouton.textContent;
  try {
    await navigator.clipboard.writeText(texte);
    bouton.textContent = "Copié";
  } catch {
    bouton.textContent = "Copie impossible";
  }
  setTimeout(() => {
    bouton.textContent = libelle;
  }, 1500);
}
