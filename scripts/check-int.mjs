// `pnpm check:int`: the integration tests against `noila-test` containers (docs/MASTER.md section 11.3), the
// operating system's credential store (ADR-0020) and the app's WebDriver smoke test (ADR-0025).
// Needs Docker with the Linux engine and the tools of `pnpm webdriver:setup`; the steps are in lib/check-int.mjs
// (ADR-0018).
import { checkInt } from "./lib/check-int.mjs";
import { repoIo } from "./lib/repo-io.mjs";

process.exitCode = checkInt(repoIo) ? 0 : 1;
