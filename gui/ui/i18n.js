// Dedupp Unified Internationalization (i18n) Registry & Runtime
// Adding a new language only requires creating `locales/<lang>.js` calling
// `window.DeduppI18n.registerLocale('<lang>', { ... })` and adding its <option>.
(function () {
  const locales = (window.DeduppLocales = window.DeduppLocales || {});
  let preferredLang = 'auto';
  let resolvedLang = 'es';

  function getSupportedLanguages() {
    return Object.keys(locales);
  }

  function detectSystemLanguage() {
    const supported = getSupportedLanguages();
    const candidates =
      Array.isArray(navigator.languages) && navigator.languages.length > 0
        ? navigator.languages
        : [navigator.language || 'en'];
    for (const raw of candidates) {
      const base = String(raw || '')
        .trim()
        .toLowerCase()
        .split(/[-_]/)[0];
      if (base && (locales[base] || supported.includes(base))) {
        return base;
      }
    }
    return locales.en ? 'en' : supported[0] || 'es';
  }

  function resolveLanguage(pref) {
    const raw = String(pref || 'auto')
      .trim()
      .toLowerCase();
    if (!raw || raw === 'auto') {
      return detectSystemLanguage();
    }
    const base = raw.split(/[-_]/)[0];
    if (locales[base]) return base;
    return locales.en ? 'en' : locales.es ? 'es' : getSupportedLanguages()[0] || 'es';
  }

  function t(key, vars) {
    const dict = locales[resolvedLang] || locales.en || locales.es || {};
    let str = dict[key];
    if (str === undefined && locales.en) str = locales.en[key];
    if (str === undefined && locales.es) str = locales.es[key];
    if (str === undefined) str = String(key);
    if (vars && typeof vars === 'object') {
      for (const [k, v] of Object.entries(vars)) {
        str = str.replaceAll(`{${k}}`, String(v ?? ''));
      }
    }
    return str;
  }

  function applyTranslations(root = document) {
    if (!root || typeof root.querySelectorAll !== 'function') return;
    root.querySelectorAll('[data-i18n]').forEach((el) => {
      const k = el.getAttribute('data-i18n');
      if (k) el.textContent = t(k);
    });
    root.querySelectorAll('[data-i18n-html]').forEach((el) => {
      const k = el.getAttribute('data-i18n-html');
      if (k) el.innerHTML = t(k);
    });
    root.querySelectorAll('[data-i18n-placeholder]').forEach((el) => {
      const k = el.getAttribute('data-i18n-placeholder');
      if (k) el.placeholder = t(k);
    });
    root.querySelectorAll('[data-i18n-title]').forEach((el) => {
      const k = el.getAttribute('data-i18n-title');
      if (k) el.title = t(k);
    });
    root.querySelectorAll('[data-i18n-aria]').forEach((el) => {
      const k = el.getAttribute('data-i18n-aria');
      if (k) el.setAttribute('aria-label', t(k));
    });
  }

  function setPreference(pref, { emit = true } = {}) {
    preferredLang = pref || 'auto';
    resolvedLang = resolveLanguage(preferredLang);
    if (document.documentElement) {
      document.documentElement.lang = resolvedLang;
    }
    applyTranslations(document);
    if (emit) {
      window.dispatchEvent(
        new CustomEvent('dedupp-lang-changed', {
          detail: { lang: resolvedLang, preference: preferredLang },
        }),
      );
    }
    return resolvedLang;
  }

  function registerLocale(code, dict) {
    const norm = String(code || '').trim().toLowerCase();
    if (!norm || !dict || typeof dict !== 'object') return;
    locales[norm] = { ...(locales[norm] || {}), ...dict };
  }

  function getIntlLocale() {
    if (resolvedLang === 'es') return 'es-ES';
    if (resolvedLang === 'fr') return 'fr-FR';
    if (resolvedLang === 'en') return 'en-US';
    return resolvedLang || 'en-US';
  }

  function formatNumber(n, opts) {
    const num = Number(n);
    if (!Number.isFinite(num)) return String(n ?? '');
    try {
      return new Intl.NumberFormat(getIntlLocale(), opts).format(num);
    } catch {
      return num.toLocaleString();
    }
  }

  function formatDate(isoStr) {
    if (!isoStr) return '';
    try {
      const d = new Date(isoStr);
      if (Number.isNaN(d.getTime())) return String(isoStr);
      return d.toISOString().split('T')[0];
    } catch {
      return String(isoStr);
    }
  }

  window.DeduppI18n = {
    registerLocale,
    getSupportedLanguages,
    detectSystemLanguage,
    resolveLanguage,
    setPreference,
    applyTranslations,
    t,
    formatNumber,
    formatDate,
    getLang: () => resolvedLang,
    getPreference: () => preferredLang,
    locales,
  };
})();
