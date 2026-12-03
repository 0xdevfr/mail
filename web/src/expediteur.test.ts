import { describe, expect, it } from "vitest";
import { nomAffiche } from "./expediteur";

describe("nomAffiche", () => {
  it("garde le nom quand il existe", () => {
    expect(nomAffiche("Staging Acme <no-reply@acme.dev>")).toBe("Staging Acme");
    expect(nomAffiche('"Dupont, Jean" <jean@exemple.fr>')).toBe("Dupont, Jean");
  });

  it("retombe sur l'adresse", () => {
    expect(nomAffiche("<ci@github.test>")).toBe("ci@github.test");
    expect(nomAffiche("ci@github.test")).toBe("ci@github.test");
  });
});
