import { getPage, search, type Page } from "../api";
import { hashOf, type Route } from "./router.svelte";

interface Visit {
  page: Page;
  scroll: number;
  at: number;
}

const LIMIT = 20;
const FRESH_MS = 10 * 60 * 1000;
const visits = new Map<string, Visit>();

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

export const forgetAll = () => visits.clear();

export const load = (route: Route): Promise<Page> =>
  route.name === "search" ? search(route.query, route.params) : getPage(route.browseId, route.params);

/** Devam yanıtı liste ise son rafı uzatır, yeni raflar ise sona ekler. */
export function append(page: Page, next: Page): Page {
  const last = page.shelves.at(-1);
  const [first, ...rest] = next.shelves;
  const extendsList = last && first && last.layout === "list" && first.layout === "list" && !first.title;
  const shelves = extendsList
    ? [...page.shelves.slice(0, -1), { ...last, items: [...last.items, ...first.items] }, ...rest]
    : [...page.shelves, ...next.shelves];
  return { ...page, shelves, continuation: next.continuation === page.continuation ? null : next.continuation };
}
