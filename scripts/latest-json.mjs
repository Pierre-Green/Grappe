// Écrit `latest.json`, que l'application lit pour se mettre à jour. Lancé par la CI au moment de
// publier, une fois tous les installeurs prêts :
//
//   node scripts/latest-json.mjs v0.7.0 dossier-des-sig notes.md > latest.json
//
// Échoue s'il manque une plateforme : ceux qui l'utilisent ne verraient jamais la version.

import fs from "node:fs";
import path from "node:path";

const [tag, folder, notes] = process.argv.slice(2);
const BASE = `https://github.com/${process.env.GITHUB_REPOSITORY ?? "Pierre-Green/Grappe"}/releases/download/${tag}`;

/** L'application cherche d'abord `os-arch-installeur`, puis `os-arch`. */
const KINDS = [
  [/\.app\.tar\.gz$/, "darwin", "app"],
  [/\.exe$/, "windows", "nsis"],
  [/\.msi$/, "windows", "msi"],
  [/\.AppImage$/, "linux", "appimage"],
  [/\.deb$/, "linux", "deb"],
  [/\.rpm$/, "linux", "rpm"],
];
const DEFAULTS = ["app", "nsis", "appimage"];
const EXPECTED = [
  "darwin-aarch64", "darwin-x86_64", "windows-x86_64", "windows-x86_64-msi",
  ...["x86_64", "aarch64"].flatMap((arch) => ["", "-deb", "-rpm"].map((kind) => `linux-${arch}${kind}`)),
];

const platforms = {};
for (const file of fs.readdirSync(folder).filter((f) => f.endsWith(".sig")).sort()) {
  const name = file.slice(0, -".sig".length);
  const [, os, kind] = KINDS.find(([pattern]) => pattern.test(name)) ?? [];
  const arch = /aarch64|arm64/.test(name) ? "aarch64" : /x86_64|x64|amd64/.test(name) ? "x86_64" : null;
  if (!os || !arch) throw new Error(`fichier inattendu : ${file}`);
  const entry = { signature: fs.readFileSync(path.join(folder, file), "utf8").trim(), url: `${BASE}/${encodeURIComponent(name)}` };
  for (const key of [`${os}-${arch}-${kind}`, ...(DEFAULTS.includes(kind) ? [`${os}-${arch}`] : [])]) {
    if (platforms[key]) throw new Error(`deux fichiers pour ${key}`);
    platforms[key] = entry;
  }
}
const missing = EXPECTED.filter((key) => !platforms[key]);
if (missing.length > 0) throw new Error(`il manque ${missing.join(", ")}`);

/** Le changelog en texte simple : ni titre de version, ni liens, ni empreintes. */
const plain = fs.readFileSync(notes, "utf8")
  .replace(/^## .*$/gm, "")
  .replace(/^### /gm, "")
  .replace(/ ?\(\[[0-9a-f]{7,}\]\([^)]*\)\)/g, "")
  .replace(/\[([^\]]*)\]\([^)]*\)/g, "$1")
  .replace(/^\* \*\*(.+?):\*\* /gm, "• $1 : ")
  .replace(/^\* /gm, "• ")
  .replace(/\n{3,}/g, "\n\n")
  .trim();

console.log(JSON.stringify({ version: tag.replace(/^v/, ""), notes: plain, pub_date: new Date().toISOString(), platforms }, null, 2));
