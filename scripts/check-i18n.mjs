#!/usr/bin/env node
/**
 * Validates ES / EN / FR translation parity across `gui/ui/locales/*.js`
 * and verifies all `data-i18n*` keys in `gui/ui/index.html` exist.
 */

import fs from "node:fs";
import path from "node:path";
import vm from "node:vm";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const localesDir = path.join(root, "gui", "ui", "locales");
const indexHtmlPath = path.join(root, "gui", "ui", "index.html");

const loaded = {};
const sandbox = {
  window: {
    DeduppI18n: {
      registerLocale(lang, dict) {
        loaded[lang] = dict;
      },
    },
  },
};

for (const lang of ["es", "en", "fr"]) {
  const filePath = path.join(localesDir, `${lang}.js`);
  const code = fs.readFileSync(filePath, "utf8");
  vm.runInNewContext(code, sandbox, { filename: filePath });
  if (!loaded[lang] || typeof loaded[lang] !== "object") {
    console.error(`❌ Locale '${lang}' did not register a dictionary.`);
    process.exit(1);
  }
}

const baseKeys = new Set(Object.keys(loaded.es));
let hasErrors = false;

for (const lang of ["en", "fr"]) {
  const keys = new Set(Object.keys(loaded[lang]));
  const missing = [...baseKeys].filter((k) => !keys.has(k));
  const extra = [...keys].filter((k) => !baseKeys.has(k));
  if (missing.length > 0) {
    console.error(`❌ Locale '${lang}' is missing ${missing.length} key(s): ${missing.join(", ")}`);
    hasErrors = true;
  }
  if (extra.length > 0) {
    console.error(`❌ Locale '${lang}' has ${extra.length} extra key(s): ${extra.join(", ")}`);
    hasErrors = true;
  }
}

const html = fs.readFileSync(indexHtmlPath, "utf8");
const attrRe = /\bdata-i18n(?:-(?:title|placeholder|aria))?="([^"]+)"/g;
const missingHtmlKeys = new Set();
for (const match of html.matchAll(attrRe)) {
  const key = match[1];
  if (!baseKeys.has(key)) {
    missingHtmlKeys.add(key);
  }
}

if (missingHtmlKeys.size > 0) {
  console.error(
    `❌ gui/ui/index.html references ${missingHtmlKeys.size} missing i18n key(s): ${[...missingHtmlKeys].join(", ")}`
  );
  hasErrors = true;
}

if (hasErrors) {
  process.exit(1);
}

console.log(
  `✅ i18n OK: ${baseKeys.size} keys matched across ES / EN / FR and all index.html references.`
);
