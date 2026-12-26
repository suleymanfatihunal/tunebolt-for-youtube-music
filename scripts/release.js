// İmzalı kurulum dosyasından GitHub yayınının dosyalarını hazırlar: kurulum dosyası, latest.json ve sürüm notları.
// Uygulama güncellemeyi latest.json'dan öğrenir.
import { copyFileSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const bundle = join(root, "src-tauri", "target", "release", "bundle", "nsis");
const output = join(root, "release");
const repository = process.env.GITHUB_REPOSITORY;
const version = /^version = "(.+)"/m.exec(readFileSync(join(root, "src-tauri", "Cargo.toml"), "utf8"))?.[1];
if (!repository || !version) throw new Error("GITHUB_REPOSITORY veya sürüm numarası yok");

/** CHANGELOG.md içinde bu sürümün başlığından sonraki başlığa kadar olan bölüm. */
function notes() {
  const [, ...sections] = readFileSync(join(root, "CHANGELOG.md"), "utf8").replace(/\r\n/g, "\n").split(/^## /m);
  const section = sections.find((text) => text.split("\n")[0].trim() === version);
  const body = section?.slice(section.indexOf("\n")).trim();
  if (!body) throw new Error(`CHANGELOG.md içinde ${version} sürümünün notları yok`);
  return body;
}

const setup = readdirSync(bundle).find((name) => name.endsWith(`_${version}_x64-setup.exe`));
if (!setup) throw new Error(`${version} sürümünün kurulum dosyası bulunamadı`);
const file = setup.replaceAll(" ", "-");
const url = `https://github.com/${repository}/releases/download/v${version}/${file}`;
const signature = readFileSync(join(bundle, `${setup}.sig`), "utf8");
// Uygulamadaki açık anahtarla eşleşmeyen bir imza, güncellemenin herkeste reddedilmesi demektir.
const { pubkey } = JSON.parse(readFileSync(join(root, "src-tauri", "tauri.conf.json"), "utf8")).plugins.updater;
const keyId = (encoded) => {
  const line = Buffer.from(encoded, "base64").toString("utf8").split("\n")[1] ?? "";
  return Buffer.from(line, "base64").subarray(2, 10).toString("hex");
};
if (!pubkey || keyId(pubkey) !== keyId(signature)) throw new Error("İmza, tauri.conf.json içindeki açık anahtara ait değil");

const latest = { version, notes: notes(), pub_date: new Date().toISOString(), platforms: { "windows-x86_64": { signature, url } } };

mkdirSync(output, { recursive: true });
copyFileSync(join(bundle, setup), join(output, file));
writeFileSync(join(output, "latest.json"), JSON.stringify(latest, null, 2));
writeFileSync(join(output, "notes.md"), latest.notes);
