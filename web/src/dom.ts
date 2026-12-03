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

export function libelle(bouton: HTMLElement): HTMLElement {
  return (bouton.querySelector(".libelle") as HTMLElement | null) ?? bouton;
}

export async function copier(texte: string, bouton: HTMLButtonElement): Promise<void> {
  const cible = libelle(bouton);
  const avant = cible.textContent;
  try {
    await navigator.clipboard.writeText(texte);
    cible.textContent = "Copié";
    bouton.dataset.etat = "fait";
  } catch {
    cible.textContent = "Copie impossible";
  }
  setTimeout(() => {
    cible.textContent = avant;
    delete bouton.dataset.etat;
  }, 1600);
}

export function confirmerAuSecondClic(
  bouton: HTMLButtonElement,
  texteConfirmation: string,
  action: () => Promise<void>,
): void {
  const cible = libelle(bouton);
  const initial = cible.textContent ?? "";
  let minuterie: number | undefined;
  const reinitialiser = () => {
    delete bouton.dataset.confirmer;
    cible.textContent = initial;
  };
  bouton.addEventListener("click", async () => {
    if (bouton.dataset.confirmer !== "oui") {
      bouton.dataset.confirmer = "oui";
      cible.textContent = texteConfirmation;
      window.clearTimeout(minuterie);
      minuterie = window.setTimeout(reinitialiser, 4000);
      return;
    }
    window.clearTimeout(minuterie);
    bouton.disabled = true;
    try {
      await action();
    } finally {
      bouton.disabled = false;
      reinitialiser();
    }
  });
  bouton.addEventListener("blur", () => {
    window.clearTimeout(minuterie);
    reinitialiser();
  });
}
