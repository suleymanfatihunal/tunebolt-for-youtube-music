import { getPage, getSavedPage, search, type Page } from "../api";
import { hashOf, type Route } from "./router.svelte";

interface Visit {
  page: Page;
  scroll: number;
  at: number;
}

const LIMIT = 20;
const FRESH_MS = 10 * 60 * 1000;
const PREFETCH_MS = 60 * 1000;
const visits = new Map<string, Visit>();
const requests = new Map<string, { at: number; page: Promise<Page> }>();

/** Geri dönünce sayfa, kaydırma konumuyla birlikte anında açılsın. */
export function recall(route: Route): Visit | null {
  const visit = visits.get(hashOf(route));
  return visit && Date.now() - visit.at < FRESH_MS ? visit : null;
}

export function remember(route: Route, page: Page, scroll: number) {
  const key = hashOf(route);
  const at = visits.get(key)?.at ?? Date.now();
  visits.delete(key);
  visits.set(key, { page, scroll, at });
  const oldest = visits.keys().next().value;
  if (visits.size > LIMIT && oldest !== undefined) visits.delete(oldest);
}

export function forgetAll() {
  visits.clear();
  requests.clear();
}

/** Kısa süre önce istenen sayfa (örneğin üzerine gelindiğinde) yeniden istenmez. */
export function load(route: Route): Promise<Page> {
  const key = hashOf(route);
  // Süresi dolan yanıtlar bellekte birikmesin.
  for (const [other, { at }] of requests) if (Date.now() - at >= PREFETCH_MS) requests.delete(other);
  const known = requests.get(key);
  if (known) return known.page;
  const page = route.name === "search" ? search(route.query, route.params) : getPage(route.browseId, route.params);
  requests.set(key, { at: Date.now(), page });
  // Hata saklanmaz ki "Yeniden dene" gerçekten yeniden istesin.
  page.catch(() => requests.get(key)?.page === page && requests.delete(key));
  return page;
}

/** Listeyi değiştirdikten sonra eski yanıt kullanılmasın. */
export function reload(route: Route): Promise<Page> {
  requests.delete(hashOf(route));
  return load(route);
}

export function prefetch(route: Route) {
  if (route.name === "browse" && !recall(route)) load(route).catch(() => {});
}

/** Aramalar saklanmaz; sonuçları her seferinde yeniden istenir. */
export const saved = (route: Route): Promise<Page | null> =>
  route.name === "browse" ? getSavedPage(route.browseId, route.params).catch(() => null) : Promise.resolve(null);

/** Devam yanıtı liste ise son rafı uzatır, yeni raflar ise sona ekler. */
export function append(page: Page, next: Page): Page {
  const last = page.shelves.at(-1);
  const [first, ...rest] = next.shelves;
  const extendsList = last && first && last.layout === "list" && first.layout === "list" && !first.title;
  const shelves = extendsList
    ? [...page.shelves.slice(0, -1), { ...last, items: [...last.items, ...first.items] }, ...rest]
    : [...page.shelves, ...next.shelves];
  const continuation = next.continuation === page.continuation ? null : next.continuation;
  // Listenin satırları bitince altındaki bölümler istenir.
  return continuation ? { ...page, shelves, continuation } : { ...page, shelves, continuation: page.after, after: next.after };
}
