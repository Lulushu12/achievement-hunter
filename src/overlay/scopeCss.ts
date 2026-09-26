// Scopes user-supplied CSS (theme.customCss) to a single toast host so it behaves identically
// in the overlay window and in the settings preview, and can never restyle the main UI.
// Parsing goes through the browser's own CSS parser (constructable stylesheet), so the output
// is re-serialized CSSOM — no raw user text reaches the document.

function splitSelectors(sel: string): string[] {
  const out: string[] = [];
  let depth = 0;
  let quote = "";
  let cur = "";
  for (const ch of sel) {
    if (quote) {
      if (ch === quote) quote = "";
    } else if (ch === '"' || ch === "'") {
      quote = ch;
    } else if (ch === "(" || ch === "[") {
      depth++;
    } else if (ch === ")" || ch === "]") {
      depth--;
    } else if (ch === "," && depth === 0) {
      out.push(cur.trim());
      cur = "";
      continue;
    }
    cur += ch;
  }
  if (cur.trim()) out.push(cur.trim());
  return out;
}

function scopeSelector(sel: string, scope: string): string {
  return splitSelectors(sel)
    .map((s) => {
      // `html`, `body`, `:root` and `*` at the start map onto the toast host itself.
      const root = s.match(/^(:root|html|body)(?=$|[\s>+~.:#[])/);
      if (root) {
        const rest = s.slice(root[0].length);
        return rest.trim() ? `${scope}${/^[\s>+~]/.test(rest) ? rest : " " + rest}` : scope;
      }
      return `${scope} ${s}`;
    })
    .join(", ");
}

function scopeRules(rules: CSSRuleList, scope: string): void {
  for (const rule of Array.from(rules)) {
    if (rule instanceof CSSStyleRule) {
      rule.selectorText = scopeSelector(rule.selectorText, scope);
    } else if (rule instanceof CSSGroupingRule) {
      scopeRules(rule.cssRules, scope);
    }
  }
}

const cache = new Map<string, string>();

export function scopeCss(css: string, scope: string): string {
  if (!css.trim()) return "";
  const key = scope + "\u0000" + css;
  const hit = cache.get(key);
  if (hit !== undefined) return hit;
  let out = "";
  try {
    const sheet = new CSSStyleSheet();
    sheet.replaceSync(css);
    scopeRules(sheet.cssRules, scope);
    out = Array.from(sheet.cssRules)
      .filter((r) => !(r instanceof CSSImportRule))
      .map((r) => r.cssText)
      .join("\n");
  } catch {
    out = "";
  }
  if (cache.size > 64) cache.clear();
  cache.set(key, out);
  return out;
}
