// `pnpm perf`: measures the release build against the budgets of docs/MASTER.md section 11.5 (T3.7), on Windows.
// The numbers go into docs/perf.md by hand. Needs what `pnpm check:int` needs, and a computer that does nothing
// else meanwhile; the steps are in lib/perf.mjs.
import { perf } from "./lib/perf.mjs";
import { repoIo } from "./lib/repo-io.mjs";

process.exitCode = perf(repoIo) ? 0 : 1;
