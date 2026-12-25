export function time(seconds: number): string {
  const total = Math.max(0, Math.floor(seconds));
  const hours = Math.floor(total / 3600);
  const minutes = Math.floor((total % 3600) / 60);
  const rest = String(total % 60).padStart(2, "0");
  return hours ? `${hours}:${String(minutes).padStart(2, "0")}:${rest}` : `${minutes}:${rest}`;
}

/** Google görsellerini gösterileceği boyutta ister; diğer adresleri değiştirmez. */
export function sized(url: string | null, width: number, height = width): string | null {
  return url?.replace(/=w\d+-h\d+/, `=w${width}-h${height}`) ?? null;
}
