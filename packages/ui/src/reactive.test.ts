import { describe, expect, it, vi } from "vitest";
import { createSignal, derive, watch } from "./reactive";

describe("accesseurs", () => {
  it("ne notifient que les vrais changements", () => {
    const [value, setValue] = createSignal(1);
    const run = vi.fn();
    const stop = watch([value], run);
    setValue(1);
    expect(run).toHaveBeenCalledTimes(1);
    setValue((n) => n + 1);
    expect(run).toHaveBeenCalledTimes(2);
    stop();
    setValue(9);
    expect(run).toHaveBeenCalledTimes(2);
  });

  it("un dérivé garde sa référence jusqu'au changement d'une source", () => {
    const [value, setValue] = createSignal(1);
    const double = derive([value], () => ({ n: value() * 2 }));
    const first = double();
    expect(double()).toBe(first);
    setValue(4);
    expect(double()).toEqual({ n: 8 });
  });
});
