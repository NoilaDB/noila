// The changelog gate (MASTER.md §10.2, ADR-0013): a pull request passes if it changes the `[Unreleased]` section
// of CHANGELOG.md, if one of its commits has the trailer `Changelog: skip`, or if it has the label
// `skip-changelog`. Pure functions; scripts/check-changelog.mjs reads the inputs from git and the CI event.

export const SKIP_LABEL = "skip-changelog";

const SKIP_TRAILER = /^Changelog:[ \t]*skip[ \t]*$/im;

/**
 * The `[Unreleased]` section of a Keep a Changelog file: the lines after its `## [Unreleased]` heading, up to the
 * next `## ` heading or the first link reference definition (`[Unreleased]: https://…`).
 * @param {string} changelog
 * @returns {string | null} null when the file has no `## [Unreleased]` heading
 */
export function unreleasedSection(changelog) {
  return changelogSection(changelog, "Unreleased");
}

/**
 * A section of a Keep a Changelog file: the lines after its `## [<name>]` heading (optionally followed by
 * ` - <date>`), up to the next `## ` heading or the first link reference definition. The name is compared
 * without regard to case.
 * @param {string} changelog
 * @param {string} name for example `Unreleased` or `0.1.0`
 * @returns {string | null} null when the file has no such heading
 */
export function changelogSection(changelog, name) {
  const lines = changelog.replace(/\r\n/g, "\n").split("\n");
  const wanted = name.toLowerCase();
  const start = lines.findIndex((line) => {
    const heading = /^## \[([^\]]+)\](?:\s+-\s+\S.*)?\s*$/.exec(line);
    return heading !== null && heading[1].toLowerCase() === wanted;
  });
  if (start === -1) {
    return null;
  }
  const section = [];
  for (const line of lines.slice(start + 1)) {
    if (/^## /.test(line) || /^\[[^\]]+\]:\s/.test(line)) {
      break;
    }
    section.push(line);
  }
  return section.join("\n").trim();
}

/**
 * Whether any of the commit messages has the trailer `Changelog: skip` on a line of its own.
 * @param {readonly string[]} messages
 * @returns {boolean}
 */
export function hasSkipTrailer(messages) {
  return messages.some((message) => SKIP_TRAILER.test(message));
}

/**
 * @param {{
 *   baseChangelog: string | null,
 *   headChangelog: string | null,
 *   commitMessages: readonly string[],
 *   labels: readonly string[],
 * }} input `baseChangelog` is CHANGELOG.md where the pull request branched off (the merge base), `headChangelog`
 *   is it at the pull request's head; null where the file does not exist.
 * @returns {{ ok: boolean, reason: string }}
 */
export function evaluateChangelog({ baseChangelog, headChangelog, commitMessages, labels }) {
  if (labels.includes(SKIP_LABEL)) {
    return { ok: true, reason: `the pull request has the label "${SKIP_LABEL}"` };
  }
  if (hasSkipTrailer(commitMessages)) {
    return { ok: true, reason: 'a commit has the trailer "Changelog: skip"' };
  }
  const head = headChangelog === null ? null : unreleasedSection(headChangelog);
  if (head === null) {
    return {
      ok: false,
      reason: "CHANGELOG.md has no [Unreleased] section at the pull request's head",
    };
  }
  const base = baseChangelog === null ? null : unreleasedSection(baseChangelog);
  if (base !== head) {
    return { ok: true, reason: "the [Unreleased] section of CHANGELOG.md changed" };
  }
  return {
    ok: false,
    reason:
      "no entry under [Unreleased] in CHANGELOG.md. Add one for a user-visible change, or mark a change " +
      `without user-visible effect with the commit trailer "Changelog: skip" or the label "${SKIP_LABEL}"`,
  };
}
