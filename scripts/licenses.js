// Uygulamayla birlikte dağıtılan kütüphanelerin lisans metinlerini tek dosyada toplar.
import { execFileSync } from "node:child_process";
import { readFileSync, readdirSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const OUTPUT = join(root, "src-tauri", "licenses.txt");
const LICENSE_FILE = /^(licen[sc]e|copying|unlicense|notice)/i;
/** Paketinde lisans metni bulunmayanlar; metinler kendi depolarından alındı. */
const MISSING_TEXTS = {
  "https://github.com/wravery/webview2-rs": "webview2-rs.txt",
};
/** Paket olarak kurulmayan, dosyası depoda duran işler. */
const COPIED = [
  { name: "Material Symbols", version: "0.51.0", license: "Apache-2.0", url: "https://github.com/google/material-design-icons", file: "material-symbols.txt" },
];
const NPM_PACKAGES = [
  "@fontsource/ibm-plex-mono", "@fontsource/vt323", "@fontsource/young-serif", "@fontsource-variable/playfair-display", "@fontsource-variable/roboto",
  "@tauri-apps/api", "svelte",
];

function licenseTexts(folder) {
  return readdirSync(folder, { withFileTypes: true })
    .filter((entry) => entry.isFile() && LICENSE_FILE.test(entry.name))
    .map((entry) => readFileSync(join(folder, entry.name), "utf8").replace(/\r\n/g, "\n").trim());
}

function npmPackages() {
  return NPM_PACKAGES.map((name) => {
    const folder = join(root, "node_modules", name);
    const { version, license, repository } = JSON.parse(readFileSync(join(folder, "package.json"), "utf8"));
    return { name, version, license, url: repository?.url ?? repository, texts: licenseTexts(folder) };
  });
}

function copiedWorks() {
  return COPIED.map(({ file, ...item }) => ({ ...item, texts: [readFileSync(join(root, "scripts", "licenses", file), "utf8").trim()] }));
}

/** Yalnızca Windows uygulamasına giren paketler; derleme araçları sayılmaz. */
function cargoPackages() {
  const args = ["metadata", "--format-version", "1", "--locked", "--filter-platform", "x86_64-pc-windows-msvc"];
  const metadata = JSON.parse(
    execFileSync("cargo", args, { cwd: join(root, "src-tauri"), maxBuffer: 1 << 28, stdio: ["ignore", "pipe", "inherit"] }),
  );
  const nodes = new Map(metadata.resolve.nodes.map((node) => [node.id, node]));
  const shipped = new Set();
  const visit = (id) => {
    if (shipped.has(id)) return;
    shipped.add(id);
    for (const { pkg, dep_kinds } of nodes.get(id).deps) if (dep_kinds.some(({ kind }) => kind === null)) visit(pkg);
  };
  visit(metadata.resolve.root);
  return metadata.packages
    .filter(({ id }) => shipped.has(id) && id !== metadata.resolve.root)
    .map(({ name, version, license, repository, manifest_path }) => (
      { name, version, license, url: repository, texts: licenseTexts(dirname(manifest_path)) }
    ));
}

/** Metni olmayan paket, aynı depodan gelen başka bir paketin metnini paylaşır. MPL metni herkeste aynıdır. */
function withTexts(item, _, all) {
  if (item.texts.length) return item;
  const file = MISSING_TEXTS[item.url];
  const texts = file
    ? [readFileSync(join(root, "scripts", "licenses", file), "utf8").trim()]
    : all.find(({ url, license, texts }) =>
        texts.length && (url === item.url || (license === "MPL-2.0" && item.license === "MPL-2.0")))?.texts;
  if (!texts) throw new Error(`${item.name} için lisans metni bulunamadı (${item.url})`);
  return { ...item, texts };
}

const packages = [...npmPackages(), ...copiedWorks(), ...cargoPackages()]
  .map(withTexts)
  .sort((a, b) => a.name.localeCompare(b.name, "en"));
const byText = new Map();
for (const { name, version, texts } of packages) {
  for (const text of texts) {
    // Yalnızca boşlukları farklı olan metinler bir kez yazılır.
    const key = text.replace(/\s+/g, " ");
    const entry = byText.get(key) ?? { text, users: [] };
    entry.users.push(`${name} ${version}`);
    byText.set(key, entry);
  }
}
const list = packages.map(({ name, version, license, url }) => `${name} ${version} | ${license} | ${url}`);
const line = "=".repeat(80);
const sections = [...byText.values()].map(({ text, users }) => `${line}\n${users.join(", ")}\n${line}\n\n${text}\n`);
writeFileSync(
  OUTPUT,
  `Bu uygulama aşağıdaki açık kaynak yazılımları içerir.\nKaynak kodları yanlarındaki adreslerdedir.\n\n${list.join("\n")}\n\n${sections.join("\n")}`,
);
console.log(`${packages.length} paket, ${byText.size} lisans metni`);
