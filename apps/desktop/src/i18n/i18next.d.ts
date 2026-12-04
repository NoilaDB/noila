// Typed translation keys: `t("sidebar.title")` is checked against the English resource at compile time.

import "i18next";
import type { Resources } from "./en";

declare module "i18next" {
  interface CustomTypeOptions {
    defaultNS: "translation";
    resources: { translation: Resources };
    returnNull: false;
  }
}
