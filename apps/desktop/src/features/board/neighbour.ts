// Moving between cards with the arrow keys, by where they are on the screen,
// so it works in any layout.

export type Direction = "up" | "down" | "left" | "right";

export interface Place {
  left: number;
  top: number;
}

/** Cards this close (px) are in the same row or column. */
const SAME = 12;

/** The index of the card next to `from` that way, or `null` at the edge. */
export function neighbour(places: readonly Place[], from: number, way: Direction): number | null {
  const here = places[from];
  if (!here) return null;
  const across = way === "left" || way === "right";
  const sign = way === "right" || way === "down" ? 1 : -1;
  let best: number | null = null;
  let least = Infinity;
  places.forEach((place, i) => {
    const ahead = sign * (across ? place.left - here.left : place.top - here.top);
    const aside = Math.abs(across ? place.top - here.top : place.left - here.left);
    if (ahead <= SAME) return;
    // Sideways, the next column counts most, then the nearest card in it.
    // Up and down stay in the column while there is anything in it.
    const score = across ? ahead * 1000 + aside : aside * 1000 + ahead;
    if (score < least) {
      best = i;
      least = score;
    }
  });
  return best;
}
