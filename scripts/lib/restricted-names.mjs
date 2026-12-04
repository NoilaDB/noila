// Finds the two names that MASTER.md R1 restricts to the trademark notice in README.md.
// The names are not written here: each one is stored as its length, an FNV-1a hash (a fast pre-filter)
// and a SHA-256 digest of its lowercase spelling. Matching is case-insensitive and finds substrings,
// like a case-insensitive grep.

import { createHash } from "node:crypto";

/** @typedef {{ length: number, fnv1a32: number, sha256: string }} NameDigest */

/** @type {readonly NameDigest[]} */
export const RESTRICTED_NAME_DIGESTS = Object.freeze([
  {
    length: 7,
    fnv1a32: 0xeab784c3,
    sha256: "a5beb8ea229e839e790ca4a5aa6fdf7293a599f523ad6060c0da229c3e10077f",
  },
  {
    length: 11,
    fnv1a32: 0xcc9c547a,
    sha256: "4f9c68dbfc143a4516f3403bae9e9ba0b13fc374a07adb3132b02011362e7319",
  },
]);

/**
 * 32-bit FNV-1a over UTF-16 code units of `text` from `start` to `end`.
 * @param {string} text
 * @param {number} start
 * @param {number} end
 * @returns {number}
 */
export function fnv1a32(text, start = 0, end = text.length) {
  let hash = 0x811c9dc5;
  for (let index = start; index < end; index++) {
    hash ^= text.charCodeAt(index);
    hash = Math.imul(hash, 0x01000193) >>> 0;
  }
  return hash >>> 0;
}

/**
 * The digest of a name, in the form RESTRICTED_NAME_DIGESTS uses.
 * @param {string} name
 * @returns {NameDigest}
 */
export function digestOf(name) {
  const lower = name.toLowerCase();
  return {
    length: lower.length,
    fnv1a32: fnv1a32(lower),
    sha256: createHash("sha256").update(lower).digest("hex"),
  };
}

/**
 * Returns the 1-based line numbers of `text` that contain one of the names, in ascending order.
 * @param {string} text
 * @param {readonly NameDigest[]} digests
 * @returns {number[]}
 */
export function findRestrictedNames(text, digests = RESTRICTED_NAME_DIGESTS) {
  const lower = text.toLowerCase();
  const lines = new Set();
  for (const digest of digests) {
    for (let start = 0; start + digest.length <= lower.length; start++) {
      if (fnv1a32(lower, start, start + digest.length) !== digest.fnv1a32) {
        continue;
      }
      const candidate = lower.slice(start, start + digest.length);
      if (createHash("sha256").update(candidate).digest("hex") === digest.sha256) {
        lines.add(lower.slice(0, start).split("\n").length);
      }
    }
  }
  return [...lines].sort((a, b) => a - b);
}
