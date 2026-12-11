// Small React hooks shared across features.

import { useLayoutEffect, useRef, useState, type Dispatch, type RefObject, type SetStateAction } from "react";

/** A ref holding the last rendered value, for callbacks that outlive a render. */
export function useLatest<T>(value: T): RefObject<T> {
  const ref = useRef(value);
  // A layout effect, so it's current before any other effect or event reads it.
  useLayoutEffect(() => {
    ref.current = value;
  });
  return ref;
}

/** Editable state derived from `source`, reset whenever `source` changes. */
export function useDraft<S, D>(source: S, derive: (source: S) => D): [D, Dispatch<SetStateAction<D>>] {
  const [draft, setDraft] = useState(() => derive(source));
  const [synced, setSynced] = useState(() => source);
  if (!Object.is(synced, source)) {
    setSynced(() => source);
    setDraft(() => derive(source));
  }
  return [draft, setDraft];
}
