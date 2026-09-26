export interface Route {
  path: string;
  parts: string[];
  query: URLSearchParams;
}

function parse(): Route {
  const raw = decodeURI(location.hash.replace(/^#/, "")) || "/library";
  const [path, qs = ""] = raw.split("?");
  return { path, parts: path.split("/").filter(Boolean), query: new URLSearchParams(qs) };
}

export const route = $state<Route>(parse());

window.addEventListener("hashchange", () => {
  Object.assign(route, parse());
});

export function go(path: string, query?: Record<string, string | null | undefined>) {
  let target = path;
  if (query) {
    const q = new URLSearchParams();
    for (const [k, v] of Object.entries(query)) if (v != null && v !== "") q.set(k, v);
    const s = q.toString();
    if (s) target += "?" + s;
  }
  location.hash = target;
}

export function gameHref(id: string): string {
  return "#/game/" + encodeURIComponent(id);
}
