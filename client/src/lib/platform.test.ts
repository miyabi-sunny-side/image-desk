import { describe, expect, it } from "vitest";

import { onMac } from "./platform";

describe("the system the page runs on", () => {
  it("tells macOS from what the browser says of it, newer or older", () => {
    expect(onMac({ userAgentData: { platform: "macOS" }, platform: "" })).toBe(
      true,
    );
    expect(onMac({ platform: "MacIntel" })).toBe(true);
    expect(
      onMac({ userAgentData: { platform: "Windows" }, platform: "Win32" }),
    ).toBe(false);
    expect(onMac({ platform: "Linux x86_64" })).toBe(false);
    expect(onMac({})).toBe(false);
  });
});
