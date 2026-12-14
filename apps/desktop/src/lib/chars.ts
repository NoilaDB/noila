// Lengths in Unicode code points, as Rust's `str::chars` counts them: the Rust side checks names in characters, and
// the UI must count the same way.

/** The number of code points in `text`. */
export function charCount(text: string): number {
  // A string iterates by code point; counting a surrogate pair once.
  return Array.from(text).length;
}

/** The first `count` code points of `text`. */
export function takeChars(text: string, count: number): string {
  let taken = "";
  let left = count;
  for (const codePoint of text) {
    if (left <= 0) {
      break;
    }
    taken += codePoint;
    left -= 1;
  }
  return taken;
}
