import { User, UserManager, WebStorageStateStore } from "oidc-client-ts";
import { config } from "./config";

const CHEMIN_RETOUR = "/connexion";

const gestionnaire = new UserManager({
  authority: config.keycloak,
  client_id: config.client,
  redirect_uri: `${window.location.origin}${CHEMIN_RETOUR}`,
  post_logout_redirect_uri: `${window.location.origin}/`,
  response_type: "code",
  scope: "openid email",
  automaticSilentRenew: true,
  userStore: new WebStorageStateStore({ store: window.sessionStorage }),
});

let utilisateur: User | null = null;

export async function initialiser(): Promise<void> {
  if (window.location.pathname === CHEMIN_RETOUR) {
    try {
      const connecte = await gestionnaire.signinRedirectCallback();
      utilisateur = connecte;
      const destination = typeof connecte.state === "string" ? connecte.state : "#/";
      window.history.replaceState(null, "", `/${destination}`);
    } catch {
      window.history.replaceState(null, "", "/#/");
    }
    return;
  }
  utilisateur = await gestionnaire.getUser();
  if (utilisateur?.expired) {
    try {
      utilisateur = await gestionnaire.signinSilent();
    } catch {
      utilisateur = null;
    }
  }
  gestionnaire.events.addUserLoaded((u) => {
    utilisateur = u;
  });
  gestionnaire.events.addUserUnloaded(() => {
    utilisateur = null;
  });
}

export function connecte(): boolean {
  return utilisateur !== null && !utilisateur.expired;
}

export function email(): string | undefined {
  return utilisateur?.profile.email;
}

export async function jeton(): Promise<string | null> {
  if (utilisateur && !utilisateur.expired) return utilisateur.access_token;
  try {
    utilisateur = await gestionnaire.signinSilent();
    return utilisateur?.access_token ?? null;
  } catch {
    return null;
  }
}

export function seConnecter(): Promise<void> {
  return gestionnaire.signinRedirect({ state: window.location.hash || "#/" });
}

export function creerCompte(): Promise<void> {
  return gestionnaire.signinRedirect({ state: window.location.hash || "#/", prompt: "create" });
}

export function seDeconnecter(): Promise<void> {
  return gestionnaire.signoutRedirect();
}
