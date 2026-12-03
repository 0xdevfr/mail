import { describe, expect, it } from "vitest";
import { AnalyseurSse } from "./sse";

describe("AnalyseurSse", () => {
  it("assemble des événements coupés en morceaux", () => {
    const a = new AnalyseurSse();
    expect(a.pousser("event: mess")).toEqual([]);
    expect(a.pousser('age\nid: 1\ndata: {"a"')).toEqual([]);
    expect(a.pousser(":1}\n\n")).toEqual([{ type: "message", donnees: '{"a":1}', id: "1" }]);
  });

  it("ignore les commentaires de maintien et gère CRLF et données multiples", () => {
    const a = new AnalyseurSse();
    expect(a.pousser(":\n\n")).toEqual([]);
    expect(a.pousser("data: a\r\ndata: b\r\n\r\n")).toEqual([{ type: "message", donnees: "a\nb", id: undefined }]);
  });
});
