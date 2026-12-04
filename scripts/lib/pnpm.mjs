// How the scripts start pnpm. pnpm sets npm_execpath to its own entry point when it runs a script.
// Calling that entry point through Node avoids a shell, which Windows otherwise needs for pnpm's .cmd wrapper.

/**
 * @param {string[]} args
 * @returns {{ command: string, args: string[] } | null} null when the script was not started by pnpm
 */
export function pnpmCommand(args) {
  const execPath = process.env.npm_execpath;
  if (!execPath) {
    return null;
  }
  return /\.[cm]?js$/.test(execPath)
    ? { command: process.execPath, args: [execPath, ...args] }
    : { command: execPath, args };
}
