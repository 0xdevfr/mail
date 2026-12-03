const CSP_MAIL = "script-src 'none'; object-src 'none'; base-uri 'none'; form-action 'none'";

export function preparerHtml(html: string): string {
  const document = new DOMParser().parseFromString(html, "text/html");
  for (const element of document.querySelectorAll("script, noscript, object, embed, applet, base, meta[http-equiv]")) {
    element.remove();
  }
  for (const lien of document.querySelectorAll("a[href], area[href]")) {
    lien.setAttribute("target", "_blank");
    lien.setAttribute("rel", "noopener noreferrer");
  }
  for (const formulaire of document.querySelectorAll("form")) {
    formulaire.removeAttribute("action");
  }
  const tete = document.head;
  const csp = document.createElement("meta");
  csp.setAttribute("http-equiv", "Content-Security-Policy");
  csp.setAttribute("content", CSP_MAIL);
  const referent = document.createElement("meta");
  referent.setAttribute("name", "referrer");
  referent.setAttribute("content", "no-referrer");
  const base = document.createElement("base");
  base.setAttribute("target", "_blank");
  tete.prepend(csp, referent, base);
  return `<!doctype html>${document.documentElement.outerHTML}`;
}

export function cadreMail(html: string): HTMLIFrameElement {
  const cadre = document.createElement("iframe");
  cadre.setAttribute("sandbox", "allow-popups allow-popups-to-escape-sandbox");
  cadre.setAttribute("referrerpolicy", "no-referrer");
  cadre.setAttribute("title", "Contenu HTML du mail");
  cadre.className = "cadre-mail";
  cadre.srcdoc = preparerHtml(html);
  return cadre;
}
