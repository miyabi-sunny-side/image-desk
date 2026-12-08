import { cleanup, fireEvent, render, screen } from "@testing-library/svelte";
import { afterEach, describe, expect, it, vi } from "vitest";

import GuidedRange from "./GuidedRange.svelte";

const PRESETS = [
  { label: "微調整", value: 0.4 },
  { label: "差分", value: 0.6 },
  { label: "大幅変更", value: 0.75 },
];

describe("GuidedRange", () => {
  afterEach(() => {
    cleanup();
  });

  it("uses step 0.05, activates matching preset buttons, and highlights out-of-range values", async () => {
    const onchange = vi.fn();
    const { rerender, container } = render(GuidedRange, {
      id: "denoise",
      label: "変化の強さ (denoise)",
      value: 0.6,
      min: 0.05,
      max: 1.0,
      step: 0.05,
      recMin: 0.35,
      recMax: 0.75,
      presets: PRESETS,
      onchange,
    });

    const input = screen.getByLabelText(
      "変化の強さ (denoise)",
    ) as HTMLInputElement;
    expect(input.type).toBe("range");
    expect(input.step).toBe("0.05");
    expect(input.min).toBe("0.05");
    expect(input.max).toBe("1");
    expect(screen.getByText("0.60")).toBeTruthy();
    expect(screen.queryByText("推奨外")).toBeNull();
    expect(container.querySelector("[data-warn]")).toBeNull();

    const presetFine = screen.getByRole("button", { name: "微調整" });
    const presetDiff = screen.getByRole("button", { name: "差分" });
    const presetMajor = screen.getByRole("button", { name: "大幅変更" });
    expect(presetDiff.getAttribute("aria-pressed")).toBe("true");
    expect(presetFine.getAttribute("aria-pressed")).toBe("false");
    expect(presetMajor.getAttribute("aria-pressed")).toBe("false");

    await fireEvent.click(presetFine);
    expect(onchange).toHaveBeenCalledWith(0.4);
    await fireEvent.click(presetMajor);
    expect(onchange).toHaveBeenCalledWith(0.75);

    // Below recommended minimum (0.30 < 0.35) triggers warning highlight and text.
    await rerender({
      id: "denoise",
      label: "変化の強さ (denoise)",
      value: 0.3,
      min: 0.05,
      max: 1.0,
      step: 0.05,
      recMin: 0.35,
      recMax: 0.75,
      presets: PRESETS,
      onchange,
    });
    expect(screen.getByText("0.30")).toBeTruthy();
    expect(screen.getByText("推奨外")).toBeTruthy();
    expect(container.querySelector('[data-warn="true"]')).toBeTruthy();

    // Above recommended maximum (0.80 > 0.75) also triggers warning highlight and text.
    await rerender({
      id: "denoise",
      label: "変化の強さ (denoise)",
      value: 0.8,
      min: 0.05,
      max: 1.0,
      step: 0.05,
      recMin: 0.35,
      recMax: 0.75,
      presets: PRESETS,
      onchange,
    });
    expect(screen.getByText("0.80")).toBeTruthy();
    expect(screen.getByText("推奨外")).toBeTruthy();
    expect(input.classList.contains("warn")).toBe(true);
    expect(input.style.getPropertyValue("--track-bg")).toContain(
      "var(--c-warn)",
    );
  });

  it("formats integer-step ranges without decimal places", () => {
    render(GuidedRange, {
      id: "creativity",
      label: "描き込みの強さ",
      value: 4,
      min: 0,
      max: 8,
      step: 1,
      recMin: 2,
      recMax: 6,
      onchange: vi.fn(),
    });
    expect(screen.getByText("4")).toBeTruthy();
    expect(screen.getByText("推奨: 2〜6")).toBeTruthy();
  });
});
