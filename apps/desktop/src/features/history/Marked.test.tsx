import { cleanup, render } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { Marked } from "./Marked.tsx";

function marks(text: string, query: string) {
  const { container } = render(<Marked text={text} query={query} />);
  expect(container.textContent).toBe(text);
  return [...container.querySelectorAll("mark")].map((m) => m.textContent);
}

describe("what was searched for", () => {
  afterEach(cleanup);

  it("should be marked where it begins a word, whatever its case", () => {
    expect(marks("Notes: store notes offline, not anecdotes", "not")).toEqual(["Not", "not", "not"]);
    expect(marks("Fix src/login.ts", "src/log fix")).toEqual(["Fix", "src/log"]);
  });

  it("should leave text alone when nothing was searched for", () => {
    expect(marks("Store notes", "  ")).toEqual([]);
    expect(marks("Store (notes)", "(*")).toEqual([]);
  });
});
