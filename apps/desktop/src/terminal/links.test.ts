// Web addresses in a terminal (spec 0032, AC-11).

import { describe, expect, it } from "vitest";
import { linksOn, namesAnotherSite, shownIn, trimAddress, webAddress } from "./links.ts";
import { terminalWith } from "./testTerminal.ts";

const found = async (text: string, row: number, cols?: number) =>
  linksOn(await terminalWith(text, cols), row).map((l) => l.text);

describe("addresses in a terminal", () => {
  it("should end where the sentence goes on", () => {
    expect(trimAddress("https://a.dev/x.")).toBe("https://a.dev/x");
    expect(trimAddress("https://a.dev/x),")).toBe("https://a.dev/x");
    expect(trimAddress("https://a.dev/wiki/Rust_(language)")).toBe("https://a.dev/wiki/Rust_(language)");
    expect(trimAddress("https://a.dev/?q=[1]")).toBe("https://a.dev/?q=[1]");
  });

  it("should be found with their place, and without what surrounds them", async () => {
    const term = await terminalWith("See https://a.dev/docs, or (http://b.dev).\nno link here");
    const links = linksOn(term, 0);
    expect(links.map((l) => l.text)).toEqual(["https://a.dev/docs", "http://b.dev"]);
    expect(links[0]?.range).toEqual({ start: { x: 5, y: 1 }, end: { x: 22, y: 1 } });
    expect(linksOn(term, 1)).toEqual([]);
  });

  it("should be whole when they run over several rows, whichever row you point at", async () => {
    const address = "https://a.dev/a/very/long/path/that/needs/three/rows/to/show";
    for (const row of [0, 1, 2]) expect(await found(`Go to ${address} now`, row, 26)).toEqual([address]);
  });

  it("should not be joined with the text of the next line", async () => {
    expect(await found("https://a.dev/one\nhttps://a.dev/two", 0)).toEqual(["https://a.dev/one"]);
  });

  it("should open only what a browser shows", () => {
    expect(webAddress("https://a.dev")?.host).toBe("a.dev");
    for (const bad of ["file:///etc/passwd", "javascript:alert(1)", "not an address"])
      expect(webAddress(bad)).toBeNull();
  });

  it("should warn only when the text names a site that isn't the one it opens", () => {
    expect(namesAnotherSite("github.com/login", "https://evil.example/login")).toBe(true);
    expect(namesAnotherSite("https://github.com.evil.example", "https://evil.example")).toBe(true);
    expect(namesAnotherSite("www.github.com", "https://github.com/a")).toBe(false);
    expect(namesAnotherSite("the docs", "https://evil.example")).toBe(false);
  });

  it("should tell what a range of the screen shows", async () => {
    const term = await terminalWith("open the docs today");
    expect(shownIn(term, { start: { x: 6, y: 1 }, end: { x: 13, y: 1 } })).toBe("the docs");
  });
});
