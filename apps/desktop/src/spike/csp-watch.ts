// Spike T1.6b: records Content-Security-Policy violations from page load on. Throwaway code on the spike branch.
const violations: string[] = [];

document.addEventListener("securitypolicyviolation", (event) => {
  violations.push(
    `${event.effectiveDirective} ${event.blockedURI} ${event.sourceFile}:${String(event.lineNumber)}`,
  );
});

export function cspViolations(): readonly string[] {
  return [...violations];
}
