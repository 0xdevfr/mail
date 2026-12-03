import { describe, expect, it } from "vitest";
import { cadreMail, preparerHtml } from "./rendu";

describe("rendu des mails HTML", () => {
  it("retire les scripts et ajoute une CSP sans script", () => {
    const html = preparerHtml('<p onclick="x()">Bonjour</p><script>alert(1)</script><a href="https://exemple.fr">lien</a>');
    const doc = new DOMParser().parseFromString(html, "text/html");
    expect(doc.querySelector("script")).toBeNull();
    expect(doc.querySelector('meta[http-equiv="Content-Security-Policy"]')?.getAttribute("content")).toContain(
      "script-src 'none'",
    );
    const lien = doc.querySelector("a");
    expect(lien?.getAttribute("target")).toBe("_blank");
    expect(lien?.getAttribute("rel")).toBe("noopener noreferrer");
  });

  it("enlève les balises base et meta refresh du mail", () => {
    const html = preparerHtml('<head><base href="https://pirate.fr/"><meta http-equiv="refresh" content="0;url=https://pirate.fr"></head><p>x</p>');
    expect(html).not.toContain("pirate.fr");
  });

  it("isole le cadre sans scripts ni même origine", () => {
    const cadre = cadreMail("<p>x</p>");
    const sandbox = cadre.getAttribute("sandbox") ?? "";
    expect(sandbox).not.toContain("allow-scripts");
    expect(sandbox).not.toContain("allow-same-origin");
    expect(cadre.srcdoc).toContain("<p>x</p>");
  });
});
