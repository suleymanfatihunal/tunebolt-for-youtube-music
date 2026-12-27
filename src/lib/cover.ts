import { sized } from "./format";

/** Kapağı küçük boyda yükler; dönen işlev beklemeyi bırakır. */
export function loadCover(src: string, onLoad: (image: HTMLImageElement) => void): () => void {
  const image = new Image();
  image.onload = () => onLoad(image);
  image.src = sized(src, 60) ?? src;
  return () => (image.onload = null);
}

/** Kapağın bulanık halini küçük bir tuvale bir kez çizer; canlı bulanıklaştırma kaydırmayı yavaşlatıyordu. */
export function blurCover(canvas: HTMLCanvasElement, image: HTMLImageElement, blur: number) {
  const context = canvas.getContext("2d");
  if (!context) return;
  const { width, height } = canvas;
  // Kenarlar bulanıklıkla kararmasın diye taşarak çizilir.
  const size = width + blur * 4;
  context.filter = `blur(${blur}px) saturate(1.4)`;
  context.drawImage(image, (width - size) / 2, (height - size) / 2, size, size);
}
