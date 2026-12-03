import { describe, expect, it } from "vitest";
import { estLu, marquerLu } from "./lus";

describe("mails lus", () => {
  it("retient les mails lus en mémoire, sans rien écrire dans le navigateur", () => {
    expect(estLu("x")).toBe(false);
    marquerLu("x");
    expect(estLu("x")).toBe(true);
    expect(window.localStorage.length).toBe(0);
    expect(window.sessionStorage.length).toBe(0);
  });
});
