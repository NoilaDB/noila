// i18n scaffold (MASTER.md §5: i18next). English only until T10.3 adds Uzbek (Latin) and Russian.
// The resources are bundled, so initialization is synchronous and the first render already has its strings.

import i18n from "i18next";
import { initReactI18next } from "react-i18next";
import { en } from "./en";

export const defaultNamespace = "translation";

export const resources = {
  en: { [defaultNamespace]: en },
} as const;

// `init` with bundled resources and `initAsync: false` finishes before it returns.
void i18n.use(initReactI18next).init({
  resources,
  lng: "en",
  fallbackLng: "en",
  defaultNS: defaultNamespace,
  initAsync: false,
  // React escapes rendered strings itself.
  interpolation: { escapeValue: false },
  returnNull: false,
});

export { i18n };
