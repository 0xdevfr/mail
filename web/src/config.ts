export interface Config {
  api: string;
  keycloak: string;
  client: string;
  domaine: string;
}

declare global {
  interface Window {
    OXLAB?: Config;
  }
}

export const config: Config = window.OXLAB ?? {
  api: "http://localhost:8080",
  keycloak: "http://localhost:8180/realms/jetable",
  client: "oxlab-web",
  domaine: "in.localhost",
};
