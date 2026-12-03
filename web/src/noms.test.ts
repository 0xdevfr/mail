import { describe, expect, it } from "vitest";
import { nomAleatoire, normaliserBoite } from "./noms";

describe("noms de boîte", () => {
  it("normalise comme le serveur", () => {
    expect(normaliserBoite(" Toto+abc@in.exemple.fr ")).toBe("toto");
    expect(normaliserBoite("a b")).toBeNull();
    expect(normaliserBoite("é")).toBeNull();
    expect(normaliserBoite("a".repeat(65))).toBeNull();
  });

  it("génère des noms valides", () => {
    for (let i = 0; i < 50; i++) expect(normaliserBoite(nomAleatoire())).not.toBeNull();
    expect(nomAleatoire(() => 0)).toBe("buvard-1000");
  });
});
