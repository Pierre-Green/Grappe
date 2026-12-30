// Range les GLL des constructeurs dans `gll/`, que l'application lit en ligne :
//
//   node scripts/gll.mjs add "Ma marque" 17 ~/Downloads/dossier-des-gll
//   node scripts/gll.mjs describe
//   node scripts/gll.mjs check
//
// `add` crée `gll/<marque>/<version>/`, son manifest, et en fait la version proposée. `describe`
// relit ce que contiennent les GLL proposés. `check`, lancé par la CI, vérifie que tout ce qui est
// annoncé est là, intact. Voir `gll/README.md`.

import { execFileSync } from "node:child_process";
import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = process.env.GLL_ROOT ?? fileURLToPath(new URL("../gll", import.meta.url));
const FORMAT = 1;
/** Au-delà, GitHub refuse le fichier. */
const MAX_BYTES = 100 * 1000 * 1000;

const slug = (s) => s.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "");
/** Sans la date ni le numéro de version : le même fichier garde son identifiant à la mise à jour. */
const stable = (name) => slug(name.replace(/\d{1,4}[_-]\d{1,2}[_-]\d{1,4}/g, " ").replace(/\bv\d+([._]\d+)*\b/gi, " ")) || slug(name);
const read = (file) => JSON.parse(fs.readFileSync(file, "utf8"));
const write = (file, value) => fs.writeFileSync(file, `${JSON.stringify(value, null, 2)}\n`);
/** Un modèle par ligne : on relit mieux ce qui change. */
const writeFiles = (file, value) => {
  const lines = [];
  const text = JSON.stringify(value, (key, v) => (key === "models" ? v.map((m) => `@${lines.push(JSON.stringify(m)) - 1}@`) : v), 2);
  fs.writeFileSync(file, `${text.replace(/"@(\d+)@"/g, (_, i) => lines[i])}\n`);
};
const sha256 = (file) => crypto.createHash("sha256").update(fs.readFileSync(file)).digest("hex");
/** Le nom affiché : ni référence, ni date, ni version, ni la marque, écrite juste au-dessus. */
function title(file, brand) {
  const aimed = file.replace(/\.gll$/i, "")
    .replace(/^\d+(\.\d+)+_[A-Z]_\d+_/, "")
    .replace(/_ease$/i, "")
    .replace(/\d{1,4}[_-]\d{1,2}[_-]\d{1,4}/g, " ")
    .replace(/(\d+)h\s*x?\s*(\d+)v\b/i, " $1° × $2°")
    .replace(/_/g, " ").replace(/\bV\d+(\.\d+)*\b/g, " ")
    .replace(/^\w+ SERIES /, "").replace(/ Hi Res\b/, "");
  const bare = aimed.toLowerCase().startsWith(`${brand.toLowerCase()} `) ? aimed.slice(brand.length) : aimed;
  const clean = bare.replace(/\s+/g, " ").trim();
  return /[A-Z]/.test(clean) ? clean : clean.toUpperCase();
}
/** Les modèles et les bumpers de chacun, lus par Grappe. */
function contents(files) {
  const manifest = fileURLToPath(new URL("../Cargo.toml", import.meta.url));
  const args = ["run", "--release", "--quiet", "--manifest-path", manifest, "-p", "grappe-cli", "--bin", "gll", "--", ...files];
  const out = execFileSync("cargo", args, { encoding: "utf8", maxBuffer: 1 << 26, stdio: ["ignore", "pipe", "inherit"] });
  return out.trim().split("\n").map((line) => JSON.parse(line));
}
const top = path.join(ROOT, "manifest.json");
const folder = (brand, version) => path.join(ROOT, brand, version);

function add(name, version, from) {
  if (!name || !version || !from) throw new Error('il faut une marque, une version et un dossier : add "Ma marque" 17 dossier');
  const id = slug(name);
  if (!id || !/^[A-Za-z0-9][A-Za-z0-9._-]*$/.test(version)) throw new Error("la version ne prend que des lettres, chiffres, points et tirets");
  const target = folder(id, version);
  if (fs.existsSync(target)) throw new Error(`${target} existe déjà : une version publiée ne change plus`);
  const found = fs.readdirSync(from, { recursive: true, withFileTypes: true })
    .filter((f) => f.isFile() && /\.gll$/i.test(f.name) && !f.name.startsWith("."))
    .map((f) => path.join(f.parentPath, f.name))
    .sort((a, b) => path.basename(a).localeCompare(path.basename(b)));
  if (found.length === 0) throw new Error("aucun GLL dans ce dossier");

  const catalogue = read(top);
  const known = catalogue.brands.find((b) => b.id === id);
  const before = known ? read(path.join(folder(id, known.version), "manifest.json")).files : [];
  const ids = new Set();
  const files = found.map((source) => {
    const file = path.basename(source);
    const bytes = fs.statSync(source).size;
    if (bytes > MAX_BYTES) throw new Error(`« ${file} » dépasse ${MAX_BYTES / 1e6} Mo`);
    const [plain, hash] = [file.replace(/\.gll$/i, ""), sha256(source)];
    const same = before.find((b) => b.sha256 === hash) ?? before.find((b) => b.id === stable(plain));
    const own = [same?.id, stable(plain), slug(plain)].find((x) => x && !ids.has(x));
    if (!own) throw new Error(`deux fichiers s'appellent « ${plain} »`);
    ids.add(own);
    return { source, id: own, name: same?.name ?? title(file, name), file, bytes, sha256: hash };
  });
  contents(files.map((f) => f.source)).forEach((c, i) => Object.assign(files[i], c));

  fs.mkdirSync(target, { recursive: true });
  for (const f of files) fs.copyFileSync(f.source, path.join(target, f.file));
  writeFiles(path.join(target, "manifest.json"), { format: FORMAT, files: files.map(({ source: _, ...f }) => f) });
  const brands = [...catalogue.brands.filter((b) => b.id !== id), { id, name, version }].sort((a, b) => a.id.localeCompare(b.id));
  write(top, { ...catalogue, brands });

  console.log(`${name} ${version} : ${files.length} GLL, ${Math.round(files.reduce((n, f) => n + f.bytes, 0) / 1e6)} Mo`);
  if (!known) return;
  const old = new Map(before.map((b) => [b.id, b.sha256]));
  const say = (label, list) => list.length > 0 && console.log(`  ${label} : ${list.map((f) => `${f.name} [${f.id}]`).join(", ")}`);
  say("mis à jour", files.filter((f) => old.has(f.id) && old.get(f.id) !== f.sha256));
  say("nouveaux", files.filter((f) => !old.has(f.id)));
  say("disparus", before.filter((b) => !ids.has(b.id)));
  console.log("  Un « nouveau » qui remplace un « disparu » doit reprendre son id dans le manifest, sinon personne ne verra la mise à jour.");
}

/** Relit les GLL proposés, et refait leurs noms. */
function describe() {
  for (const { id, name, version } of read(top).brands) {
    const file = path.join(folder(id, version), "manifest.json");
    const { format, files } = read(file);
    const found = contents(files.map((f) => path.join(folder(id, version), f.file)));
    writeFiles(file, { format, files: files.map((f, i) => ({ ...f, name: title(f.file, name), ...found[i] })) });
    console.log(`${name} ${version} : ${files.length} GLL décrits`);
  }
}

function check() {
  const problems = [];
  const need = (ok, problem) => ok || problems.push(problem);
  const catalogue = read(top);
  need(catalogue.format === FORMAT, "gll/manifest.json : format inconnu");
  for (const { id, name, version } of catalogue.brands) {
    need(name && id === slug(id) && fs.existsSync(path.join(folder(id, version), "manifest.json")), `${id} ${version} : annoncé, mais sans manifest`);
  }
  const dirs = (at) => fs.readdirSync(at, { withFileTypes: true }).filter((d) => d.isDirectory()).map((d) => d.name);
  for (const brand of dirs(ROOT)) {
    need(catalogue.brands.some((b) => b.id === brand), `${brand} : absent de gll/manifest.json`);
    for (const version of dirs(path.join(ROOT, brand))) {
      const [at, label] = [folder(brand, version), `${brand}/${version}`];
      if (!fs.existsSync(path.join(at, "manifest.json"))) { problems.push(`${label} : manifest absent`); continue; }
      const { format, files } = read(path.join(at, "manifest.json"));
      need(format === FORMAT, `${label} : format inconnu`);
      need(new Set(files.map((f) => f.id)).size === files.length, `${label} : deux fois le même id`);
      const present = fs.readdirSync(at).filter((f) => f !== "manifest.json" && !f.startsWith("."));
      for (const f of present) need(files.some((x) => x.file === f), `${label} : « ${f} » n'est pas dans le manifest`);
      if (catalogue.brands.some((b) => b.id === brand && b.version === version)) {
        const blank = files.filter((f) => !f.models?.length);
        need(blank.length === 0, `${label} : contenu inconnu, lance « describe » (${blank.map((f) => f.file).join(", ")})`);
        need(new Set(files.map((f) => f.name)).size === files.length, `${label} : deux fois le même nom`);
      }
      for (const f of files) {
        const file = path.join(at, f.file);
        if (!present.includes(f.file)) { problems.push(`${label} : « ${f.file} » manque`); continue; }
        need(f.id === slug(f.id) && f.name, `${label} : « ${f.file} » a un id ou un nom invalide`);
        const bytes = fs.statSync(file).size;
        need(bytes === f.bytes && bytes <= MAX_BYTES && sha256(file) === f.sha256, `${label} : « ${f.file} » n'est pas celui du manifest`);
      }
    }
  }
  if (problems.length > 0) throw new Error(problems.join("\n"));
  console.log(`${catalogue.brands.length} marque(s), tout est en place`);
}

const [command, ...rest] = process.argv.slice(2);
try {
  if (command === "add") add(...rest);
  else if (command === "describe") describe();
  else if (command === "check") check();
  else throw new Error("add, describe ou check ?");
} catch (e) {
  console.error(e.message);
  process.exit(1);
}
