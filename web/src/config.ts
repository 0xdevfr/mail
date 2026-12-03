export interface Config {
  api: string;
  keycloak: string;
  client: string;
  domaine: string;
}

declare global {
  interface Window {
    BUVARD?: Config;
  }
}

export const config: Config = window.BUVARD ?? {
  api: "http://localhost:8080",
  keycloak: "http://localhost:8180/realms/jetable",
  client: "buvard-web",
  domaine: "in.localhost",
};
