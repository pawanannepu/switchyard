// Type guards for setting values, which arrive from the engine as `unknown`.

export type Guard<T> = (value: unknown) => value is T;

export const isBoolean: Guard<boolean> = (v) => typeof v === "boolean";
export const isNumber: Guard<number> = (v) => typeof v === "number";
export const isString: Guard<string> = (v) => typeof v === "string";
export const isStringList: Guard<string[]> = (v) => Array.isArray(v) && v.every(isString);

/**
 * Narrow a stored setting: `undefined` stays (not loaded yet), and an unset or
 * malformed value is `null`. Returns the same reference, so it is safe inside
 * a Zustand selector.
 */
export function narrowSetting<T>(value: unknown, is: Guard<T>): T | null | undefined {
  if (value === undefined) return undefined;
  return is(value) ? value : null;
}
