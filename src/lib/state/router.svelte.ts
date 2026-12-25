// Geçmiş tarayıcınındır; Alt+Sol ve farenin geri tuşu kendiliğinden çalışır.
export type Route =
  | { name: "browse"; browseId: string; params: string | null }
  | { name: "search"; query: string; params: string | null };

export const HOME = "FEmusic_home";
export const EXPLORE = "FEmusic_explore";
export const LIBRARY = "FEmusic_library_landing";
const LAST_ROUTE = "lastRoute";

export function hashOf(route: Route): string {
  const target = route.name === "browse" ? route.browseId : route.query;
  const params = route.params ? `?${encodeURIComponent(route.params)}` : "";
  return `#/${route.name}/${encodeURIComponent(target)}${params}`;
}

export function parseHash(hash: string): Route {
  const match = /^#\/(browse|search)\/([^?]+)(?:\?(.+))?$/.exec(hash);
  if (!match) return { name: "browse", browseId: HOME, params: null };
  const [, name, target, params] = match;
  try {
    const value = decodeURIComponent(target);
    const decoded = params ? decodeURIComponent(params) : null;
    return name === "search"
      ? { name, query: value, params: decoded }
      : { name: "browse", browseId: value, params: decoded };
  } catch {
    return { name: "browse", browseId: HOME, params: null };
  }
}

class Router {
  route = $state<Route>(parseHash(location.hash || localStorage.getItem(LAST_ROUTE) || ""));
  playerOpen = $state(false);

  constructor() {
    window.addEventListener("hashchange", () => {
      this.route = parseHash(location.hash);
      this.playerOpen = false;
      localStorage.setItem(LAST_ROUTE, location.hash);
    });
  }

  go(route: Route) {
    this.playerOpen = false;
    location.hash = hashOf(route);
  }

  browse(browseId: string, params: string | null = null) {
    this.go({ name: "browse", browseId, params });
  }
}

export const router = new Router();
