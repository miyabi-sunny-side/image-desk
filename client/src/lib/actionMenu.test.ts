import { describe, expect, it } from "vitest";

import { stepped } from "./actionMenu";

describe("stepped", () => {
  it("goes on and back by the arrows and by j and k, stopping at the ends", () => {
    expect(stepped("ArrowDown", 0, 3)).toBe(1);
    expect(stepped("j", 1, 3)).toBe(2);
    expect(stepped("ArrowDown", 2, 3), "no going round").toBe(2);
    expect(stepped("ArrowUp", 2, 3)).toBe(1);
    expect(stepped("k", 1, 3)).toBe(0);
    expect(stepped("ArrowUp", 0, 3), "no going round").toBe(0);
  });

  it("goes to the first and the last by Home and End", () => {
    expect(stepped("Home", 2, 3)).toBe(0);
    expect(stepped("End", 0, 3)).toBe(2);
  });

  it("begins at an end from outside the choices", () => {
    expect(stepped("ArrowDown", -1, 3)).toBe(0);
    expect(stepped("ArrowUp", -1, 3)).toBe(0);
  });

  it("moves nothing for another key", () => {
    expect(stepped("Enter", 1, 3)).toBeNull();
    expect(stepped("ArrowLeft", 1, 3)).toBeNull();
  });
});
