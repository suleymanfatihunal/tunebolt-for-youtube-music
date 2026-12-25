/** Yüklenemeyen kapak kırık resim işareti yerine boş yer bırakır; bağlantı gelince yeniden istenir. */
export function watchImages() {
  const mark = (broken: boolean) => (event: Event) => {
    if (event.target instanceof HTMLImageElement) event.target.toggleAttribute("data-broken", broken);
  };
  // Bu olaylar yukarı çıkmaz, yalnızca yakalama aşamasında görülür.
  document.addEventListener("error", mark(true), true);
  document.addEventListener("load", mark(false), true);
  window.addEventListener("online", () => {
    for (const image of document.querySelectorAll<HTMLImageElement>("img[data-broken]")) image.src = image.src;
  });
}
