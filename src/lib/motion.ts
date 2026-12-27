/** Düğmeye basınca simgenin bir kez oynattığı hareketler. Yalnızca `transform` değişir; sayfa yeniden çizilmez. */
const calm = matchMedia("(prefers-reduced-motion: reduce)");

function animate(event: Event, keyframes: Keyframe[], duration: number) {
  if (!calm.matches) (event.currentTarget as HTMLElement).querySelector("svg")?.animate(keyframes, { duration, easing: "ease-out" });
}

export const pop = (event: Event) =>
  animate(event, [{ transform: "scale(0.8)" }, { transform: "scale(1.18)", offset: 0.45 }, { transform: "scale(0.97)", offset: 0.75 }, { transform: "none" }], 360);

export const tilt = (event: Event) =>
  animate(event, [{ transform: "scale(0.8) rotate(10deg)" }, { transform: "scale(1.2) rotate(-14deg)", offset: 0.45 }, { transform: "rotate(3deg)", offset: 0.75 }, { transform: "none" }], 420);

export const turn = (event: Event) => animate(event, [{ transform: "rotate(-180deg)" }, { transform: "rotate(8deg)", offset: 0.7 }, { transform: "none" }], 420);
