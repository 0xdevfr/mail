import { describe, expect, it } from "vitest";
import { bientotExpire, depuis, heure, restant, taille } from "./temps";

const t0 = new Date("2026-12-03T12:00:00");
const plus = (s: number) => new Date(t0.getTime() + s * 1000);

describe("temps", () => {
  it("dit depuis quand", () => {
    expect(depuis(t0, plus(10))).toBe("à l'instant");
    expect(depuis(t0, plus(180))).toBe("il y a 3 min");
    expect(depuis(t0, plus(3700))).toBe("il y a 1 h");
  });

  it("dit le temps restant et repère l'expiration proche", () => {
    expect(restant(plus(3600), t0)).toBe("60 min");
    expect(restant(plus(61), t0)).toBe("2 min");
    expect(restant(plus(30), t0)).toBe("moins d'1 min");
    expect(restant(plus(-1), t0)).toBe("expiré");
    expect(bientotExpire(plus(240), t0)).toBe(true);
    expect(bientotExpire(plus(600), t0)).toBe(false);
  });

  it("donne l'heure, avec le jour quand ce n'est pas aujourd'hui", () => {
    expect(heure(plus(3600), t0)).toBe("13:00");
    expect(heure(plus(-86400), t0)).toMatch(/^2 déc\.? 12:00$/);
  });

  it("formate les tailles", () => {
    expect(taille(512)).toBe("512 o");
    expect(taille(2048)).toBe("2,0 Ko");
    expect(taille(1048576)).toBe("1,0 Mo");
  });
});
