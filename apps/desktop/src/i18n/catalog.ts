// The string catalog type. A translation is a `Catalog`: the same keys and
// function signatures as English, with any text.

import { en } from "./en/index.ts";

type Widen<T> = T extends string
  ? string
  : T extends (...args: infer A) => infer R
    ? (...args: A) => Widen<R>
    : { readonly [K in keyof T]: Widen<T[K]> };

/** Every UI string, typed by shape rather than by English text. */
export type Catalog = Widen<typeof en>;

/** The active catalog. English only for now. */
export const strings: Catalog = en;
